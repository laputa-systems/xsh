use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct ChildOwner(Child);

impl Drop for ChildOwner {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn write_file(path: &Path, value: &str) {
    std::fs::write(path, value).unwrap();
}

fn run_fifo_case(mode: &str) {
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().join("entry");
    let far = root.path().join("far");
    std::fs::create_dir(&entry).unwrap();
    std::fs::create_dir(&far).unwrap();
    let helper = "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n";
    let replacement: &[u8] = if mode == "nested" {
        b"##! Helper.\nuse inner\n## Value.\nexport pure value() -> Int { inner.value() }\n"
    } else {
        b"##! Helper.\n## Value.\nexport pure value() -> Int { 2 }\n"
    };
    write_file(&far.join("helper.xsh"), helper);
    write_file(&entry.join("plugin.xsh"), "##! Plugin.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n");
    write_file(&entry.join("shared.xsh"), "##! Shared.\n## Value.\nexport pure value() -> Int { 1 }\n");
    write_file(&entry.join("first.xsh"), "##! First.\nuse shared\n## Value.\nexport pure value() -> Int { shared.value() }\n");
    write_file(&entry.join("second.xsh"), "##! Second.\nuse fifo\nuse shared\n## Value.\nexport pure value() -> Int { fifo.value() + shared.value() }\n");
    let fifo = entry.join(if mode == "stale" { "fifo.xsh" } else { "helper.xsh" });
    let module = entry.join("plugin.xsh");
    let first = entry.join("first.xsh");
    let second = entry.join("second.xsh");
    let shared = entry.join("shared.xsh");
    let inner = entry.join("inner.xsh");
    let ready = entry.join("ready");
    write_file(&inner, "##! Inner.\n## Value.\nexport pure value() -> Int { 1 }\n");
    let declarations = "type Plugin = module { export pure value() -> Int }\n";
    let script = match mode {
        "cold" => format!("{declarations}fs.mkfifo(p{fifo:?}, 0o600)\nlet value = module.load(p{module:?})?.require(Plugin)?\nprint (value.value())\n"),
        "cached" => format!("{declarations}let old = module.load(p{module:?})?.require(Plugin)?\nprint (old.value())\nfs.mkfifo(p{fifo:?}, 0o600)\nlet value = module.load(p{module:?})?.require(Plugin)?\nprint (value.value())\n"),
        "replacement" => format!("{declarations}fs.mkfifo(p{fifo:?}, 0o600)\nlet first = module.load(p{module:?})?.require(Plugin)?\nprint (first.value())\nlet second = module.load(p{module:?})?.require(Plugin)?\nprint (second.value())\n"),
        "nested" => format!("{declarations}fs.mkfifo(p{fifo:?}, 0o600)\nlet old = module.load(p{module:?})?.require(Plugin)?\nprint (old.value())\nlet cached = module.load(p{module:?})?.require(Plugin)?\nprint (cached.value())\np{ready:?}.write(\"ready\")\np{inner:?}.write(\"##! Inner.\\n## Value.\\nexport pure value() -> Int {{ 3 }}\\n\")\nlet updated = module.load(p{module:?})?.require(Plugin)?\nprint (updated.value())\n"),
        "hot" => format!("{declarations}fs.mkfifo(p{fifo:?}, 0o600)\nlet old = module.load(p{module:?})?.require(Plugin)?\nprint (old.value())\nlet cached = module.load(p{module:?})?.require(Plugin)?\nprint (cached.value())\np{fifo:?}.remove()\np{fifo:?}.write(\"##! Helper.\\n## Value.\\nexport pure value() -> Int {{ 3 }}\\n\")\nlet updated = module.load(p{module:?})?.require(Plugin)?\nprint (updated.value())\n"),
        "recreated" => format!("{declarations}fs.mkfifo(p{fifo:?}, 0o600)\nlet first = module.load(p{module:?})?.require(Plugin)?\nprint (first.value())\np{fifo:?}.remove()\np{ready:?}.write(\"ready\")\nfs.mkfifo(p{fifo:?}, 0o600)\nlet second = module.load(p{module:?})?.require(Plugin)?\nprint (second.value())\n"),
        "stale" => format!("{declarations}let old = module.load(p{first:?})?.require(Plugin)?\nprint (old.value())\np{shared:?}.write(\"##! Shared.\\n## Value.\\nexport pure value() -> Int {{ 3 }}\\n\")\nfs.mkfifo(p{fifo:?}, 0o600)\nlet value = module.load(p{second:?})?.require(Plugin)?\nprint (value.value())\n"),
        _ => unreachable!(),
    };
    let script_path = root.path().join("test.xsh");
    write_file(&script_path, &script);
    let mut child = ChildOwner(Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&script_path).env("XSH_MODULE_PATH", &far)
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap());
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut writes = 0;
    let expected_writes = if mode == "nested" || mode == "replacement" || mode == "recreated" { 2 } else { 1 };
    let status = loop {
        if writes < expected_writes && (writes == 0 || mode == "replacement" || ready.exists()) {
            match std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&fifo) {
                Ok(mut file) => {
                    if mode == "replacement" && writes == 0 {
                        std::fs::remove_file(&fifo).unwrap();
                        assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
                    }
                    let bytes: &[u8] = if (mode == "replacement" || mode == "recreated") && writes == 1 {
                        b"##! Helper.\n## Value.\nexport pure value() -> Int { 3 }\n"
                    } else { replacement };
                    file.write_all(bytes).unwrap();
                    writes += 1;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ENXIO) => {}
                Err(error) => { child.0.kill().unwrap(); child.0.wait().unwrap(); panic!("open FIFO: {error}"); }
            }
        }
        if let Some(status) = child.0.try_wait().unwrap() { break Some(status); }
        if Instant::now() >= deadline { child.0.kill().unwrap(); child.0.wait().unwrap(); break None; }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child.0.stdout.take().unwrap().read_to_string(&mut stdout).unwrap();
    child.0.stderr.take().unwrap().read_to_string(&mut stderr).unwrap();
    assert_eq!(writes, expected_writes, "FIFO read count");
    assert!(status.is_some_and(|status| status.success()), "{mode}: {status:?}, stdout={stdout:?}, stderr={stderr:?}");
    let expected = match mode { "cold" => "2\n", "cached" => "1\n2\n", "stale" => "1\n5\n", "hot" => "2\n2\n3\n", "nested" => "1\n1\n3\n", "replacement" => "2\n3\n", "recreated" => "2\n3\n", _ => unreachable!() };
    assert_eq!(stdout, expected);
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn dynamic_import_fifo_is_read_once_on_miss_and_stale_retry() {
    for mode in ["cold", "cached", "stale", "hot", "nested", "replacement", "recreated"] { run_fifo_case(mode); }
}

fn run_module_script(script: &str, module_path: &Path) -> (std::process::ExitStatus, String, String) {
    let root = tempfile::tempdir().unwrap();
    let script_path = root.path().join("test.xsh");
    write_file(&script_path, script);
    let output = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&script_path).env("XSH_MODULE_PATH", module_path)
        .output().unwrap();
    (output.status, String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
}

fn write_preferred_fixture(entry: &Path, far: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    std::fs::create_dir(entry).unwrap();
    std::fs::create_dir(far).unwrap();
    write_file(&far.join("helper.xsh"), "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n");
    let plugin = entry.join("plugin.xsh");
    write_file(&plugin, "##! Plugin.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n");
    (plugin, entry.join("helper.xsh"))
}

#[test]
fn dynamic_import_falls_back_when_the_preferred_candidate_is_removed() {
    let root = tempfile::tempdir().unwrap();
    let (plugin, near) = write_preferred_fixture(&root.path().join("entry"), &root.path().join("far"));
    let far = root.path().join("far");
    let script = format!("type Plugin = module {{ export pure value() -> Int }}\nlet plugin = p{plugin:?}\nlet first = module.load(plugin)?.require(Plugin)?\nprint (first.value())\np{near:?}.write(\"##! Helper.\\n## Value.\\nexport pure value() -> Int {{ 2 }}\\n\")\nlet next = module.load(plugin)?.require(Plugin)?\nprint (next.value())\np{near:?}.remove()\nlet again = module.load(plugin)?.require(Plugin)?\nprint (again.value())\n");
    let (status, stdout, stderr) = run_module_script(&script, &far);
    assert!(status.success(), "{status:?} {stderr}");
    assert_eq!(stdout, "1\n2\n1\n");
    assert!(stderr.is_empty(), "{stderr}");
}

#[test]
fn dynamic_import_read_failure_does_not_reuse_stale_exports() {
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("skipping: euid 0 bypasses permission checks");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let (plugin, near) = write_preferred_fixture(&root.path().join("entry"), &root.path().join("far"));
    let far = root.path().join("far");
    let script = format!("type Plugin = module {{ export pure value() -> Int }}\nlet plugin = p{plugin:?}\nlet first = module.load(plugin)?.require(Plugin)?\nprint (first.value())\np{near:?}.write(\"##! Helper.\\n## Value.\\nexport pure value() -> Int {{ 2 }}\\n\", mode: 0o000)\nmatch module.load(plugin) {{ Err(_) => print \"rejected\"; Ok(_) => print \"unexpected\" }}\n");
    let (status, stdout, stderr) = run_module_script(&script, &far);
    assert!(status.success(), "{status:?} {stderr}");
    assert_eq!(stdout, "1\nrejected\n");
    assert!(stderr.is_empty(), "{stderr}");
}
