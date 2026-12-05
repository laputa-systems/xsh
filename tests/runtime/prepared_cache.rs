use super::common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Output;

const CACHE_ENV: &str = "XSH_PREPARED_CACHE";
const ENTRY_SUFFIX: &str = ".xshprep";
const EXECUTABLE_SUFFIX: &str = ".xshexe";
const CHECKSUM_BYTES: usize = 32;

const HELPER: &str = "##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n";
const PLUGIN: &str = "##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n";
const TOOL: &str = r#"##! A repository tool.

proc default_repo() [io] -> Str {
  print "DEFAULT-EVALUATED"
  "/srv/repo"
}

print "TOP-LEVEL"

## Check a repository.
cli main repo check(repo: Str = default_repo(), deep_scan: Bool = false) [io] {
  print f"check {repo} {deep_scan}"
}

## Synchronize a repository with its mirrors.
cli main repo sync_all(target: Str, jobs: Int = 2) {
  print f"sync {target} {jobs}"
}

cli main status(...names: List[Str]) {
  print f"status {names.join(",")}"
}
"#;

fn xsh(script: &Path, args: &[&str], cache: Option<&Path>) -> Output {
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    command.arg(script).args(args).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).stdin(Stdio::null());
    command.output().expect("run xsh")
}

fn assert_same_run(label: &str, expected: &Output, actual: &Output) {
    assert_eq!(actual.status.code(), expected.status.code(), "{label}: exit status");
    assert_eq!(String::from_utf8_lossy(&actual.stdout), String::from_utf8_lossy(&expected.stdout), "{label}: stdout");
    assert_eq!(String::from_utf8_lossy(&actual.stderr), String::from_utf8_lossy(&expected.stderr), "{label}: stderr");
}

#[derive(Debug, Eq, PartialEq)]
struct StoredEntry {
    inode: u64,
    bytes: Vec<u8>,
}

fn stored_entries(cache: &Path) -> BTreeMap<String, StoredEntry> {
    let Ok(entries) = std::fs::read_dir(cache) else { return BTreeMap::new() };
    entries
        .map(|entry| entry.expect("read cache entry"))
        .map(|entry| (entry.file_name().into_string().expect("cache entry names are UTF-8"), entry.path()))
        .filter(|(name, _)| !name.ends_with(EXECUTABLE_SUFFIX))
        .inspect(|(name, _)| assert!(name.ends_with(ENTRY_SUFFIX), "unexpected file left in the cache: {name}"))
        .map(|(name, path)| {
            let inode = std::fs::symlink_metadata(&path).expect("stat cache entry").ino();
            (name, StoredEntry { inode, bytes: std::fs::read(&path).expect("read cache entry") })
        })
        .collect()
}

fn assert_cached_runs_match(label: &str, script: &Path, args: &[&str], cache: &Path) -> BTreeMap<String, StoredEntry> {
    let expected = xsh(script, args, None);
    let cold = xsh(script, args, Some(cache));
    assert_same_run(&format!("{label} (cold)"), &expected, &cold);
    let stored = stored_entries(cache);
    assert!(!stored.is_empty(), "{label}: the cold run stored no prepared program");
    let warm = xsh(script, args, Some(cache));
    assert_same_run(&format!("{label} (warm)"), &expected, &warm);
    assert_eq!(stored_entries(cache), stored, "{label}: the warm run rebuilt its prepared program");
    stored
}

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("create fixture directory");
        std::fs::write(root.path().join("helper.xsh"), HELPER).expect("write helper module");
        std::fs::write(root.path().join("plugin.xsh"), PLUGIN).expect("write plugin module");
        Self { root }
    }

    fn script(&self, name: &str, source: &str) -> PathBuf {
        let path = self.root.path().join(name);
        std::fs::write(&path, source).expect("write script");
        path
    }

    fn cache(&self, name: &str) -> PathBuf {
        self.root.path().join("caches").join(name)
    }
}

#[test]
fn prepared_cache_runs_match_uncached_runs() {
    let fixture = Fixture::new();
    let plugin = fixture.root.path().join("plugin.xsh");
    let greet = fixture.script("greet.xsh", "use helper\nprint f\"args {args.join(\",\")} {helper.value()}\"\n");
    let failing = fixture.script(
        "failing.xsh",
        "proc inner(name: Str) -> Result[Int] {\n  fail f\"no value for {name}\"\n}\nproc outer() -> Result[Int] {\n  let value = inner(\"key\")?\n  value + 1\n}\nprint \"before\"\nprint (outer()?)\nprint \"after\"\n",
    );
    let dynamic = fixture.script(
        "dynamic.xsh",
        &format!("type Plugin = module {{ export pure value() -> Int }}\nlet plugin = module.load(p{plugin:?})?.require(Plugin)?\nprint (plugin.value())\n"),
    );
    let tool = fixture.script("tool.xsh", TOOL);
    let selected = fixture.script("selected.xsh", &format!("# xsh: selected-cli\n{TOOL}"));
    let input = fixture.root.path().join("input.txt");
    std::fs::write(&input, "pear\napple\n").expect("write core command input");
    let input = input.to_str().expect("fixture path is UTF-8");
    let sort = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/sort.xsh");
    let wc = Path::new(cargo_env!("CARGO_MANIFEST_DIR")).join("core/wc.xsh");
    let cases: [(&str, &Path, &[&str]); 13] = [
        ("arguments", &greet, &["a", "b c"]),
        ("traceback", &failing, &[]),
        ("dynamic module", &dynamic, &[]),
        ("subcommand", &tool, &["repo", "check", "--repo", "/x"]),
        ("rest subcommand", &tool, &["status", "a", "b"]),
        ("declared help", &tool, &["--help"]),
        ("usage error", &tool, &["repo", "sync-all"]),
        ("selected subcommand", &selected, &["repo", "sync-all", "mirror", "--jobs=5"]),
        ("selected help", &selected, &["repo", "check", "--help"]),
        ("selected usage error", &selected, &["repo", "check", "--deep-scan=maybe"]),
        ("core sort", &sort, &[input]),
        ("core wc", &wc, &["-l", input]),
        ("core sort usage error", &sort, &["--no-such-option"]),
    ];
    assert!(String::from_utf8_lossy(&xsh(&failing, &[], None).stderr).contains("call path:"));
    for (index, (label, script, args)) in cases.into_iter().enumerate() {
        assert_cached_runs_match(label, script, args, &fixture.cache(&index.to_string()));
    }
    let shared = fixture.cache("shared");
    for args in [&["repo", "check"][..], &["status", "z"], &["repo", "check"], &["--help"]] {
        assert_cached_runs_match("shared selected cache", &selected, args, &shared);
    }
}

#[test]
fn prepared_cache_stores_nothing_for_rejected_programs() {
    let fixture = Fixture::new();
    let rejected = fixture.script("rejected.xsh", "let count: Int = \"many\"\nprint count\n");
    let cache = fixture.cache("rejected");
    let expected = xsh(&rejected, &[], None);
    assert_eq!(expected.status.code(), Some(2));
    for _ in 0..2 {
        assert_same_run("rejected", &expected, &xsh(&rejected, &[], Some(&cache)));
        assert!(stored_entries(&cache).is_empty());
    }
}

#[test]
fn prepared_cache_rebuilds_after_a_module_edit() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let cache = fixture.cache("edit");
    let before = assert_cached_runs_match("before edit", &greet, &[], &cache);
    std::fs::write(fixture.root.path().join("helper.xsh"), HELPER.replace("{ 1 }", "{ 2 }")).expect("edit helper module");
    let edited = xsh(&greet, &[], Some(&cache));
    assert_same_run("after edit", &xsh(&greet, &[], None), &edited);
    assert_eq!(edited.stdout, b"2\n");
    let after = stored_entries(&cache);
    assert!(after.keys().any(|name| !before.contains_key(name)), "the edited closure reused the old prepared program");
    std::fs::write(fixture.root.path().join("helper.xsh"), HELPER).expect("restore helper module");
    assert_eq!(xsh(&greet, &[], Some(&cache)).stdout, b"1\n");
    assert_eq!(stored_entries(&cache), after, "restoring the module did not reuse its prepared program");
}

struct Envelope {
    identity: std::ops::Range<usize>,
    payload: std::ops::Range<usize>,
    length: std::ops::Range<usize>,
}

fn envelope(bytes: &[u8]) -> Envelope {
    let word = |at: usize| usize::try_from(u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())).unwrap();
    assert_eq!(&bytes[..8], b"XSHPREP1");
    let identity = 16..16 + word(8);
    let tag = identity.end + 32;
    let length = tag + 8 + word(tag);
    let payload = length + 8..length + 8 + word(length);
    assert_eq!(payload.end + CHECKSUM_BYTES, bytes.len());
    Envelope { identity, payload, length: length..length + 8 }
}

fn reseal(mut bytes: Vec<u8>) -> Vec<u8> {
    let body = bytes.len() - CHECKSUM_BYTES;
    let checksum = *blake3::hash(&bytes[..body]).as_bytes();
    bytes[body..].copy_from_slice(&checksum);
    bytes
}

#[test]
fn prepared_cache_rebuilds_damaged_entries() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint f\"args {args.join(\",\")} {helper.value()}\"\n");
    let cache = fixture.cache("damage");
    let expected = xsh(&greet, &["x"], None);
    let stored = assert_cached_runs_match("undamaged", &greet, &["x"], &cache);
    let [(name, original)] = stored.into_iter().collect::<Vec<_>>().try_into().expect("one whole-entry image");
    let path = cache.join(&name);
    let layout = envelope(&original.bytes);
    let damages: [(&str, Box<dyn Fn(&[u8]) -> Vec<u8>>); 7] = [
        ("truncated", Box::new(|bytes| bytes[..bytes.len() - 1].to_vec())),
        ("empty", Box::new(|_| Vec::new())),
        ("unsealed payload byte", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start + layout.payload.len() / 2] ^= 0x40;
            bytes
        })),
        ("other runtime identity", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.identity.start] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed image magic", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed source table", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes[layout.payload.start + 40] ^= 0x01;
            reseal(bytes)
        })),
        ("resealed truncated payload", Box::new(|bytes| {
            let mut bytes = bytes.to_vec();
            bytes.remove(layout.payload.end - 1);
            let length = (layout.payload.len() as u64 - 1).to_le_bytes();
            bytes[layout.length.clone()].copy_from_slice(&length);
            reseal(bytes)
        })),
    ];
    for (label, damage) in &damages {
        std::fs::write(&path, damage(&original.bytes)).expect("damage cache entry");
        let damaged_inode = std::fs::metadata(&path).expect("stat damaged entry").ino();
        assert_same_run(label, &expected, &xsh(&greet, &["x"], Some(&cache)));
        let rebuilt = stored_entries(&cache).remove(&name).expect("rebuilt entry");
        assert_ne!(rebuilt.inode, damaged_inode, "{label}: the damaged entry was not replaced");
        assert_eq!(rebuilt.bytes, original.bytes, "{label}: the rebuilt entry differs from the original");
    }

    let elsewhere = fixture.root.path().join("elsewhere.xshprep");
    std::fs::write(&elsewhere, &original.bytes).expect("copy entry");
    std::fs::remove_file(&path).expect("remove entry");
    std::os::unix::fs::symlink(&elsewhere, &path).expect("plant symlink");
    assert_same_run("symlinked entry", &expected, &xsh(&greet, &["x"], Some(&cache)));
    assert!(std::fs::symlink_metadata(&path).expect("stat replaced entry").file_type().is_file());

    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o770)).expect("share cache directory");
    std::fs::remove_file(&path).expect("remove entry");
    assert_same_run("shared directory", &expected, &xsh(&greet, &["x"], Some(&cache)));
    assert!(stored_entries(&cache).is_empty(), "a group-writable cache directory received an entry");
    std::fs::set_permissions(&cache, std::fs::Permissions::from_mode(0o700)).expect("restore cache directory");
}

#[test]
fn prepared_cache_is_disabled_by_an_empty_setting() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "print \"plain\"\n");
    let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
    let output = command.arg(&greet).env(CACHE_ENV, "").current_dir(fixture.root.path()).output().expect("run xsh");
    assert_same_run("empty setting", &xsh(&greet, &[], None), &output);
    let names = std::fs::read_dir(fixture.root.path()).expect("list fixture").map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!(names.len(), 3, "an empty cache setting wrote files: {names:?}");
}

#[test]
fn prepared_cache_defaults_to_the_user_cache_directory_and_turns_off_by_setting() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let home = fixture.root.path().join("home");
    let xdg = fixture.root.path().join("xdg");
    std::fs::create_dir(&home).expect("create home");
    let run = |setting: Option<&str>, xdg_cache: Option<&Path>| {
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        command.arg(&greet).env("HOME", &home).env_remove("XDG_CACHE_HOME").env_remove(CACHE_ENV).stdin(Stdio::null());
        if let Some(setting) = setting {
            command.env(CACHE_ENV, setting);
        }
        if let Some(xdg_cache) = xdg_cache {
            command.env("XDG_CACHE_HOME", xdg_cache);
        }
        command.output().expect("run xsh")
    };
    let expected = xsh(&greet, &[], None);
    let default = if cfg!(target_os = "macos") { home.join("Library/Caches/xsh/prepared") } else { home.join(".cache/xsh/prepared") };
    for setting in ["off", "", "relative/cache"] {
        assert_same_run(setting, &expected, &run(Some(setting), None));
        assert!(!home.join(".cache").exists() && !home.join("Library").exists() && !fixture.root.path().join("relative").exists(), "{setting:?} wrote a cache");
    }
    assert_same_run("default cold", &expected, &run(None, None));
    let stored = stored_entries(&default);
    assert!(!stored.is_empty(), "the default run stored nothing in {}", default.display());
    assert_eq!(std::fs::metadata(&default).expect("stat default cache").permissions().mode() & 0o777, 0o700);
    assert_same_run("default warm", &expected, &run(None, None));
    assert_eq!(stored_entries(&default), stored, "the warm default run rebuilt its prepared program");
    if !cfg!(target_os = "macos") {
        assert_same_run("xdg cold", &expected, &run(None, Some(&xdg)));
        assert!(!stored_entries(&xdg.join("xsh/prepared")).is_empty(), "XDG_CACHE_HOME was not used");
    }
}

#[test]
fn prepared_cache_never_creates_a_missing_home() {
    let fixture = Fixture::new();
    let greet = fixture.script("greet.xsh", "use helper\nprint (helper.value())\n");
    let home = fixture.root.path().join("missing-home");
    let xdg = fixture.root.path().join("xdg");
    let run = |xdg_cache: Option<&Path>| {
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        command.arg(&greet).env("HOME", &home).env_remove("XDG_CACHE_HOME").env_remove(CACHE_ENV).stdin(Stdio::null());
        if let Some(xdg_cache) = xdg_cache {
            command.env("XDG_CACHE_HOME", xdg_cache);
        }
        command.output().expect("run xsh")
    };
    let expected = xsh(&greet, &[], None);
    assert_same_run("missing home", &expected, &run(None));
    assert!(!home.exists(), "a run created the missing home directory {}", home.display());
    if !cfg!(target_os = "macos") {
        assert_same_run("missing home with XDG_CACHE_HOME", &expected, &run(Some(&xdg)));
        assert!(!stored_entries(&xdg.join("xsh/prepared")).is_empty(), "XDG_CACHE_HOME was not used");
        assert!(!home.exists(), "a run with XDG_CACHE_HOME created the missing home directory");
    }
}

#[test]
fn prepared_cache_keys_include_import_resolution() {
    let fixture = Fixture::new();
    let failing_helper = "##! Shared.\nproc inner() -> Result[Int, Error] {\n  fail \"helper failed\"\n}\n## Value.\nexport proc value() -> Result[Int, Error] {\n  let v = inner()?\n  Ok(v)\n}\n";
    let first = fixture.root.path().join("first");
    let second = fixture.root.path().join("second");
    for directory in [&first, &second] {
        std::fs::create_dir(directory).expect("create module directory");
        std::fs::write(directory.join("shared.xsh"), failing_helper).expect("write shared module");
    }
    let entry_directory = fixture.root.path().join("entry");
    std::fs::create_dir(&entry_directory).expect("create entry directory");
    let entry = entry_directory.join("main.xsh");
    std::fs::write(&entry, "use shared\nprint (shared.value()?)\n").expect("write entry");
    let cache = fixture.cache("resolution");
    let run = |module_path: &[&Path], cache: Option<&Path>| {
        let joined = std::env::join_paths(module_path).expect("join module path");
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        command.arg(&entry).env("XSH_MODULE_PATH", joined).env(CACHE_ENV, cache.map_or(Path::new("off"), |cache| cache)).stdin(Stdio::null());
        command.output().expect("run xsh")
    };
    let first_expected = run(&[&first, &second], None);
    let second_expected = run(&[&second, &first], None);
    assert_eq!(first_expected.status.code(), Some(3));
    assert_ne!(first_expected.stderr, second_expected.stderr, "the traceback should name the resolved module");
    assert_same_run("first order cold", &first_expected, &run(&[&first, &second], Some(&cache)));
    let first_stored = stored_entries(&cache);
    assert!(!first_stored.is_empty(), "the first resolution stored no prepared program");
    assert_same_run("second order", &second_expected, &run(&[&second, &first], Some(&cache)));
    assert!(stored_entries(&cache).len() > first_stored.len(), "a different resolution reused the first prepared program");
    assert_same_run("first order warm", &first_expected, &run(&[&first, &second], Some(&cache)));
}
