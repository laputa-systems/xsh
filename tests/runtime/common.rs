#![allow(clippy::single_call_fn)]

pub(crate) use std::collections::BTreeMap;
pub(crate) use std::io::{BufRead, BufReader, Read, Write};
use std::io::Seek;
pub(crate) use std::os::unix::ffi::{OsStrExt, OsStringExt};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::process::{Child, Command, Stdio};
pub(crate) use std::sync::OnceLock;
pub(crate) use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
pub(crate) use std::time::{Duration, Instant};

struct WorkspaceBinaries {
    xshi: String,
    xsht: String,
}

static WORKSPACE_BINARIES: OnceLock<WorkspaceBinaries> = OnceLock::new();

pub(crate) fn workspace_binary(name: &str) -> &'static str {
    let binaries = WORKSPACE_BINARIES.get_or_init(resolve_workspace_binaries);
    match name {
        "xshi" => binaries.xshi.as_str(),
        "xsht" => binaries.xsht.as_str(),
        _ => panic!("unsupported workspace binary '{name}'"),
    }
}

fn resolve_workspace_binaries() -> WorkspaceBinaries {
    let (target_dir, profile_dir) = build_locations();
    let prebuild_command = workspace_product_prebuild_command(&target_dir, &profile_dir);
    let binary = |name: &str| {
        let path = profile_dir.join(name);
        assert!(
            path.is_file(),
            "workspace binary is missing: {}; prebuild process-test products with `{prebuild_command}`",
            path.display(),
        );
        path.to_str()
            .expect("workspace binary path is UTF-8")
            .to_owned()
    };
    WorkspaceBinaries {
        xshi: binary("xshi"),
        xsht: binary("xsht"),
    }
}

fn build_locations() -> (PathBuf, PathBuf) {
    let manifest = Path::new(cargo_env!("CARGO_MANIFEST_DIR"));
    let target_dir = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            if dir.is_absolute() {
                dir
            } else {
                manifest.join(dir)
            }
        }
        None => manifest.join("target"),
    };
    let profile_dir = Path::new(cargo_env!("CARGO_BIN_EXE_xsh"))
        .parent()
        .expect("profile directory above the xsh product binary")
        .to_path_buf();
    (target_dir, profile_dir)
}

fn explicit_target(target_dir: &Path, profile_dir: &Path) -> Option<String> {
    let relative = profile_dir.strip_prefix(target_dir).ok()?;
    let mut components = relative.components();
    let triple = components.next()?;
    components.next()?;
    Some(triple.as_os_str().to_string_lossy().into_owned())
}

fn workspace_product_prebuild_command(target_dir: &Path, profile_dir: &Path) -> String {
    let profile = profile_dir
        .file_name()
        .and_then(|name| name.to_str())
        .expect("Cargo profile directory is not a name");
    let target = explicit_target(target_dir, profile_dir)
        .map(|triple| format!(" --target {triple}"))
        .unwrap_or_default();
    format!(
        "cargo build --locked --profile {profile}{target} --bins -p xsh -p xsht -p xshi"
    )
}

pub(crate) type JsonValue = xsh::host::json::Value;

pub(crate) fn json_parse(text: &str) -> JsonValue {
    deser_json::from_str(text).expect("parse JSON")
}

pub(crate) fn json_field<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value.get(key).unwrap_or_else(|| panic!("missing JSON field {key}"))
}

pub(crate) fn json_array(value: &JsonValue) -> &[xsh::host::json::Value] {
    value.as_seq().expect("expected JSON array")
}

pub(crate) fn json_str(value: &JsonValue) -> &str {
    value.as_str().expect("expected JSON string")
}

pub(crate) fn json_u64(value: &JsonValue) -> u64 {
    value.as_u64().expect("expected JSON u64")
}

pub(crate) fn json_bool(value: &JsonValue) -> bool {
    value.as_bool().expect("expected JSON bool")
}

pub(crate) fn run_cancelable_temp_script<const N: usize>(
    name: &str,
    source: &str,
    leading_args: [&str; N],
    ready: &std::path::Path,
    signal: i32,
) -> std::process::Output {
    let path = write_temp_script(name, source);
    // The child must be able to write its final trace while the parent
    // still waits for cancellation. The trace can exceed a pipe buffer.
    let mut stdout_file = tempfile::tempfile().expect("create stdout capture");
    let mut stderr_file = tempfile::tempfile().expect("create stderr capture");
    let mut command = command_for_script_with_leading_args(&path, &leading_args);
    let mut child = command
        .stdout(Stdio::from(stdout_file.try_clone().expect("share stdout capture")))
        .stderr(Stdio::from(stderr_file.try_clone().expect("share stderr capture")))
        .spawn()
        .expect("spawn script");

    wait_for_path(ready, Duration::from_secs(3), &mut child);
    std::thread::sleep(Duration::from_millis(50));
    let result = unsafe { libc::kill(child.id() as libc::pid_t, signal) };
    assert_eq!(result, 0);
    let status = wait_child_status(&mut child, Duration::from_secs(5));

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    stdout_file.rewind().expect("rewind stdout capture");
    stderr_file.rewind().expect("rewind stderr capture");
    stdout_file.read_to_end(&mut stdout).expect("read child stdout");
    stderr_file.read_to_end(&mut stderr).expect("read child stderr");

    let _ = std::fs::remove_file(path);
    std::process::Output {
        status,
        stdout,
        stderr,
    }
}

pub(crate) fn wait_for_path(
    path: &std::path::Path,
    timeout: Duration,
    child: &mut std::process::Child,
) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return;
        }
        if let Some(status) = child.try_wait().expect("poll child") {
            panic!("xsh exited before cancellation marker was written: {status}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("timed out waiting for cancellation marker");
}

pub(crate) fn wait_child_status(
    child: &mut std::process::Child,
    timeout: Duration,
) -> std::process::ExitStatus {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("poll child") {
            return status;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let status = child.wait().expect("wait killed child");
    panic!("timed out waiting for canceled xsh process: {status}");
}

pub(crate) fn run_temp_script(name: &str, source: &str) -> std::process::Output {
    run_temp_script_with_args(name, source, [])
}

pub(crate) fn run_temp_script_with_args<const N: usize>(
    name: &str,
    source: &str,
    leading_args: [&str; N],
) -> std::process::Output {
    let path = write_temp_script(name, source);
    let mut command = command_for_script_with_leading_args(&path, &leading_args);
    let output = command.output().expect("run script");
    let _ = std::fs::remove_file(path);
    output
}

pub(crate) fn run_temp_script_with_env<const N: usize>(
    name: &str,
    source: &str,
    leading_args: [&str; N],
    env: &[(&str, &str)],
) -> std::process::Output {
    let path = write_temp_script(name, source);
    let mut command = command_for_script_with_leading_args(&path, &leading_args);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("run script");
    let _ = std::fs::remove_file(path);
    output
}

fn command_for_script_with_leading_args(path: &Path, leading_args: &[&str]) -> Command {
    let trace_args = translated_trace_args(leading_args);

    if let Some(args) = trace_args {
        let mut cmd = Command::new(workspace_binary("xsht"));
        cmd.arg("trace").args(args).arg(path);
        cmd
    } else {
        let mut cmd = Command::new(cargo_env!("CARGO_BIN_EXE_xsh"));
        cmd.args(leading_args).arg(path);
        cmd
    }
}

fn translated_trace_args(leading_args: &[&str]) -> Option<Vec<String>> {
    let has_trace_arg = leading_args.iter().any(|arg| {
        matches!(
            *arg,
            "--trace"
                | "--raw"
                | "--trace-format"
                | "--trace-file"
                | "--syscalls"
                | "--trace-top-syscalls"
        )
    });
    if !has_trace_arg {
        return None;
    }
    Some(
        leading_args
            .iter()
            .filter(|arg| **arg != "--trace")
            .map(|arg| (*arg).to_string())
            .collect(),
    )
}

pub(crate) fn write_temp_script(name: &str, source: &str) -> PathBuf {
    let path = temp_xsh_path(name);
    std::fs::write(&path, source).expect("write temp script");
    path
}

// Linux refuses to exec a file another process holds open for writing. A
// sibling test thread that forks while fs::copy has the copy open passes that
// descriptor to its child until the child's own exec, so exec of a freshly
// copied binary fails with ETXTBSY for that window.
pub(crate) fn run_copied_binary(command: &mut Command) -> std::process::Output {
    for _ in 0..50 {
        match command.output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result.expect("run copied binary"),
        }
    }
    command.output().expect("run copied binary")
}

pub(crate) fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xsh-{name}-{}", std::process::id()))
}

pub(crate) fn temp_xsh_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xsh-{name}-{}.xsh", std::process::id()))
}

pub(crate) fn xsh_string_literal(text: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\0' => quoted.push_str("\\0"),
            ch => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

pub(crate) fn xsh_bytes_literal(bytes: &[u8]) -> String {
    let mut quoted = String::from("b\"");
    for byte in bytes {
        match byte {
            b'\\' => quoted.push_str("\\\\"),
            b'"' => quoted.push_str("\\\""),
            b'\n' => quoted.push_str("\\n"),
            b'\r' => quoted.push_str("\\r"),
            b'\t' => quoted.push_str("\\t"),
            b'\0' => quoted.push_str("\\0"),
            byte if byte.is_ascii_graphic() || *byte == b' ' => quoted.push(*byte as char),
            byte => quoted.push_str(&format!("\\x{byte:02x}")),
        }
    }
    quoted.push('"');
    quoted
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(DIGITS[(byte >> 4) as usize] as char);
        output.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    output
}

/// Whether `pid` has entered a poll wait.
#[cfg(target_os = "linux")]
pub(crate) fn blocked_in_poll(pid: u32) -> bool {
    std::fs::read_dir(format!("/proc/{pid}/task")).ok().is_some_and(|tasks| {
        tasks.flatten().any(|task| {
            std::fs::read_to_string(task.path().join("syscall")).ok().is_some_and(|line| {
                line.split_whitespace().next().and_then(|number| number.parse::<libc::c_long>().ok())
                    == Some(libc::SYS_ppoll)
            })
        })
    })
}

// macOS exposes no per-thread syscall; a thread blocked in poll is in the
// waiting run state, and the script thread is the only one that runs.
#[cfg(target_os = "macos")]
pub(crate) fn blocked_in_poll(pid: u32) -> bool {
    // PROC_PIDLISTTHREADS from <sys/proc_info.h>; libc does not export it.
    const PROC_PIDLISTTHREADS: libc::c_int = 6;
    let mut threads = [0u64; 64];
    // SAFETY: the buffer is valid for its whole length, which is passed as its size.
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            PROC_PIDLISTTHREADS,
            0,
            threads.as_mut_ptr().cast(),
            std::mem::size_of_val(&threads) as libc::c_int,
        )
    };
    if bytes <= 0 {
        return false;
    }
    threads[..bytes as usize / std::mem::size_of::<u64>()].iter().all(|&thread| {
        // SAFETY: proc_threadinfo is plain old data, and proc_pidinfo writes at most its size.
        let mut info: libc::proc_threadinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_threadinfo>() as libc::c_int;
        // SAFETY: info is valid for `size` bytes.
        let written = unsafe {
            libc::proc_pidinfo(pid as libc::c_int, libc::PROC_PIDTHREADINFO, thread, (&raw mut info).cast(), size)
        };
        written == size && info.pth_run_state == libc::TH_STATE_WAITING
    })
}

/// Voluntary context switches of every thread of `pid`.
#[cfg(target_os = "linux")]
pub(crate) fn context_switches(pid: u32) -> u64 {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .expect("list threads")
        .map(|task| {
            let status = std::fs::read_to_string(task.expect("task").path().join("status")).unwrap_or_default();
            status
                .lines()
                .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(0)
        })
        .sum()
}

/// The directory listing the calling process's open descriptors, as an XSH path literal.
pub(crate) const FD_DIRECTORY: &str = if cfg!(target_os = "linux") { "p\"/proc/self/fd\"" } else { "p\"/dev/fd\"" };
