use super::common::*;

#[test]
fn own_rss_observation_preserves_cli_output_and_status() {
    const SELECTOR: &str = "XSH_OWN_RSS_OBSERVATION";
    const MARKER: &str = "xsh-own-rss-observation ";
    let fixtures = [
        ("print \"rss stdout\"\neprint \"rss stderr\"\n", 0),
        ("print \"rss stdout\"\neprint \"rss stderr\"\nproc load() -> Result[Int] {\n  fail \"no configuration\"\n}\n\nlet value = load()?\n", 3),
    ];
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("observation.xsh");
    for (source, expected_status) in fixtures {
        std::fs::write(&script, source).unwrap();
        let run = |selector: Option<&str>| {
            let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
            command.arg(&script)
                .env("LC_ALL", "C")
                .env("XSH_PREPARED_CACHE", "off")
                .env_remove("XSH_PREPARED_CACHE_RECEIPT")
                .env_remove("XSH_NATIVE_TEST_DISPATCH")
                .env_remove(SELECTOR)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if let Some(value) = selector {
                command.env(SELECTOR, value);
            }
            let child = command.spawn().unwrap();
            let pid = child.id();
            (pid, child.wait_with_output().unwrap())
        };
        let (_, baseline) = run(None);
        assert_eq!(baseline.status.code(), Some(expected_status));
        assert_eq!(baseline.stdout, b"rss stdout\n");
        assert!(String::from_utf8_lossy(&baseline.stderr).contains("rss stderr"));
        if expected_status != 0 {
            assert!(String::from_utf8_lossy(&baseline.stderr).contains("no configuration"));
        }
        assert!(!String::from_utf8_lossy(&baseline.stderr).contains(MARKER));
        for selector in ["0", "unexpected"] {
            let (_, actual) = run(Some(selector));
            assert_eq!(actual.status, baseline.status);
            assert_eq!(actual.stdout, baseline.stdout);
            assert_eq!(actual.stderr, baseline.stderr);
        }
        let (pid, observed) = run(Some("1"));
        assert_eq!(observed.status, baseline.status);
        assert_eq!(observed.stdout, baseline.stdout);
        let text = std::str::from_utf8(&observed.stderr).unwrap();
        assert_eq!(text.lines().filter(|line| line.starts_with(MARKER)).count(), 1);
        let marker = text.strip_suffix('\n').unwrap().rsplit('\n').next().unwrap();
        let prefix = format!("{MARKER}version=1 pid={pid} source=linux-proc-self-status-vmhwm point=after-program-return peak_rss_bytes=");
        let peak = marker.strip_prefix(&prefix).unwrap();
        let original = observed.stderr.len() - marker.len() - 1;
        assert_eq!(&observed.stderr[..original], baseline.stderr.as_slice());
        #[cfg(target_os = "linux")]
        assert!(!peak.is_empty() && peak.bytes().all(|byte| byte.is_ascii_digit()) && peak.parse::<u64>().unwrap() > 0);
        #[cfg(not(target_os = "linux"))]
        assert_eq!(peak, "null");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
use xsh::process::{
    ChildWaitOutcome, FileRedirectionMode, ProcessGroup, ProcessInvocation, ProcessRedirection,
    ProcessSegmentStatusKind, ProcessStatusKind, RedirectionStream,
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn test_helper() -> &'static str {
    cargo_env!("CARGO_BIN_EXE_xsh-test-helper")
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct ProcessGroupGuard(Option<libc::pid_t>);

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        if let Some(pgid) = self.0
            && process_group_exists(pgid)
        {
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
            let _ = wait_for_process_group_exit(pgid, Duration::from_secs(2));
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct ScriptChild(Child);

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl ScriptChild {
    fn child(&mut self) -> &mut Child {
        &mut self.0
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for ScriptChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn process_group_exists(pgid: libc::pid_t) -> bool {
    if unsafe { libc::kill(-pgid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_process_group_exit(pgid: libc::pid_t, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !process_group_exists(pgid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    !process_group_exists(pgid)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sigterm_cancels_live_spawned_process_handles() {
    let root = temp_path("spawn-signal-cancel-root");
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let leaked = root.join("leaked");
    let shell = "trap '' TERM; (sleep 2; printf leaked > \"$2\") & printf ready > \"$1\"; wait";
    let source = format!(
        "\
let ready = Path({})
let leaked = Path({})
let command = process.command_argv(\"sh\", [\"sh\", \"-c\", {}, \"sh\", ready.display(), leaked.display()])
let h = spawn command?
while true {{
  time.sleep(50ms)?
}}
",
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(leaked.to_str().unwrap()),
        xsh_string_literal(shell)
    );

    let output =
        run_cancelable_temp_script("cancel-live-spawn", &source, [], &ready, libc::SIGTERM);

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("canceled"), "{stderr}");
    std::thread::sleep(Duration::from_millis(2300));
    assert!(!leaked.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sigterm_during_script_source_read_is_not_lost_before_execution() {
    use std::os::unix::fs::OpenOptionsExt;

    let source = temp_path("signal-during-source-read");
    let source_c = std::ffi::CString::new(source.as_os_str().as_bytes())
        .expect("FIFO path has no NUL bytes");
    assert_eq!(unsafe { libc::mkfifo(source_c.as_ptr(), 0o600) }, 0);

    let mut child = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&source)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn xsh on FIFO source");

    // Opening the FIFO proves xsh has installed its handlers and entered the
    // source read. Keep the writer open after the complete source bytes so
    // preparation cannot finish until after SIGTERM is delivered.
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut writer = loop {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).custom_flags(libc::O_NONBLOCK);
        match options.open(&source) {
            Ok(writer) => break writer,
            Err(error) if error.raw_os_error() == Some(libc::ENXIO) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&source);
                    panic!("xsh did not open the FIFO source");
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&source);
                panic!("open FIFO source writer: {error}");
            }
        }
    };
    writer.write_all(b"print \"ran\"\n").expect("write script source");
    let result = unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
    assert_eq!(result, 0, "send SIGTERM during source read");
    drop(writer);

    let status = wait_child_status(&mut child, Duration::from_secs(5));
    let mut stdout = Vec::new();
    child.stdout.take().expect("child stdout").read_to_end(&mut stdout).unwrap();
    let mut stderr = Vec::new();
    child.stderr.take().expect("child stderr").read_to_end(&mut stderr).unwrap();
    let _ = std::fs::remove_file(&source);

    assert_eq!(status.code(), Some(3), "{stderr:?}");
    assert!(stdout.is_empty(), "script body ran after SIGTERM: {stdout:?}");
    assert!(stderr.is_empty(), "unexpected idle cancellation diagnostic: {stderr:?}");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const SHARED_MODULE: &[u8] = b"##! Shared.\n\n## One.\nexport pure one() -> Int { 1 }\n";

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct PreparationRun {
    root: PathBuf,
    child: Child,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl PreparationRun {
    fn blocked_on_module(name: &str, entry: &str, modules: &[(String, String)], receipt: bool) -> Self {
        use std::os::unix::process::CommandExt;

        let root = temp_path(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create preparation signal root");
        std::fs::write(root.join("main.xsh"), entry).expect("write entry script");
        for (module, source) in modules {
            std::fs::write(root.join(format!("{module}.xsh")), source).expect("write module");
        }
        let module = std::ffi::CString::new(root.join("shared.xsh").as_os_str().as_bytes())
            .expect("FIFO path has no NUL bytes");
        assert_eq!(unsafe { libc::mkfifo(module.as_ptr(), 0o600) }, 0);
        let mut command = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        command
            .arg(root.join("main.xsh"))
            .env("XSH_PREPARED_CACHE", "off")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command.env_remove("XSH_PREPARED_CACHE_RECEIPT");
        if receipt {
            command.env("XSH_PREPARED_CACHE_RECEIPT", root.join("receipt.jsonl"));
        }
        // A shell starts background jobs with SIGINT ignored, and xsh keeps an
        // inherited ignored disposition, so the test sets both explicitly.
        unsafe {
            command.pre_exec(|| {
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGTERM, libc::SIG_DFL);
                Ok(())
            });
        }
        let child = command.spawn().expect("spawn xsh");
        Self { root, child }
    }

    fn module_writer(&mut self) -> std::fs::File {
        use std::os::unix::fs::OpenOptionsExt;

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).custom_flags(libc::O_NONBLOCK);
            match options.open(self.root.join("shared.xsh")) {
                Ok(writer) => return writer,
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) && Instant::now() < deadline => {
                    if let Some(status) = self.child.try_wait().expect("poll xsh") {
                        panic!("xsh exited before reading its module: {status}");
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => {
                    let _ = self.child.kill();
                    panic!("open module FIFO writer: {error}");
                }
            }
        }
    }

    // macOS can interrupt a reader still sleeping in open(2) on the FIFO; the
    // reader leaves the FIFO and std retries the open. A write in that window
    // fails with EPIPE, and a write before it is discarded, so the retried
    // open waits for a writer that has already gone. Linux completes the open
    // once a writer exists. The module is therefore offered again whenever
    // xsh is reading the FIFO and has not exited.
    fn signal_then_send_module(&mut self, signal: i32) {
        use std::os::unix::fs::OpenOptionsExt;

        let mut writer = self.module_writer();
        self.signal(signal);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match writer.write_all(SHARED_MODULE) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {}
                Err(error) => panic!("write module: {error}"),
            }
            drop(writer);
            let settle = Instant::now() + Duration::from_millis(200);
            while Instant::now() < settle {
                if self.child.try_wait().expect("poll xsh").is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut options = std::fs::OpenOptions::new();
            options.write(true).custom_flags(libc::O_NONBLOCK);
            match options.open(self.root.join("shared.xsh")) {
                Ok(reopened) if Instant::now() < deadline => writer = reopened,
                _ => return,
            }
        }
    }

    fn signal(&self, signal: i32) {
        assert_eq!(unsafe { libc::kill(self.child.id() as libc::pid_t, signal) }, 0);
    }

    fn finish(mut self, bound: Duration) -> (std::process::ExitStatus, Duration, String, String, Option<String>) {
        let started = Instant::now();
        let status = wait_child_status(&mut self.child, bound);
        let elapsed = started.elapsed();
        let mut stdout = String::new();
        self.child.stdout.take().expect("stdout").read_to_string(&mut stdout).expect("read stdout");
        let mut stderr = String::new();
        self.child.stderr.take().expect("stderr").read_to_string(&mut stderr).expect("read stderr");
        let receipt = match std::fs::read_to_string(self.root.join("receipt.jsonl")) {
            Ok(receipt) => Some(receipt),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("read receipt: {error}"),
        };
        let _ = std::fs::remove_dir_all(&self.root);
        (status, elapsed, stdout, stderr, receipt)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn signal_recorded_before_the_first_statement_cancels_the_run() {
    for (signal, name) in [(libc::SIGINT, "INT"), (libc::SIGTERM, "TERM")] {
        for hook in [false, true] {
            let hook_source = if hook { format!("on {name} [] {{\n  print \"hook\"\n}}\n") } else { String::new() };
            let entry = format!("{hook_source}use shared\nprint \"ran\"\n");
            let mut run = PreparationRun::blocked_on_module(&format!("pending-{name}-{hook}"), &entry, &[], true);
            let pid = run.child.id();
            run.signal_then_send_module(signal);
            let (status, _, stdout, stderr, receipt) = run.finish(Duration::from_secs(20));
            assert_eq!(status.code(), Some(3), "{name} hook={hook}: {stderr}");
            assert_eq!(stdout, "", "{name} hook={hook}: a statement ran");
            assert_eq!(stderr, "", "{name} hook={hook}");
            let receipt = receipt.expect("canceled preparation wrote its requested receipt");
            let line = receipt.strip_suffix('\n').expect("receipt ends with a newline");
            assert!(!line.contains('\n'), "{name} hook={hook}: duplicate receipt: {receipt}");
            xsh::host::json::parse(line).expect("valid JSON receipt");
            let expected = format!(
                r#"{{"receipt":"xsh-prepared-cache","version":1,"pid":{pid},"policy":"off","entry":{{"lookup":"disabled","store":"none","proof":"none"}},"canceled":true,"#
            );
            assert!(line.starts_with(&expected), "{name} hook={hook}: {line}");
        }
    }
}

const SLOW_MODULES: usize = 16;
const SLOW_MODULE_PROCS: usize = 500;

fn slow_preparation_modules() -> Vec<(String, String)> {
    (0..SLOW_MODULES).map(|module| {
        let mut source = format!("##! Generated module {module}.\n");
        for step in 0..SLOW_MODULE_PROCS {
            source.push_str(&format!(
                "\n## Step {step}.\nexport proc step{step}(xs: List[Int], k: Int) -> Int {{\n  \
                 let ys = [x * {scale} + k for x in xs if x > {floor}]\n  var total = 0\n  \
                 for y in ys {{\n    if y % 3 == 0 {{ total += y }} else {{ total -= 1 }}\n  }}\n  \
                 let r = {{a: total, b: ys.len()}}\n  r.a + r.b\n}}\n",
                scale = step + 1,
                floor = step % 7,
            ));
        }
        (format!("gen{module}"), source)
    }).collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn signal_during_a_slow_preparation_ends_it_with_or_without_a_hook() {
    let modules = slow_preparation_modules();
    let uses: String = (0..SLOW_MODULES).map(|module| format!("use gen{module}\n")).collect();
    for (signal, name) in [(libc::SIGINT, "INT"), (libc::SIGTERM, "TERM")] {
        for hook in [false, true] {
            let hook_source = if hook { format!("on {name} [] {{\n  print \"hook\"\n}}\n") } else { String::new() };
            let entry = format!("{hook_source}use shared\n{uses}print f\"{{gen0.step0([1], 0)}}\"\n");
            let mut run = PreparationRun::blocked_on_module(&format!("slow-preparation-{name}-{hook}"), &entry, &modules, false);
            let mut writer = run.module_writer();
            writer.write_all(SHARED_MODULE).expect("write module");
            drop(writer);
            std::thread::sleep(Duration::from_millis(200));
            run.signal(signal);
            let (status, elapsed, stdout, stderr, receipt) = run.finish(Duration::from_secs(120));
            assert!(receipt.is_none(), "an unrequested receipt was written");
            assert_eq!(status.code(), Some(3), "{name} hook={hook}: {stderr}");
            assert_eq!(stdout, "", "{name} hook={hook}");
            assert_eq!(stderr, "", "{name} hook={hook}");
            assert!(elapsed < Duration::from_secs(1), "{name} hook={hook} took {elapsed:?} to end preparation");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn signal_while_one_huge_function_is_prepared_ends_it() {
    let mut entry = String::from("use shared\nproc big() [error] -> Int {\n  var total = 0\n");
    for step in 0..40_000 {
        entry.push_str(&format!("  let v{step} = total + {step}\n  total = v{step} * 2 % 1000003\n"));
    }
    entry.push_str("  total\n}\nprint f\"{big()}\"\n");
    for delay in [200, 400] {
        let mut run = PreparationRun::blocked_on_module(&format!("huge-function-{delay}"), &entry, &[], false);
        let mut writer = run.module_writer();
        writer.write_all(SHARED_MODULE).expect("write module");
        drop(writer);
        std::thread::sleep(Duration::from_millis(delay));
        run.signal(libc::SIGTERM);
        let (status, elapsed, stdout, stderr, _) = run.finish(Duration::from_secs(120));
        assert_eq!(status.code(), Some(3), "after {delay} ms: {stderr}");
        assert_eq!(stdout, "", "after {delay} ms");
        assert_eq!(stderr, "", "after {delay} ms");
        assert!(elapsed < Duration::from_secs(1), "after {delay} ms: took {elapsed:?} to end preparation");
    }
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
#[test]
fn sigterm_cancels_live_net_jobs_without_a_signal_hook() {
    let root = temp_path("net-job-signal-cancel-root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create net signal test root");
    let request_started = root.join("request-started");
    let ready = root.join("ready");
    let server = SignalNetServer::spawn(request_started.clone(), None);
    let source = format!(
        "\
let request_started = Path({})
let ready = Path({})
let job = net.start({{
  method: \"GET\",
  url: {},
}})?
while ! request_started.exists()? {{
  time.sleep(1ms)?
}}
ready.write(\"ready\")?
while true {{
  time.sleep(20ms)?
}}
",
        xsh_string_literal(request_started.to_str().expect("UTF-8 request marker")),
        xsh_string_literal(ready.to_str().expect("UTF-8 ready marker")),
        xsh_string_literal(&server.url),
    );

    let output = run_cancelable_temp_script(
        "cancel-live-net-job-no-hook",
        &source,
        [],
        &ready,
        libc::SIGTERM,
    );

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("canceled"), "{stderr}");
    server.join();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
#[test]
fn signal_hook_finishes_before_canceling_a_net_job_that_completed_during_the_hook() {
    let root = temp_path("net-job-signal-hook-root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create net hook test root");
    let request_started = root.join("request-started");
    let hook_started = root.join("hook-started");
    let hook_ran = root.join("hook-ran");
    let ready = root.join("ready");
    let server = SignalNetServer::spawn(request_started.clone(), Some(hook_started.clone()));
    let source = format!(
        "\
let request_started = Path({})
let hook_started = Path({})
let hook_ran = Path({})
let ready = Path({})
on TERM [fs, time, error] {{
  hook_started.write(\"started\")?
  hook_ran.write(\"ran\")?
  time.sleep(100ms)?
}}
let job = net.start({{
  method: \"GET\",
  url: {},
}})?
while ! request_started.exists()? {{
  time.sleep(1ms)?
}}
ready.write(\"ready\")?
while true {{
  time.sleep(20ms)?
}}
",
        xsh_string_literal(request_started.to_str().expect("UTF-8 request marker")),
        xsh_string_literal(hook_started.to_str().expect("UTF-8 hook marker")),
        xsh_string_literal(hook_ran.to_str().expect("UTF-8 hook result marker")),
        xsh_string_literal(ready.to_str().expect("UTF-8 ready marker")),
        xsh_string_literal(&server.url),
    );

    let output = run_cancelable_temp_script(
        "cancel-live-net-job-hook",
        &source,
        ["--trace", "--raw"],
        &ready,
        libc::SIGTERM,
    );

    assert_eq!(output.status.code(), Some(3));
    assert!(hook_ran.exists(), "signal hook did not run");
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    let hook_exit = stderr
        .find("kind=signal.hook.exit")
        .expect("signal hook exit trace");
    let net_cancel = stderr
        .find("kind=net.job.shutdown_cancel")
        .expect("net shutdown cancellation trace");
    assert!(
        hook_exit < net_cancel,
        "net job canceled before hook exited:\n{stderr}"
    );
    server.join();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
#[test]
fn active_networking_does_not_block_process_spawn_boundaries() {
    let root = temp_path("net-process-spawn-boundaries-root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create net process test root");
    let request_started = root.join("request-started");
    let ready = root.join("ready");
    let server = SignalNetServer::spawn(request_started.clone(), None);
    let source = format!(
        "\
let request_started = Path({})
let ready = Path({})
let job = net.start({{
  method: \"GET\",
  url: {},
}})?
while ! request_started.exists()? {{
  time.sleep(1ms)?
}}
var attempts = 0
while attempts < 8 {{
  let _ = process.run(process.command_argv(\"true\", [\"true\"]))?
  let spawned = spawn process.command_argv(\"true\", [\"true\"]) ?
  let _ = wait spawned?
  run true | run true ?
  let _ = process.run(process.command_argv(\"true\", [\"true\"], new_session: true))?
  attempts += 1
}}
ready.write(\"ready\")?
while true {{
  time.sleep(20ms)?
}}
",
        xsh_string_literal(request_started.to_str().expect("UTF-8 request marker")),
        xsh_string_literal(ready.to_str().expect("UTF-8 ready marker")),
        xsh_string_literal(&server.url),
    );

    let output = run_cancelable_temp_script(
        "active-net-process-spawn-boundaries",
        &source,
        [],
        &ready,
        libc::SIGTERM,
    );

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert!(stderr.contains("canceled"), "{stderr}");
    server.join();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
#[test]
fn sigterm_drains_process_net_job_and_parallel_workers_with_trace_parentage() {
    let root = tempfile::TempDir::new().expect("create mixed work root");
    let request_started = root.path().join("request-started");
    let process_ready = root.path().join("process-ready");
    let stream_ready = root.path().join("stream-ready");
    let process_leaked = root.path().join("process-leaked");
    let worker_leaked = root.path().join("worker-leaked");
    let server = SignalNetServer::spawn(request_started.clone(), None);
    let shell = "trap '' TERM; (sleep 2; printf leaked > \"$2\") & printf ready > \"$1\"; wait";
    // The HTTP server and signal injection are host boundaries; the script
    // asserts the resource lifecycle through XSH's public operations.
    let source = format!(
        "\
let request_started = Path({})
let process_ready = Path({})
let stream_ready = Path({})
let process_leaked = Path({})
let worker_leaked = Path({})
let child = spawn process.command_argv(\"sh\", [\"sh\", \"-c\", {}, \"sh\", process_ready.display(), process_leaked.display()]) ?
let job = net.start({{method: \"GET\", url: {}}})?
while ! request_started.exists()? or ! process_ready.exists()? {{
  time.sleep(1ms)?
}}
let values = [1, 2] |> par-map(jobs: 2) {{ |value|
  stream_ready.write(\"ready\")?
  time.sleep(2s)?
  worker_leaked.write(\"leaked\")?
  value
}} |> collect()
print ${{values.len()}}
",
        xsh_string_literal(request_started.to_str().expect("UTF-8 request marker")),
        xsh_string_literal(process_ready.to_str().expect("UTF-8 process marker")),
        xsh_string_literal(stream_ready.to_str().expect("UTF-8 stream marker")),
        xsh_string_literal(process_leaked.to_str().expect("UTF-8 process leak marker")),
        xsh_string_literal(worker_leaked.to_str().expect("UTF-8 worker leak marker")),
        xsh_string_literal(shell),
        xsh_string_literal(&server.url),
    );

    let output = run_cancelable_temp_script(
        "cancel-mixed-owned-work",
        &source,
        ["--trace", "--raw"],
        &stream_ready,
        libc::SIGTERM,
    );

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 trace");
    assert!(stderr.contains("canceled"), "{stderr}");
    let mut trace = BTreeMap::new();
    for line in stderr.lines().filter(|line| line.starts_with("id=")) {
        let fields = line.split_whitespace().take(4).collect::<Vec<_>>();
        let id = fields[0]
            .strip_prefix("id=")
            .expect("trace event id")
            .parse::<u64>()
            .expect("numeric trace event id");
        let parent = fields[1].strip_prefix("parent=").expect("trace parent");
        let parent = (parent != "-").then(|| parent.parse::<u64>().expect("numeric trace parent"));
        let kind = fields[3].strip_prefix("kind=").expect("trace kind");
        trace.insert(id, (parent, kind.to_string()));
    }
    let root_id = trace
        .iter()
        .find_map(|(id, (parent, kind))| {
            (parent.is_none() && kind == "script.enter").then_some(*id)
        })
        .expect("script trace root");
    for kind in [
        "spawn.start",
        "net.job.accepted",
        "net.job.shutdown_cancel",
        "parallel.job.start",
        "parallel.job.end",
    ] {
        let id = trace
            .iter()
            .find_map(|(id, (_, event_kind))| (event_kind == kind).then_some(*id))
            .unwrap_or_else(|| panic!("missing {kind}:\n{stderr}"));
        let mut cursor = Some(id);
        for _ in 0..trace.len() {
            if cursor == Some(root_id) {
                break;
            }
            cursor = cursor.and_then(|event_id| trace.get(&event_id).and_then(|event| event.0));
        }
        assert_eq!(cursor, Some(root_id), "orphaned {kind}:\n{stderr}");
    }
    assert!(server.join(), "network connection survived cancellation");
    std::thread::sleep(Duration::from_millis(2300));
    assert!(
        !process_leaked.exists(),
        "spawned process survived cancellation"
    );
    assert!(
        !worker_leaked.exists(),
        "parallel worker survived cancellation"
    );
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
struct SignalNetServer {
    url: String,
    handle: std::thread::JoinHandle<bool>,
}

#[cfg(all(feature = "net", any(target_os = "linux", target_os = "macos")))]
impl SignalNetServer {
    fn spawn(request_started: PathBuf, release_response: Option<PathBuf>) -> Self {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("bind signal HTTP listener");
        let addr = listener.local_addr().expect("signal HTTP listener address");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept signal HTTP request");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set signal HTTP read timeout");
            let reader_stream = stream.try_clone().expect("clone signal HTTP stream");
            let mut reader = BufReader::new(reader_stream);
            let mut request_line = String::new();
            reader
                .read_line(&mut request_line)
                .expect("read signal HTTP request line");
            assert!(request_line.starts_with("GET "), "{request_line:?}");
            loop {
                let mut line = String::new();
                reader
                    .read_line(&mut line)
                    .expect("read signal HTTP header");
                if line == "\r\n" || line == "\n" || line.is_empty() {
                    break;
                }
            }
            std::fs::write(&request_started, "started").expect("write signal request marker");

            if let Some(release_response) = release_response {
                let deadline = Instant::now() + Duration::from_secs(3);
                while !release_response.exists() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(2));
                }
                assert!(
                    release_response.exists(),
                    "signal hook did not release HTTP response"
                );
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .expect("write signal HTTP response");
                stream.flush().expect("flush signal HTTP response");
            }

            let mut byte = [0_u8; 1];
            match stream.read(&mut byte) {
                Ok(0) => true,
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => true,
                _ => false,
            }
        });
        Self {
            url: format!("http://{addr}"),
            handle,
        }
    }

    fn join(self) -> bool {
        self.handle.join().expect("join signal HTTP server")
    }
}

#[test]
fn process_port_finds_visible_listener_and_example_prints_table() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind listener");
    let port = listener.local_addr().expect("listener addr").port();
    let pid = std::process::id();
    let source = format!(
        "\
type PortProcess = {{
  pid: Int,
  parent_pid: Int,
  command: Str,
  argv: Str,
  argv0: Str,
  user: Str,
  uid: Int,
  protocol: Str,
  local_address: Str,
  local_port: Int,
  local: Str,
  remote_address: Str,
  remote_port: Int,
  remote: Str,
  state: Str,
  fd: Int,
  inode: Int,
}}

let rows: List[PortProcess] = process.port({port})?
|> where .pid == {pid}
let listeners: List[PortProcess] = process.ports()?
|> where .pid == {pid} and .local_port == {port}
let pid_listeners: List[PortProcess] = process.ports({pid})?
|> where .local_port == {port}
let count = rows |> count()
let listener_count = listeners |> count()
let pid_listener_count = pid_listeners |> count()
if count == 0 or listener_count == 0 or pid_listener_count == 0 {{
  print false
}} else {{
  let row = rows[0]
  let listener = listeners[0]
  let pid_listener = pid_listeners[0]
  print ${{row.pid == {pid}}} ${{row.local_port == {port}}} ${{row.local != \"\"}} ${{row.command != \"\"}} ${{row.fd >= 0}} ${{listener.local_port == {port}}} ${{pid_listener.local_port == {port}}}
}}
"
    );
    let output = run_temp_script("process-port", &source);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "true true true true true true true\n"
    );

    let example = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .args(["showcase/px.xsh", "--", "-p", &port.to_string()])
        .output()
        .expect("run px showcase");
    assert!(
        example.status.success(),
        "{}",
        String::from_utf8_lossy(&example.stderr)
    );
    let stdout = String::from_utf8(example.stdout).unwrap();
    assert!(stdout.contains("pid"));
    assert!(stdout.contains("user"));
    assert!(stdout.contains("ports"));
    assert!(stdout.contains(&pid.to_string()));
    assert!(stdout.contains(&port.to_string()));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_test_helper_that_no_test_signals_ends_by_itself() {
    for mode in ["group-leak", "fork-new-session-leak", "ready-sleep", "trap-and-wait"] {
        let root = tempfile::tempdir().expect("private helper fixture");
        let ready = root.path().join("ready");
        let mut helper = ScriptChild(
            Command::new(test_helper())
                .arg(mode)
                .args([&ready, &root.path().join("second")])
                .arg("USR1")
                .env("XSH_TEST_HELPER_SIGNAL_WAIT_MS", "100")
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("start the helper"),
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = helper.child().try_wait().expect("poll the helper") {
                break status;
            }
            assert!(Instant::now() < deadline, "{mode} waits forever");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(status.code(), Some(2), "{mode}");
        if mode == "fork-new-session-leak" {
            let pid = loop {
                match std::fs::read_to_string(&ready) {
                    Ok(pid) => break pid.trim().parse::<libc::pid_t>().expect("the leaked child's pid"),
                    Err(_) => assert!(Instant::now() < deadline, "the leaked child did not start"),
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            let _group = ProcessGroupGuard(Some(pid));
            assert!(wait_for_process_group_exit(pid, Duration::from_secs(10)), "the leaked child waits forever");
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sigterm_cancels_scoped_run_and_process_tree_without_losing_cwd_trace() {
    let root = temp_path("cancel-run-root");
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let leaked = root.join("leaked");
    let source = format!(
        "\
let root = Path({})
let ready = Path({})
let leaked = Path({})
let helper = Path({})
cd (root) {{
  let command = process.command_argv(helper, [\"os-probe\", \"group-leak\", ready.display(), leaked.display()])
  let _ = process.run(command)?
}} ?
",
        xsh_string_literal(root.to_str().unwrap()),
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(leaked.to_str().unwrap()),
        xsh_string_literal(test_helper())
    );

    let output = run_cancelable_temp_script(
        "cancel-scoped-run",
        &source,
        ["--trace", "--raw"],
        &ready,
        libc::SIGTERM,
    );

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("canceled"));
    assert!(stderr.contains("kind=run.end"));
    assert!(stderr.contains("kind=cwd.exit"));
    std::thread::sleep(Duration::from_millis(2300));
    assert!(!leaked.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(target_os = "linux")]
#[test]
fn terminal_ctrl_c_interrupts_and_reaps_the_foreground_job() {
    use ptytest::{CommandSpec, ExitStatus, PtyTest, Scenario, TestEnv};
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};

    struct OwnedJob(std::os::fd::OwnedFd);
    impl Drop for OwnedJob {
        fn drop(&mut self) {
            let _ = pidfd_send_signal(&self.0, Signal::KILL);
        }
    }

    let root = tempfile::tempdir().expect("private foreground job fixture");
    let ready = root.path().join("ready");
    let returned = root.path().join("returned");
    let release = root.path().join("release");
    let cleaned = root.path().join("cleaned");
    let script = root.path().join("foreground.xsh");
    std::fs::write(&script, r#"let helper = Path(args[0])
let ready = Path(args[1])
let returned = Path(args[2])
let release = Path(args[3])
let cleaned = Path(args[4])
defer { cleaned.write("cleaned")? }
let runner = process.current_pid()?
assert unix.foreground_group()? == runner
let status = run.status $helper foreground-ready $ready
assert status.signaled()
assert status.signal_number()? == 2
assert unix.foreground_group()? == runner
returned.write_atomic("returned")?
for _ in range(2000) {
  if release.exists()? { break }
  time.sleep(10ms)
}
assert release.exists()?
"#).expect("write foreground fixture");
    let command = CommandSpec::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&script)
        .arg(test_helper())
        .args([&ready, &returned, &release, &cleaned])
        .current_dir(root.path())
        .env("XSH_PREPARED_CACHE", "off");
    let scenario = Scenario::new("foreground job ctrl-c")
        .expect("valid fixture name")
        .environment(TestEnv::hermetic_ascii().expect("private process environment"))
        .command(command);
    let mut terminal = PtyTest::spawn(scenario).expect("run xsh on a controlling PTY");
    let bound = Duration::from_secs(10);
    let wait_for = |terminal: &mut PtyTest, path: &Path| {
        let deadline = Instant::now() + bound;
        loop {
            match std::fs::read_to_string(path) {
                Ok(value) => break value,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("read fixture marker {path:?}: {error}"),
            }
            assert!(
                terminal.observe_exit().expect("poll xsh").is_none() && Instant::now() < deadline,
                "xsh did not write {path:?}: {:?}",
                String::from_utf8_lossy(terminal.raw_output())
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let pid = wait_for(&mut terminal, &ready).parse::<i32>().expect("foreground child PID");
    let pidfd = pidfd_open(Pid::from_raw(pid).expect("positive child PID"), PidfdFlags::empty())
        .expect("open owned child pidfd");
    let _job = OwnedJob(pidfd);

    terminal.send_bytes(terminal.deadline(bound), b"\x03").expect("type Ctrl+C");
    assert_eq!(wait_for(&mut terminal, &returned), "returned");
    // The script still owns the session and has not exited. An absent job
    // group here proves the runner waited and reaped, not just sent SIGINT.
    let group = unsafe { libc::getpgid(pid) };
    let errno = std::io::Error::last_os_error().raw_os_error();
    assert_eq!((group, errno), (-1, Some(libc::ESRCH)));
    std::fs::write(&release, "release").expect("release xsh");
    assert_eq!(terminal.wait_for_exit(terminal.deadline(bound)).expect("wait for xsh"), ExitStatus::Code(0));
    assert_eq!(std::fs::read_to_string(&cleaned).expect("read cleanup marker"), "cleaned");
    assert_eq!(terminal.finish(terminal.deadline(bound)).expect("reap xsh"), ExitStatus::Code(0));
}

/// The open of the pipe holds the launch back, so the first stage always uses
/// the terminal before the script hands it over.
#[cfg(target_os = "linux")]
#[test]
fn a_foreground_stage_that_uses_the_terminal_early_does_not_hang_the_script() {
    use ptytest::{CommandSpec, ExitStatus, PtyTest, Scenario, TestEnv};
    use std::os::unix::fs::OpenOptionsExt as _;

    let root = tempfile::tempdir().expect("private terminal fixture");
    let pid = root.path().join("pid");
    let pipe = root.path().join("pipe");
    let script = root.path().join("early.xsh");
    std::fs::write(&script, r#"let pipe = Path(args[1])
fs.mkfifo(pipe, mode: 384)
run sh -c "echo $$ > \"$1\"; stty -echo; stty echo; echo finished" sh (args[0]) | run cat > (pipe) ?
"#).expect("write the script");
    let command = CommandSpec::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&script)
        .args([&pid, &pipe])
        .current_dir(root.path())
        .env("XSH_PREPARED_CACHE", "off");
    let scenario = Scenario::new("early terminal use")
        .expect("valid fixture name")
        .environment(TestEnv::hermetic_ascii().expect("private process environment"))
        .command(command);
    let mut terminal = PtyTest::spawn(scenario).expect("run xsh on a controlling PTY");
    let bound = Duration::from_secs(10);
    let stopped = || {
        let pid = std::fs::read_to_string(&pid).ok()?;
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).ok()?;
        Some(stat.rsplit_once(") ")?.1.starts_with('T'))
    };
    let deadline = Instant::now() + bound;
    while stopped() != Some(true) {
        assert!(
            terminal.observe_exit().expect("poll xsh").is_none() && Instant::now() < deadline,
            "the first stage did not reach the terminal: {:?}",
            String::from_utf8_lossy(terminal.raw_output())
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut reader = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&pipe)
        .expect("open the pipe for reading");
    assert_eq!(terminal.wait_for_exit(terminal.deadline(bound)).expect("wait for xsh"), ExitStatus::Code(0));
    let mut written = String::new();
    std::io::Read::read_to_string(&mut reader, &mut written).expect("read the pipe");
    assert_eq!(written, "finished\n");
    assert_eq!(terminal.finish(terminal.deadline(bound)).expect("reap xsh"), ExitStatus::Code(0));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sigint_cancels_byte_pipeline_and_process_tree() {
    let root = temp_path("cancel-pipeline-root");
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let leaked = root.join("leaked");
    let output_path = root.join("pipeline.out");
    let source = format!(
        "\
let helper = Path({})
let ready = Path({})
let leaked = Path({})
let output = Path({})
run ${{helper}} group-leak ${{ready}} ${{leaked}} | run cat > (output) ?
",
        xsh_string_literal(test_helper()),
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(leaked.to_str().unwrap()),
        xsh_string_literal(output_path.to_str().unwrap())
    );

    let output = run_cancelable_temp_script(
        "cancel-pipeline",
        &source,
        ["--trace", "--raw"],
        &ready,
        libc::SIGINT,
    );

    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("canceled"));
    assert!(stderr.contains("kind=pipeline.segment.end"));
    assert!(stderr.contains("kind=pipeline.exit"));
    std::thread::sleep(Duration::from_millis(2300));
    assert!(!leaked.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn sigterm_after_stream_output_cancels_descendants_and_reports_cleanup_failure() {
    let root = temp_path("stream-signal-cleanup-root");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let group_id = root.join("group-id");
    let descendant_ready = root.join("descendant-ready");
    let shell = "printf '%s\\n' \"$$\" > \"$1.tmp\"; mv \"$1.tmp\" \"$1\"; printf 'partial\\n'; (printf ready > \"$2\"; exec sleep 30) & wait";
    let source = format!(
        r#"
let ready = Path({})
let group_id = Path({})
let descendant_ready = Path({})
defer {{ error.fail("secondary cleanup failure")? }}
let lines = run.stream --text sh -c {} sh {} {} ?
for line in lines {{
  print $line
  while ! group_id.exists()? {{ time.sleep(1ms)? }}
  while ! descendant_ready.exists()? {{ time.sleep(1ms)? }}
  ready.write("observed")?
}}
"#,
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(group_id.to_str().unwrap()),
        xsh_string_literal(descendant_ready.to_str().unwrap()),
        xsh_string_literal(shell),
        xsh_string_literal(group_id.to_str().unwrap()),
        xsh_string_literal(descendant_ready.to_str().unwrap())
    );

    let script = write_temp_script("stream-signal-cleanup", &source);
    let mut child = ScriptChild(
        Command::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .arg(&script)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn stream cancellation script"),
    );
    let group_id_path = group_id;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut group = None;
    loop {
        if group.is_none()
            && let Ok(text) = std::fs::read_to_string(&group_id_path)
            && let Ok(group_id) = text.trim().parse::<libc::pid_t>()
        {
            if group_id <= 1 {
                unsafe {
                    libc::kill(child.child().id() as libc::pid_t, libc::SIGTERM);
                }
                let _ = wait_child_status(child.child(), Duration::from_secs(5));
                let _ = std::fs::remove_file(&script);
                panic!("invalid process group leader id {group_id}");
            }
            let actual_pgid = unsafe { libc::getpgid(group_id) };
            if actual_pgid != group_id {
                unsafe {
                    libc::kill(child.child().id() as libc::pid_t, libc::SIGTERM);
                }
                let _ = wait_child_status(child.child(), Duration::from_secs(5));
                let _ = std::fs::remove_file(&script);
                panic!("run.stream child process group {actual_pgid} does not match its leader {group_id}");
            }
            group = Some(ProcessGroupGuard(Some(actual_pgid)));
        }
        if ready.exists() {
            break;
        }
        if let Some(status) = child
            .child()
            .try_wait()
            .expect("poll stream cancellation script")
        {
            let mut stdout = String::new();
            let mut stderr = String::new();
            child
                .child()
                .stdout
                .take()
                .expect("stream script stdout")
                .read_to_string(&mut stdout)
                .expect("read stream script stdout");
            child
                .child()
                .stderr
                .take()
                .expect("stream script stderr")
                .read_to_string(&mut stderr)
                .expect("read stream script stderr");
            let _ = std::fs::remove_file(&script);
            panic!("stream cancellation script exited before readiness: {status}; stdout: {stdout}; stderr: {stderr}");
        }
        if Instant::now() >= deadline {
            unsafe {
                libc::kill(child.child().id() as libc::pid_t, libc::SIGTERM);
            }
            let _ = std::fs::remove_file(&script);
            let _ = wait_child_status(child.child(), Duration::from_secs(5));
            panic!("stream cancellation script did not reach readiness");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if group.is_none() {
        let text = std::fs::read_to_string(&group_id_path).expect("read process group marker");
        let group_id = text.trim().parse::<libc::pid_t>().expect("parse process group marker");
        let actual_pgid = unsafe { libc::getpgid(group_id) };
        if group_id <= 1 || actual_pgid != group_id {
            unsafe {
                libc::kill(child.child().id() as libc::pid_t, libc::SIGTERM);
            }
            let _ = wait_child_status(child.child(), Duration::from_secs(5));
            let _ = std::fs::remove_file(&script);
            panic!("run.stream child process group {actual_pgid} does not match its leader {group_id}");
        }
        group = Some(ProcessGroupGuard(Some(actual_pgid)));
    }
    let mut group = group.expect("ready process group guard");
    assert!(descendant_ready.exists(), "descendant did not reach readiness");
    let signal_result = unsafe { libc::kill(child.child().id() as libc::pid_t, libc::SIGTERM) };
    assert_eq!(signal_result, 0, "send SIGTERM to stream cancellation script");
    let status = wait_child_status(child.child(), Duration::from_secs(5));
    assert!(
        wait_for_process_group_exit(
            group.0.expect("owned process group id"),
            Duration::from_secs(3)
        ),
        "owned process group was not reaped"
    );
    group.0 = None;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    child
        .child()
        .stdout
        .take()
        .expect("stream script stdout")
        .read_to_end(&mut stdout)
        .expect("read stream script stdout");
    child
        .child()
        .stderr
        .take()
        .expect("stream script stderr")
        .read_to_end(&mut stderr)
        .expect("read stream script stderr");
    let _ = std::fs::remove_file(&script);
    let output = std::process::Output {
        status,
        stdout,
        stderr,
    };

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stdout, b"partial\n");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("canceled"), "{stderr}");
    assert!(stderr.contains("cleanup error ["), "{stderr}");
    assert!(stderr.contains("secondary cleanup failure"), "{stderr}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn accepted_process_stream_signal_cancellation_reaps_between_pulls() {
    let root = temp_path("accept-stream-signal-owner");
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let leaked = root.join("leaked");
    let shell = "trap '' TERM; (sleep 2; printf leaked > \"$2\") & printf ready > \"$1\"; wait";
    let source = format!(
        r#"
let rows = run.stream --text --accept=[0,143] sh -c {} sh {} {} ?
while true {{ time.sleep(50ms)? }}
"#,
        xsh_string_literal(shell),
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(leaked.to_str().unwrap())
    );
    let output =
        run_cancelable_temp_script("accept-stream-signal", &source, [], &ready, libc::SIGTERM);
    assert_eq!(output.status.code(), Some(3));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("canceled"), "{stderr}");
    assert!(!stderr.contains("unexpected-exit"), "{stderr}");
    std::thread::sleep(Duration::from_millis(2300));
    assert!(!leaked.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_pipeline_job_stage(
    root: &Path,
    name: &str,
    ready: &Path,
    go: &Path,
    done: Option<&Path>,
) -> PathBuf {
    let done = done.map_or_else(String::new, |done| {
        format!(
            "Path({}).write(\"done\")?\n",
            xsh_string_literal(done.to_str().unwrap())
        )
    });
    let source = format!(
        "\
let ready = Path({})
ready.write(\"ready\")?
let go = Path({})
while !go.exists()? {{ time.sleep(5ms)? }}
{done}",
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(go.to_str().unwrap())
    );
    let path = root.join(name);
    std::fs::write(&path, source).expect("write pipeline job stage script");
    path
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn pipeline_job_invocation(script: &Path) -> ProcessInvocation {
    ProcessInvocation {
        target: cargo_env!("CARGO_BIN_EXE_xsh").as_bytes().to_vec(),
        argv0: cargo_env!("CARGO_BIN_EXE_xsh").as_bytes().to_vec(),
        argv: vec![script.as_os_str().as_bytes().to_vec()],
        cwd: PathBuf::from("/"),
        env: BTreeMap::new(),
        env_overlay: BTreeMap::new(),
        redirections: Vec::new(),
        timeout: None,
        cpu_max: None,
        child_umask: None,
        address_space: None,
        cgroup: None,
        credentials: None,
        accepted_exit_codes: None,
        namespaces: None,
        confinement: None,
        rooted_executable: None,
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_pipeline_job_ready(paths: &[PathBuf]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    for path in paths {
        while !path.exists() {
            assert!(
                Instant::now() < deadline,
                "pipeline job stage did not become ready: {}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn wait_for_exit_without_reaping(pid: libc::pid_t) {
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let status = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &mut info,
            libc::WEXITED | libc::WNOWAIT,
        )
    };
    assert_eq!(status, 0, "wait for stage {pid} to exit: {}", std::io::Error::last_os_error());
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn assert_pipeline_job_stages_exited(outcomes: &[ChildWaitOutcome]) {
    for outcome in outcomes {
        let ChildWaitOutcome::Exited(status) = outcome else {
            panic!("expected exited pipeline job stage, got {outcome:?}");
        };
        assert!(status.success, "pipeline job stage failed: {status:?}");
        assert_eq!(status.kind, ProcessStatusKind::Exit);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn assert_pipeline_job_reaped(
    pgid: libc::pid_t,
    pids: &[u32],
    outcomes: &[ChildWaitOutcome],
) {
    assert_eq!(outcomes.len(), pids.len());
    for pid in pids {
        let mut status = 0;
        let waited = unsafe { libc::waitpid(*pid as libc::pid_t, &mut status, libc::WNOHANG) };
        assert_eq!(waited, -1, "stage {pid} was not reaped");
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD),
            "stage {pid} is not an exited child"
        );
    }
    assert_eq!(
        unsafe { libc::kill(-pgid, 0) },
        -1,
        "job group {pgid} still exists"
    );
    assert_eq!(
        std::io::Error::last_os_error().raw_os_error(),
        Some(libc::ESRCH),
        "job group {pgid} is not empty"
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_stops_and_resumes_two_stages() {
    let root = temp_path("pipeline-job-two");
    std::fs::create_dir_all(&root).unwrap();
    let go = root.join("go");
    let scripts: Vec<_> = (0..2)
        .map(|index| {
            write_pipeline_job_stage(
                &root,
                &format!("stage-{index}.xsh"),
                &root.join(format!("ready-{index}")),
                &go,
                None,
            )
        })
        .collect();
    let invocations: Vec<_> = scripts
        .iter()
        .map(|script| pipeline_job_invocation(script))
        .collect();
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn two-stage job");
    let pids = job.pids();
    let pgid = job.process_group().id();
    assert_eq!(pids.len(), 2);
    for pid in &pids {
        assert_eq!(
            unsafe { libc::getpgid(*pid as libc::pid_t) },
            pgid,
            "stage {pid} is not in the job process group"
        );
    }
    wait_for_pipeline_job_ready(&[root.join("ready-0"), root.join("ready-1")]);
    assert_eq!(
        unsafe { libc::kill(-pgid, libc::SIGTSTP) },
        0,
        "stop the job process group: {}",
        std::io::Error::last_os_error()
    );
    let stopped = job.wait().expect("wait for the stopped two-stage job");
    assert_eq!(stopped.len(), 2);
    for outcome in &stopped {
        assert!(
            matches!(
                outcome,
                ChildWaitOutcome::Stopped { signal }
                    if *signal == libc::SIGTSTP || *signal == libc::SIGSTOP
            ),
            "expected a stopped stage, got {outcome:?}"
        );
    }
    std::fs::write(&go, b"").expect("release the stopped stages");
    job.resume();
    let completed = job.wait().expect("wait for the resumed two-stage job");
    assert_eq!(completed.len(), 2);
    assert_pipeline_job_stages_exited(&completed);
    assert_pipeline_job_reaped(pgid, &pids, &completed);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_stops_and_resumes_three_stages() {
    let root = temp_path("pipeline-job-three");
    std::fs::create_dir_all(&root).unwrap();
    let go = root.join("go");
    let scripts: Vec<_> = (0..3)
        .map(|index| {
            write_pipeline_job_stage(
                &root,
                &format!("stage-{index}.xsh"),
                &root.join(format!("ready-{index}")),
                &go,
                None,
            )
        })
        .collect();
    let invocations: Vec<_> = scripts
        .iter()
        .map(|script| pipeline_job_invocation(script))
        .collect();
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn three-stage job");
    let pids = job.pids();
    let pgid = job.process_group().id();
    assert_eq!(pids.len(), 3);
    wait_for_pipeline_job_ready(&[
        root.join("ready-0"),
        root.join("ready-1"),
        root.join("ready-2"),
    ]);
    assert_eq!(
        unsafe { libc::kill(-pgid, libc::SIGTSTP) },
        0,
        "stop the job process group: {}",
        std::io::Error::last_os_error()
    );
    let stopped = job.wait().expect("wait for the stopped three-stage job");
    assert_eq!(stopped.len(), 3);
    for outcome in &stopped {
        assert!(
            matches!(
                outcome,
                ChildWaitOutcome::Stopped { signal }
                    if *signal == libc::SIGTSTP || *signal == libc::SIGSTOP
            ),
            "expected a stopped stage, got {outcome:?}"
        );
    }
    std::fs::write(&go, b"").expect("release the stopped stages");
    job.resume();
    let completed = job.wait().expect("wait for the resumed three-stage job");
    assert_eq!(completed.len(), 3);
    assert_pipeline_job_stages_exited(&completed);
    assert_pipeline_job_reaped(pgid, &pids, &completed);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_reports_exit_while_another_stage_stays_stopped() {
    let root = temp_path("pipeline-job-mixed");
    std::fs::create_dir_all(&root).unwrap();
    let go = root.join("go");
    let go_fast = root.join("go-fast");
    let done_fast = root.join("done-fast");
    let fast = write_pipeline_job_stage(
        &root,
        "fast.xsh",
        &root.join("ready-fast"),
        &go_fast,
        Some(&done_fast),
    );
    let waiting =
        write_pipeline_job_stage(&root, "waiting.xsh", &root.join("ready-waiting"), &go, None);
    let invocations = vec![
        pipeline_job_invocation(&fast),
        pipeline_job_invocation(&waiting),
    ];
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn mixed job");
    let pids = job.pids();
    let pgid = job.process_group().id();
    wait_for_pipeline_job_ready(&[root.join("ready-fast"), root.join("ready-waiting")]);
    assert_eq!(
        unsafe { libc::kill(-pgid, libc::SIGTSTP) },
        0,
        "stop the job process group: {}",
        std::io::Error::last_os_error()
    );
    let stopped = job.wait().expect("wait for the stopped mixed job");
    assert_eq!(stopped.len(), 2);
    for outcome in &stopped {
        assert!(
            matches!(
                outcome,
                ChildWaitOutcome::Stopped { signal }
                    if *signal == libc::SIGTSTP || *signal == libc::SIGSTOP
            ),
            "expected a stopped stage, got {outcome:?}"
        );
    }
    std::fs::write(&go_fast, b"").expect("release the first stage");
    assert_eq!(
        unsafe { libc::kill(pids[0] as libc::pid_t, libc::SIGCONT) },
        0,
        "continue only the first stage: {}",
        std::io::Error::last_os_error()
    );
    wait_for_pipeline_job_ready(&[done_fast]);
    wait_for_exit_without_reaping(pids[0] as libc::pid_t);
    let mixed = job.wait().expect("wait for the mixed job");
    assert_eq!(mixed.len(), 2);
    assert!(
        matches!(&mixed[0], ChildWaitOutcome::Exited(status) if status.success),
        "first stage should have exited while the second stayed stopped: {mixed:?}"
    );
    assert!(
        matches!(&mixed[1], ChildWaitOutcome::Stopped { .. }),
        "second stage should have stayed stopped: {mixed:?}"
    );
    std::fs::write(&go, b"").expect("release the waiting stage");
    job.resume();
    let completed = job.wait().expect("wait for the completed mixed job");
    assert_eq!(completed.len(), 2);
    assert_pipeline_job_stages_exited(&completed);
    assert_pipeline_job_reaped(pgid, &pids, &completed);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_killed_while_stopped_reports_signaled_and_reaps() {
    let root = temp_path("pipeline-job-killed");
    std::fs::create_dir_all(&root).unwrap();
    let go = root.join("go");
    let scripts: Vec<_> = (0..2)
        .map(|index| {
            write_pipeline_job_stage(
                &root,
                &format!("stage-{index}.xsh"),
                &root.join(format!("ready-{index}")),
                &go,
                None,
            )
        })
        .collect();
    let invocations: Vec<_> = scripts
        .iter()
        .map(|script| pipeline_job_invocation(script))
        .collect();
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn job to kill");
    let pids = job.pids();
    let pgid = job.process_group().id();
    wait_for_pipeline_job_ready(&[root.join("ready-0"), root.join("ready-1")]);
    assert_eq!(
        unsafe { libc::kill(-pgid, libc::SIGTSTP) },
        0,
        "stop the job process group: {}",
        std::io::Error::last_os_error()
    );
    let stopped = job.wait().expect("wait for the stopped job");
    assert_eq!(stopped.len(), 2);
    for outcome in &stopped {
        assert!(
            matches!(
                outcome,
                ChildWaitOutcome::Stopped { signal }
                    if *signal == libc::SIGTSTP || *signal == libc::SIGSTOP
            ),
            "expected a stopped stage, got {outcome:?}"
        );
    }
    job.kill();
    let killed = job.wait().expect("reap the killed job");
    assert_eq!(killed.len(), 2);
    for outcome in &killed {
        let ChildWaitOutcome::Signaled(status) = outcome else {
            panic!("expected a signaled stage, got {outcome:?}");
        };
        assert_eq!(status.kind, ProcessStatusKind::Signal);
        assert_eq!(status.code, Some(libc::SIGKILL));
        assert!(!status.success);
    }
    assert_pipeline_job_reaped(pgid, &pids, &killed);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_stop_of_one_stage_stops_its_running_peer() {
    let root = temp_path("pipeline-job-self-stop");
    std::fs::create_dir_all(&root).unwrap();
    let go_self = root.join("go-self");
    let go_peer = root.join("go-peer");
    let stopping =
        write_pipeline_job_self_stop_stage(&root, "stopping.xsh", &root.join("ready-0"), &go_self);
    let running =
        write_pipeline_job_stage(&root, "running.xsh", &root.join("ready-1"), &go_peer, None);
    let invocations = vec![
        pipeline_job_invocation(&stopping),
        pipeline_job_invocation(&running),
    ];
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn self-stopping job");
    let pids = job.pids();
    let pgid = job.process_group().id();
    wait_for_pipeline_job_ready(&[root.join("ready-0"), root.join("ready-1")]);
    std::fs::write(&go_self, b"").expect("release the self-stopping stage");
    let stopped = job.wait().expect("wait for the first observed stop");
    assert_eq!(stopped.len(), 2);
    assert!(
        matches!(&stopped[0], ChildWaitOutcome::Stopped { signal } if *signal == libc::SIGSTOP),
        "the stage that stopped itself is reported stopped: {stopped:?}"
    );
    assert!(
        matches!(&stopped[1], ChildWaitOutcome::Stopped { signal } if *signal == libc::SIGSTOP),
        "the job's group stop reached the running peer: {stopped:?}"
    );
    std::fs::write(&go_peer, b"").expect("release the peer");
    job.resume();
    let completed = job.wait().expect("wait for the resumed job");
    assert_eq!(completed.len(), 2);
    assert_pipeline_job_stages_exited(&completed);
    assert_pipeline_job_reaped(pgid, &pids, &completed);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_status_tolerates_an_upstream_sigpipe() {
    // The reader's own output goes to a file: inherited standard output
    // belongs to the test harness.
    let output = temp_path("pipeline-job-sigpipe-out");
    let mut reader = pipeline_job_simple_invocation(b"/usr/bin/head", &[b"-1"]);
    reader.redirections.push(ProcessRedirection::File {
        stream: RedirectionStream::Stdout,
        mode: FileRedirectionMode::Write,
        path: output.clone(),
    });
    let invocations = vec![pipeline_job_simple_invocation(b"/usr/bin/yes", &[]), reader];
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn sigpipe job");
    let pids = job.pids();
    let pgid = job.process_group().id();
    let outcomes = job.wait().expect("wait for the sigpipe job");
    assert_eq!(outcomes.len(), 2);
    assert!(
        matches!(&outcomes[0], ChildWaitOutcome::Signaled(status) if status.code == Some(libc::SIGPIPE)),
        "the writer was killed by SIGPIPE: {outcomes:?}"
    );
    assert!(
        matches!(&outcomes[1], ChildWaitOutcome::Exited(status) if status.success),
        "the reader exited successfully: {outcomes:?}"
    );
    let status = job.status();
    assert!(status.success, "an upstream SIGPIPE is tolerated: {status:?}");
    assert!(
        status.segments.iter().all(|segment| segment.success),
        "every segment is accepted: {status:?}"
    );
    assert_pipeline_job_reaped(pgid, &pids, &outcomes);
    assert_eq!(std::fs::read(&output).expect("read the reader's output"), b"y\n");
    let _ = std::fs::remove_file(output);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_keeps_its_stages_after_a_later_stage_cannot_start() {
    let root = temp_path("pipeline-job-refused-stage");
    std::fs::create_dir_all(&root).unwrap();
    let done = root.join("done");
    let waiting = write_pipeline_job_stage(
        &root,
        "waiting.xsh",
        &root.join("ready"),
        &root.join("go"),
        Some(&done),
    );
    let mut refused = pipeline_job_invocation(&waiting);
    refused.target = b"xsh-missing-pipeline-stage".to_vec();
    let invocations = vec![pipeline_job_invocation(&waiting), refused];
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn refused-stage job");
    let pids = job.pids();
    assert_eq!(pids.len(), 1, "only the stage that started has a pid");
    let pgid = job.process_group().id();
    wait_for_pipeline_job_ready(&[root.join("ready")]);
    std::fs::write(root.join("go"), b"").expect("release the started stage");
    let outcomes = job.wait().expect("wait for the refused-stage job");
    assert_eq!(outcomes.len(), 2);
    assert!(
        matches!(&outcomes[0], ChildWaitOutcome::Exited(status) if status.success),
        "the started stage ran to completion: {outcomes:?}"
    );
    assert!(
        matches!(&outcomes[1], ChildWaitOutcome::Exited(status) if !status.success),
        "the refused stage never runs: {outcomes:?}"
    );
    let status = job.status();
    let refused_segment = status
        .segments
        .iter()
        .find(|segment| segment.kind == ProcessSegmentStatusKind::Exec)
        .expect("the refused stage is in the status");
    assert_eq!(refused_segment.target, b"xsh-missing-pipeline-stage");
    assert!(
        !status.success,
        "a refused stage is a failed segment: {status:?}"
    );
    assert_eq!(
        job.refusals()
            .map(|segment| segment.target.as_slice())
            .collect::<Vec<_>>(),
        vec![b"xsh-missing-pipeline-stage".as_slice()]
    );
    assert!(
        std::fs::read(&done).is_ok(),
        "the started stage ran to completion"
    );
    assert_pipeline_job_reaped(pgid, &pids, &outcomes[..pids.len()]);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn pipeline_job_simple_invocation(target: &[u8], argv: &[&[u8]]) -> ProcessInvocation {
    ProcessInvocation {
        target: target.to_vec(),
        argv0: target.to_vec(),
        argv: argv.iter().map(|arg| arg.to_vec()).collect(),
        cwd: PathBuf::from("/"),
        env: BTreeMap::new(),
        env_overlay: BTreeMap::new(),
        redirections: Vec::new(),
        timeout: None,
        cpu_max: None,
        child_umask: None,
        address_space: None,
        cgroup: None,
        credentials: None,
        accepted_exit_codes: None,
        namespaces: None,
        confinement: None,
        rooted_executable: None,
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipeline_job_dropped_while_stopped_reaps_every_stage() {
    let root = temp_path("pipeline-job-forced-exit");
    std::fs::create_dir_all(&root).unwrap();
    let go = root.join("go");
    let scripts: Vec<_> = (0..2)
        .map(|index| {
            write_pipeline_job_stage(
                &root,
                &format!("stage-{index}.xsh"),
                &root.join(format!("ready-{index}")),
                &go,
                None,
            )
        })
        .collect();
    let invocations: Vec<_> = scripts
        .iter()
        .map(|script| pipeline_job_invocation(script))
        .collect();
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn job to terminate");
    let pids = job.pids();
    let group = job.process_group();
    wait_for_pipeline_job_ready(&[root.join("ready-0"), root.join("ready-1")]);
    job.signal(libc::SIGTSTP);
    let stopped = job.wait().expect("wait for the stopped job");
    assert_eq!(stopped.len(), 2);
    for outcome in &stopped {
        assert!(
            matches!(outcome, ChildWaitOutcome::Stopped { .. }),
            "expected a stopped stage, got {outcome:?}"
        );
    }
    group.signal(libc::SIGTERM);
    group.signal(libc::SIGCONT);
    drop(job);
    assert_pipeline_job_reaped(group.id(), &pids, &stopped);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(target_os = "linux")]
#[test]
fn pipeline_job_stop_reaches_a_peer_stage_descendant() {
    let root = temp_path("pipeline-job-group-stop");
    std::fs::create_dir_all(&root).unwrap();
    let ready = root.join("ready");
    let go = root.join("go");
    let descendant = root.join("descendant");
    let stopping = write_pipeline_job_self_stop_stage(&root, "stopping.xsh", &ready, &go);
    let peer = pipeline_job_simple_invocation(
        b"/bin/sh",
        &[
            b"-c",
            b"/bin/sleep 30 & echo $! > \"$1.tmp\"; /bin/mv \"$1.tmp\" \"$1\"; wait",
            b"sh",
            descendant.as_os_str().as_bytes(),
        ],
    );
    let invocations = vec![pipeline_job_invocation(&stopping), peer];
    let mut job = ProcessGroup::spawn_pipeline_job(&invocations).expect("spawn group-stop job");
    wait_for_pipeline_job_ready(&[ready, descendant.clone()]);
    let descendant: u32 = std::fs::read_to_string(&descendant)
        .expect("read the descendant pid")
        .trim()
        .parse()
        .expect("descendant pid");
    std::fs::write(&go, b"").expect("release the self-stopping stage");
    let stopped = job.wait().expect("wait for the group stop");
    assert!(
        stopped
            .iter()
            .all(|outcome| matches!(outcome, ChildWaitOutcome::Stopped { .. })),
        "every stage stopped: {stopped:?}"
    );
    let state = || {
        let stat = std::fs::read_to_string(format!("/proc/{descendant}/stat"))
            .expect("read the descendant's state");
        let after_name = &stat[stat.rfind(')').expect("stat names the command") + 1..];
        after_name.split_whitespace().next().map(str::to_owned)
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while state().as_deref() != Some("T") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        state().as_deref(),
        Some("T"),
        "the job's group stop reached the peer's own child {descendant}"
    );
    drop(job);
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn write_pipeline_job_self_stop_stage(
    root: &Path,
    name: &str,
    ready: &Path,
    go: &Path,
) -> PathBuf {
    let source = format!(
        "\
let ready = Path({})
ready.write(\"ready\")?
let go = Path({})
while !go.exists()? {{ time.sleep(5ms)? }}
process.kill(process.current_pid()?, \"STOP\")?
",
        xsh_string_literal(ready.to_str().unwrap()),
        xsh_string_literal(go.to_str().unwrap())
    );
    let path = root.join(name);
    std::fs::write(&path, source).expect("write self-stopping stage script");
    path
}
