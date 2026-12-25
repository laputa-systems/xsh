//! Native child process for tests that observe the operating-system boundary.
//!
//! Each mode is something a test needs from a real process and cannot get from
//! a standard tool on both Linux and macOS: the exact bytes of its argument
//! vector, its session, the descriptors it inherited, or scripted signal and
//! process-group behavior. The Linux keepers hold what only a live process can:
//! file locks, traced processes, IPC objects and blocked semaphore operations.
//! `xsh-test-helper MODE ARGS...` selects the mode.

#![allow(clippy::single_call_fn)]

mod fifo;
#[cfg(target_os = "linux")]
mod ipc;
#[cfg(target_os = "linux")]
mod keeper;
#[cfg(target_os = "linux")]
mod locks;
#[cfg(target_os = "linux")]
mod owner_exit;
#[cfg(target_os = "linux")]
mod semaphores;
mod show_fds;
#[cfg(target_os = "linux")]
mod sysv;
#[cfg(target_os = "linux")]
mod unprivileged;

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static TRAPPED: AtomicBool = AtomicBool::new(false);

/// How long a mode waits for the signal its test sends. A killed test run
/// sends none, and a helper that waited forever would outlive it.
const SIGNAL_WAIT: Duration = Duration::from_secs(120);
/// Replaces `SIGNAL_WAIT`, in milliseconds.
const SIGNAL_WAIT_VARIABLE: &str = "XSH_TEST_HELPER_SIGNAL_WAIT_MS";

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next().and_then(|arg| arg.into_string().ok()) else {
        fatal("mode is required");
    };

    let result = match mode.as_str() {
        "completion-output" => completion_output(args),
        "fifo-write-acked" => fifo::write_acked_chunks(args),
        "delayed-marker" => delayed_marker(args),
        "fork-new-session-leak" => fork_new_session_leak(args),
        "group-leak" => group_leak(args),
        #[cfg(target_os = "linux")]
        "ipc-keeper" => ipc::keeper(args),
        #[cfg(target_os = "linux")]
        "lock-keeper" => locks::keeper(args),
        #[cfg(target_os = "linux")]
        "lock-keeper-nondumpable" => locks::nondumpable_keeper(args),
        #[cfg(target_os = "linux")]
        "owner-exit-observer" => owner_exit::observe(args),
        "foreground-ready" => foreground_ready(args),
        "ready-sleep" => ready_sleep(args),
        "self-signal" => self_signal(args),
        #[cfg(target_os = "linux")]
        "semaphore-keeper" => semaphores::keeper(),
        #[cfg(target_os = "linux")]
        "semaphore-probe" => semaphores::probe(args),
        #[cfg(target_os = "linux")]
        "semaphore-waiter" => semaphores::waiter(args),
        "session" => session(args),
        "show-argv" => show_argv(args),
        "show-fds" => {
            show_fds::print_inherited();
            Ok(())
        }
        "signal-parent-after" => signal_parent_after(args, false),
        "signal-parent-sequence" => signal_parent_sequence(args),
        "signal-parent-then-sleep" => signal_parent_after(args, true),
        "trap-and-wait" => trap_and_wait(args),
        #[cfg(target_os = "linux")]
        "unprivileged-ipc-keeper" => unprivileged::keeper(),
        _ => Err(format!("unknown mode `{mode}`")),
    };

    if let Err(message) = result {
        fatal(&message);
    }
}

fn completion_output(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    use std::io::Write;
    let code = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or("exit code is required")?
        .parse::<i32>()
        .map_err(|error| error.to_string())?;
    let count = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or("byte count is required")?
        .parse::<usize>()
        .map_err(|error| error.to_string())?;
    let buffer = [b'x'; 8192];
    let mut stdout = std::io::stdout().lock();
    let mut remaining = count;
    while remaining > 0 {
        let count = remaining.min(buffer.len());
        stdout
            .write_all(&buffer[..count])
            .map_err(|error| error.to_string())?;
        remaining -= count;
    }
    stdout.flush().map_err(|error| error.to_string())?;
    std::process::exit(code);
}

fn delayed_marker(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let marker = required_path(&mut args, "marker")?;
    let delay = required_duration_ms(&mut args, "delay_ms")?;
    std::thread::sleep(delay);
    write_file(&marker, b"ready")
}

fn fork_new_session_leak(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let ready = required_path(&mut args, "ready")?;
    let leak = required_path(&mut args, "leak")?;
    let child = unsafe { libc::fork() };
    if child < 0 {
        return Err(format!("fork failed: {}", io::Error::last_os_error()));
    }
    if child == 0 {
        if unsafe { libc::setsid() } < 0 {
            fatal(&format!("setsid failed: {}", io::Error::last_os_error()));
        }
        let pid = unsafe { libc::getpid() };
        write_file(&ready, format!("{pid}\n").as_bytes()).unwrap_or_else(|error| fatal(&error));
        std::thread::sleep(Duration::from_millis(700));
        write_file(&leak, b"leaked").unwrap_or_else(|error| fatal(&error));
        fatal(&wait_for_signal().unwrap_or_else(|error| error));
    }

    ignore_signal(libc::SIGTERM)?;
    ignore_signal(libc::SIGINT)?;
    Err(wait_for_signal()?)
}

fn group_leak(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let ready = required_path(&mut args, "ready")?;
    let leak = required_path(&mut args, "leak")?;
    let child = unsafe { libc::fork() };
    if child < 0 {
        return Err(format!("fork failed: {}", io::Error::last_os_error()));
    }
    if child == 0 {
        ignore_signal(libc::SIGTERM).unwrap_or_else(|error| fatal(&error));
        ignore_signal(libc::SIGINT).unwrap_or_else(|error| fatal(&error));
        std::thread::sleep(Duration::from_secs(2));
        write_file(&leak, b"leaked").unwrap_or_else(|error| fatal(&error));
        std::process::exit(0);
    }

    write_file(&ready, b"ready")?;
    ignore_signal(libc::SIGTERM)?;
    ignore_signal(libc::SIGINT)?;
    Err(wait_for_signal()?)
}

fn ready_sleep(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let marker = required_path(&mut args, "marker")?;
    write_file(&marker, b"ready")?;
    Err(wait_for_signal()?)
}

fn signal_wait() -> Result<Duration, String> {
    match std::env::var(SIGNAL_WAIT_VARIABLE) {
        Ok(value) => value
            .parse()
            .map(Duration::from_millis)
            .map_err(|error| format!("invalid {SIGNAL_WAIT_VARIABLE}: {error}")),
        Err(_) => Ok(SIGNAL_WAIT),
    }
}

/// Waits for a signal to end this process and returns the failure to report
/// when none did.
fn wait_for_signal() -> Result<String, String> {
    std::thread::sleep(signal_wait()?);
    Ok("no signal ended the helper".to_owned())
}

fn foreground_ready(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let ready = required_path(&mut args, "ready")?;
    let pid = unsafe { libc::getpid() };
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    // A started child is not a foreground job until the runner gives it
    // the terminal. Wait for the kernel's acknowledgment before reporting.
    while unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) } != pid {
        if std::time::Instant::now() >= deadline {
            return Err("the child did not become the foreground job".to_owned());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    write_file(ready, pid.to_string().as_bytes())?;
    std::thread::sleep(Duration::from_secs(30));
    Err("foreground job did not receive an interrupt".to_owned())
}

/// Reports the process and session IDs as `PID SID`, to the file named by the
/// first argument or to stdout.
fn session(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let pid = unsafe { libc::getpid() };
    let sid = unsafe { libc::getsid(0) };
    let report = format!("{pid} {sid}\n");
    match args.next() {
        Some(path) => std::fs::write(path, report).map_err(|error| error.to_string()),
        None => {
            print!("{report}");
            Ok(())
        }
    }
}

/// Prints each argument as lowercase hex on its own line, so a test can
/// compare bytes that are not valid UTF-8 and tell an empty argument from none.
fn show_argv(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for arg in args {
        let mut line = String::with_capacity(arg.len() * 2);
        for byte in arg.as_bytes() {
            line.push(DIGITS[(byte >> 4) as usize] as char);
            line.push(DIGITS[(byte & 0x0f) as usize] as char);
        }
        println!("{line}");
    }
    Ok(())
}

fn self_signal(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let signal = required_signal(&mut args)?;
    let marker = required_path(&mut args, "marker")?;
    write_file(&marker, b"ready")?;
    let rc = unsafe { libc::kill(libc::getpid(), signal) };
    if rc != 0 {
        return Err(format!("kill self failed: {}", io::Error::last_os_error()));
    }
    std::thread::sleep(Duration::from_millis(100));
    Ok(())
}

fn signal_parent_sequence(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let first_signal = required_signal(&mut args)?;
    let first_delay = required_duration_ms(&mut args, "first_delay_ms")?;
    let second_signal = required_signal(&mut args)?;
    let second_delay = required_duration_ms(&mut args, "second_delay_ms")?;
    std::thread::sleep(first_delay);
    kill_parent(first_signal)?;
    std::thread::sleep(second_delay);
    kill_parent(second_signal)?;
    Ok(())
}

fn signal_parent_after(
    mut args: impl Iterator<Item = OsString>,
    sleep_after: bool,
) -> Result<(), String> {
    let signal = required_signal(&mut args)?;
    let delay = required_duration_ms(&mut args, "delay_ms")?;
    std::thread::sleep(delay);
    kill_parent(signal)?;
    if sleep_after {
        std::thread::sleep(Duration::from_secs(2));
    }
    Ok(())
}

fn kill_parent(signal: i32) -> Result<(), String> {
    let rc = unsafe { libc::kill(libc::getppid(), signal) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "kill parent failed: {}",
            io::Error::last_os_error()
        ))
    }
}

fn trap_and_wait(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let ready = required_path(&mut args, "ready")?;
    let caught = required_path(&mut args, "caught")?;
    let signal = required_signal(&mut args)?;
    install_trap(signal)?;
    let deadline = std::time::Instant::now() + signal_wait()?;
    write_file(&ready, b"ready")?;
    loop {
        if TRAPPED.load(Ordering::SeqCst) {
            write_file(&caught, b"caught")?;
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err("the trapped signal did not arrive".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn required_path(
    args: &mut impl Iterator<Item = OsString>,
    name: &str,
) -> Result<OsString, String> {
    args.next().ok_or_else(|| format!("{name} is required"))
}

fn required_signal(args: &mut impl Iterator<Item = OsString>) -> Result<i32, String> {
    let signal = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or_else(|| "signal is required".to_string())?;
    signal_number(&signal).ok_or_else(|| format!("unsupported signal `{signal}`"))
}

fn required_duration_ms(
    args: &mut impl Iterator<Item = OsString>,
    name: &str,
) -> Result<Duration, String> {
    let value = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .ok_or_else(|| format!("{name} is required"))?;
    let millis = value
        .parse::<u64>()
        .map_err(|error| format!("invalid {name}: {error}"))?;
    Ok(Duration::from_millis(millis))
}

fn signal_number(signal: &str) -> Option<i32> {
    match signal.trim_prefix("SIG") {
        "HUP" => Some(libc::SIGHUP),
        "INT" => Some(libc::SIGINT),
        "QUIT" => Some(libc::SIGQUIT),
        "TERM" => Some(libc::SIGTERM),
        "USR1" => Some(libc::SIGUSR1),
        "USR2" => Some(libc::SIGUSR2),
        "ALRM" => Some(libc::SIGALRM),
        _ => None,
    }
}

/// Tests poll these marker files with `exists()` and then read them, so a
/// marker must appear with its full contents: write a sibling and rename it.
fn write_file(path: impl AsRef<Path>, bytes: &[u8]) -> Result<(), String> {
    let path = path.as_ref();
    let mut staging = path.as_os_str().to_owned();
    staging.push(".partial");
    std::fs::write(&staging, bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&staging, path).map_err(|error| error.to_string())
}

fn install_trap(signal: i32) -> Result<(), String> {
    unsafe extern "C" fn trap(_: i32) {
        TRAPPED.store(true, Ordering::SeqCst);
    }

    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = trap as *const () as usize;
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
    }
    let rc = unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("sigaction failed: {}", io::Error::last_os_error()))
    }
}

fn ignore_signal(signal: i32) -> Result<(), String> {
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = libc::SIG_IGN;
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
    }
    let rc = unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "sigaction ignore failed: {}",
            io::Error::last_os_error()
        ))
    }
}

fn fatal(message: &str) -> ! {
    eprintln!("xsh-test-helper: {message}");
    std::process::exit(2);
}
