use crate::modules::process::{list_processes, signal_info};
use crate::runtime::cgroup::{CgroupError, CgroupScope};
use crate::runtime::process::{
    CancellationPolicy, ProcessInvocation, ProcessRedirection, ProcessSegmentStatus, ProcessSegmentStatusKind,
    ProcessStatus, RedirectionStream, apply_redirections, resolve_executable, validate_input_sources,
    retain_child_status, set_sigchld_action, wait_any_child_nohang,
};
use crate::runtime::spawn::{
    Child as SpawnChild, ChildStdio, Command as SpawnCommand, SignalReset,
};
use crate::runtime::value::{ErrorContext, LiveStream, RunError, RuntimeError, StreamValue, Value};
use crate::source::Span;
use rustix::fd::BorrowedFd;
use rustix::{fs as rfs, io as rio, pipe as rpipe, process as rprocess, stdio, termios};
use std::ffi::{CString, OsStr, OsString};
use std::fs::File;
use std::io::{self, Seek, Write};
use std::num::NonZeroI32;
use std::os::fd::{AsRawFd, IntoRawFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

pub(crate) mod daemon;
pub(crate) mod poll;
mod process;
mod sessions;
pub(crate) mod stream;
mod tty;

/// Whether `op` is a typed Unix primitive from the submodules.
pub(crate) fn is_prim(op: crate::modules::RuntimeOp) -> bool {
    tty::handles(op) || sessions::handles(op) || process::handles(op)
}

pub(crate) fn prim_call(
    op: crate::modules::RuntimeOp,
    args: &crate::modules::process::Args<'_>,
) -> Result<Value, RuntimeError> {
    if tty::handles(op) {
        tty::call(op, args)
    } else if sessions::handles(op) {
        sessions::call(op, args)
    } else {
        process::call(op, args)
    }
}

const LINUX_COMM_LIMIT: usize = 15;
const WAIT_POLL: Duration = Duration::from_millis(100);
static PENDING_SIGNAL: AtomicI32 = AtomicI32::new(0);

#[derive(Clone, Debug, Eq, PartialEq)]
struct ProcessTarget {
    pid: i64,
    command: String,
    argv0: String,
}

pub(crate) fn spawn_process_group(
    invocation: &ProcessInvocation,
    notify: bool,
    new_session: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    match spawn_process_group_native(invocation, notify, new_session, span) {
        Ok(child) => Ok(spawn_record_from_native(child)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn spawn_logged_process_group(
    invocation: &ProcessInvocation,
    logger: &ProcessInvocation,
    span: Span,
) -> Result<Value, RuntimeError> {
    match spawn_logged_process_group_native(invocation, logger, span) {
        Ok(child) => Ok(logged_spawn_record_from_native(child)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn spawn_with_tty(
    invocation: &ProcessInvocation,
    tty: &str,
    span: Span,
) -> Result<Value, RuntimeError> {
    match spawn_with_tty_native(invocation, tty, span) {
        Ok(child) => Ok(spawn_record_from_native(child)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn kill_process_group(pid: i64, signal: i32, span: Span) -> Result<Value, RuntimeError> {
    match kill_process_group_native(pid, signal, span) {
        Ok(()) => Ok(ok_unit()),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn pid1_setup_native(
    signals: &[String],
    subreaper: bool,
    allow_non_pid1: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let pid = rprocess::getpid().as_raw_nonzero().get();
    if pid != 1 && !allow_non_pid1 {
        return Err(RuntimeError::new("pid1-required", "PID must be 1").with_span(span));
    }

    let mut signal_numbers = Vec::new();
    for signal in signals {
        let info = signal_info(signal, span)?;
        signal_numbers.push(info.number);
    }
    if !signal_numbers.contains(&libc::SIGCHLD) {
        signal_numbers.push(libc::SIGCHLD);
    }

    for signal in signal_numbers {
        if let Err(error) = install_signal_handler(signal) {
            return Err(RuntimeError::host("unix-signal", &error).with_span(span));
        }
    }

    if subreaper && let Err(error) = enable_child_subreaper() {
        return Err(RuntimeError::host("unix-subreaper", &error).with_span(span));
    }

    Ok(())
}

pub(crate) fn wait_pid1_event_native(
    deadline: Option<Instant>,
    wake_fd: Option<i64>,
    ready_fds: &[i64],
    span: Span,
) -> Result<Pid1Event, RuntimeError> {
    let wake_fd = wake_fd.map(|fd| raw_fd_arg(fd, "unix-wait-pid1-event", span)).transpose()?;
    let ready_fds = ready_fds.iter().map(|fd| raw_fd_arg(*fd, "unix-wait-pid1-event", span)).collect::<Result<Vec<_>, _>>()?;
    let wait = |timeout| wait_pid1_descriptors(wake_fd, &ready_fds, timeout, span);
    loop {
        let children = drain_child_events_native(span)?;
        if !children.is_empty() {
            return Ok(Pid1Event::children(children));
        }
        if let Some(signal) = take_signal() {
            return Ok(Pid1Event::signal(signal_name(signal)));
        }

        match deadline {
            None => {
                if let Some(event) = wait(WAIT_POLL)? {
                    return Ok(event);
                }
                let children = drain_child_events_native(span)?;
                if !children.is_empty() {
                    return Ok(Pid1Event::children(children));
                }
                if let Some(signal) = take_signal() {
                    return Ok(Pid1Event::signal(signal_name(signal)));
                }
                return Ok(Pid1Event::poll());
            }
            Some(deadline) => {
                let now = Instant::now();
                if now >= deadline {
                    return Ok(wait(Duration::ZERO)?.unwrap_or_else(Pid1Event::timeout));
                }
                if let Some(event) = wait(std::cmp::min(WAIT_POLL, deadline - now))? {
                    return Ok(event);
                }
            }
        }
    }
}

fn wait_pid1_descriptors(
    wake_fd: Option<RawFd>,
    ready_fds: &[RawFd],
    timeout: Duration,
    span: Span,
) -> Result<Option<Pid1Event>, RuntimeError> {
    use rustix::event::{PollFd, PollFlags};
    let mut descriptors: Vec<PollFd<'_>> = wake_fd.iter().chain(ready_fds).map(|fd| {
        // SAFETY: the descriptor is borrowed for this poll only; poll reports a closed descriptor as NVAL.
        PollFd::from_borrowed_fd(unsafe { BorrowedFd::borrow_raw(*fd) }, PollFlags::IN)
    }).collect();
    let timeout = rustix::time::Timespec {
        tv_sec: timeout.as_secs() as i64,
        tv_nsec: i64::from(timeout.subsec_nanos()),
    };
    match rustix::event::poll(&mut descriptors, Some(&timeout)) {
        Ok(_) => {}
        Err(rio::Errno::INTR) => return Ok(None),
        Err(error) => return Err(RuntimeError::host("unix-wait-pid1-event", &io::Error::from(error)).with_span(span)),
    }
    let fail = |message| Err(RuntimeError::new("unix-wait-pid1-event", message).with_span(span));
    let mut observed = descriptors.iter().map(PollFd::revents);
    let wake = wake_fd.and_then(|_| observed.next()).unwrap_or(PollFlags::empty());
    if wake.intersects(PollFlags::NVAL | PollFlags::ERR | PollFlags::HUP) {
        return fail("wake descriptor is closed or has a terminal condition");
    }
    let mut ready = Vec::new();
    for (fd, events) in ready_fds.iter().zip(observed) {
        if events.contains(PollFlags::NVAL) {
            return fail("a ready descriptor is not open");
        }
        if !events.is_empty() {
            ready.push(i64::from(*fd));
        }
    }
    Ok(match (wake.is_empty(), ready.is_empty()) {
        (true, true) => None,
        (true, false) => Some(Pid1Event { ready, ..Pid1Event::of(Pid1EventKind::Ready) }),
        (false, _) => Some(Pid1Event { ready, ..Pid1Event::poll() }),
    })
}

pub(crate) fn reap_child_events(span: Span) -> Result<Value, RuntimeError> {
    Ok(Value::ok(Value::stream(StreamValue::from_live(
        "unix.reap_child_events",
        ChildEventStream {
            events: drain_child_events_native(span)?.into_iter(),
        },
    ))))
}

struct ChildEventStream {
    events: std::vec::IntoIter<ChildEvent>,
}

impl LiveStream for ChildEventStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        Ok(self.events.next().map(child_event_record))
    }
}

pub(crate) fn spawn_process_group_native(
    invocation: &ProcessInvocation,
    notify: bool,
    new_session: bool,
    span: Span,
) -> Result<SpawnedChild, RuntimeError> {
    let session = if new_session { ChildSession::Session } else { ChildSession::Group };
    spawn_child(invocation, session, notify, span)
}

pub(crate) fn spawn_process_group_with_stdio_native(
    invocation: &ProcessInvocation,
    stdout: File,
    stderr: File,
    notify: bool,
    span: Span,
) -> Result<SpawnedChild, RuntimeError> {
    let _status_retention = if invocation.cpu_max.is_some() {
        Some(retain_child_status().map_err(|error| RuntimeError::host("unix-spawn", &error).with_span(span))?)
    } else {
        None
    };
    let mut command = spawn_command_from_invocation(invocation, span)?;
    let cgroup = invocation_cgroup(invocation, "xsh-unix", span)?;
    command
        .stdin(ChildStdio::Null)
        .stdout(ChildStdio::Fd(stdout.into()))
        .stderr(ChildStdio::Fd(stderr.into()));
    let notify_pipe = begin_notify_pipe(&mut command, notify)
        .map_err(|error| RuntimeError::host("unix-notify", &error).with_span(span))?;
    let notify_write = notify_pipe.as_ref().map(|(_, write)| write.as_raw_fd());
    configure_init_child(&mut command, ChildSession::Group, notify_write);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Err(launch_error("unix-spawn", error, span));
        }
    };
    if let Err(error) = assign_cgroup_pid(&cgroup, child.id() as i64, span) {
        return Err(cleanup_spawn_failure(error, &mut [&mut child], span));
    }
    Ok(SpawnedChild {
        pid: child.id() as i64,
        command: String::from_utf8_lossy(&invocation.target).into_owned(),
        argv: spawn_argv(&invocation.argv0, &invocation.argv),
        detach: true,
        new_session: false,
        ignore_hup: true,
        notify_fd: finish_notify_pipe(notify_pipe),
    })
}

pub(crate) fn spawn_logged_process_group_native(
    invocation: &ProcessInvocation,
    logger: &ProcessInvocation,
    span: Span,
) -> Result<LoggedSpawnedChild, RuntimeError> {
    let _status_retention = retain_child_status()
        .map_err(|error| RuntimeError::host("unix-spawn", &error).with_span(span))?;
    let mut command = spawn_command_from_invocation(invocation, span)?;
    let mut logger_command = spawn_command_from_invocation(logger, span)?;
    let cgroup = invocation_cgroup(invocation, "xsh-unix", span)?;
    let (reader, writer) = pipe_files()
        .map_err(|error| RuntimeError::host("unix-spawn-log-pipe", &error).with_span(span))?;
    let stdout = duplicate_file(&writer)
        .map_err(|error| RuntimeError::host("unix-spawn-log-pipe", &error).with_span(span))?;
    let stderr = duplicate_file(&writer)
        .map_err(|error| RuntimeError::host("unix-spawn-log-pipe", &error).with_span(span))?;
    drop(writer);

    command
        .stdin(ChildStdio::Null)
        .stdout(ChildStdio::Fd(stdout.into()))
        .stderr(ChildStdio::Fd(stderr.into()));
    configure_init_child(&mut command, ChildSession::Group, None);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Err(launch_error("unix-spawn", error, span));
        }
    };

    let pid = child.id() as i64;
    if let Err(error) = assign_cgroup_pid(&cgroup, pid, span) {
        return Err(cleanup_spawn_failure(error, &mut [&mut child], span));
    }
    logger_command
        .stdin(ChildStdio::Fd(reader.into()))
        .stdout(ChildStdio::Null)
        .stderr(ChildStdio::Null);
    configure_logger_child(&mut logger_command, child.id() as libc::pid_t);
    let mut logger_child = match logger_command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let error = launch_error("unix-spawn-logger", error, span);
            return Err(cleanup_spawn_failure(error, &mut [&mut child], span));
        }
    };
    if let Err(error) = assign_cgroup_pid(&cgroup, logger_child.id() as i64, span) {
        return Err(cleanup_spawn_failure(error, &mut [&mut child, &mut logger_child], span));
    }

    Ok(LoggedSpawnedChild {
        pid,
        log_pid: logger_child.id() as i64,
        command: String::from_utf8_lossy(&invocation.target).into_owned(),
        argv: spawn_argv(&invocation.argv0, &invocation.argv),
        detach: true,
        new_session: false,
        ignore_hup: true,
    })
}

pub(crate) fn spawn_with_tty_native(
    invocation: &ProcessInvocation,
    tty: &str,
    span: Span,
) -> Result<SpawnedChild, RuntimeError> {
    let tty_path = tty_path(tty, invocation);
    let tty_c = cstring_path(&tty_path, "unix-spawn-tty", span)?;
    spawn_child(invocation, ChildSession::ControllingTty(tty_c), false, span)
}

pub(crate) fn kill_process_group_native(
    pid: i64,
    signal: i32,
    span: Span,
) -> Result<(), RuntimeError> {
    if !(1..=i32::MAX as i64).contains(&pid) {
        return Err(
            RuntimeError::new("pid-range", "pid must be a positive process id").with_span(span),
        );
    }
    let _ = signal_process_group(pid, signal, span)?;
    Ok(())
}

fn signal_process_group(pid: i64, signal: i32, span: Span) -> Result<bool, RuntimeError> {
    let Some(pid) = rprocess::Pid::from_raw(pid as i32) else {
        return Ok(false);
    };
    if signal == 0 {
        return match rprocess::test_kill_process_group(pid) {
            Ok(()) => Ok(true),
            Err(error) if error == rio::Errno::SRCH => Ok(false),
            Err(error) if error == rio::Errno::PERM => match rprocess::test_kill_process(pid) {
                Ok(()) => Ok(true),
                Err(kill_error) if kill_error == rio::Errno::SRCH => Ok(false),
                Err(kill_error) => Err(RuntimeError::host(
                    "unix-kill-process-group",
                    &io::Error::from(kill_error),
                )
                .with_span(span)),
            },
            Err(error) => Err(RuntimeError::host(
                "unix-kill-process-group",
                &io::Error::from(error),
            )
            .with_span(span)),
        };
    }
    let Some(signal) = signal_from_i32(signal) else {
        return Err(RuntimeError::new("invalid-signal", "invalid signal").with_span(span));
    };
    match rprocess::kill_process_group(pid, signal) {
        Ok(()) => Ok(true),
        Err(error) => {
            let error = io::Error::from(error);
            if error.raw_os_error() == Some(rio::Errno::SRCH.raw_os_error()) {
                Ok(false)
            } else if error.raw_os_error() == Some(rio::Errno::PERM.raw_os_error()) {
                match rprocess::kill_process(pid, signal) {
                    Ok(()) => Ok(true),
                    Err(kill_error) => {
                        let kill_error = io::Error::from(kill_error);
                        if kill_error.raw_os_error() == Some(rio::Errno::SRCH.raw_os_error()) {
                            Ok(false)
                        } else {
                            Err(RuntimeError::host("unix-kill-process-group", &kill_error)
                                .with_span(span))
                        }
                    }
                }
            } else {
                Err(RuntimeError::host("unix-kill-process-group", &error).with_span(span))
            }
        }
    }
}

fn process_group_exists(pid: i64) -> bool {
    let Some(pid) = rprocess::Pid::from_raw(pid as i32) else {
        return false;
    };
    match rprocess::test_kill_process_group(pid) {
        Ok(()) => true,
        Err(error) => error == rio::Errno::PERM,
    }
}

fn remaining_process_groups(groups: &[i64]) -> Vec<i64> {
    groups
        .iter()
        .copied()
        .filter(|pid| process_group_exists(*pid))
        .collect()
}

fn reap_process_groups_until_timeout(
    groups: &[i64],
    timeout: Duration,
    reaped: &mut Vec<ChildEvent>,
    span: Span,
) -> Result<Vec<i64>, RuntimeError> {
    let started = Instant::now();
    loop {
        reaped.extend(drain_child_events_native(span)?);
        let remaining = remaining_process_groups(groups);
        let wait = timeout.saturating_sub(started.elapsed());
        if remaining.is_empty() || wait.is_zero() {
            return Ok(remaining);
        }
        std::thread::sleep(wait.min(WAIT_POLL));
    }
}

pub(crate) fn shutdown_process_groups_native(
    groups: &[i64],
    term_timeout: Duration,
    kill_timeout: Duration,
    span: Span,
) -> Result<Pid1Shutdown, RuntimeError> {
    for pid in groups {
        if !(1..=i32::MAX as i64).contains(pid) {
            return Err(
                RuntimeError::new("pid-range", "pid must be a positive process id").with_span(span),
            );
        }
    }

    let mut term_sent = 0_i64;
    for pid in groups {
        if signal_process_group(*pid, libc::SIGTERM, span)? {
            term_sent += 1;
        }
    }
    let mut reaped = Vec::new();
    let remaining_after_term = reap_process_groups_until_timeout(groups, term_timeout, &mut reaped, span)?;
    let mut kill_sent = 0_i64;
    for pid in &remaining_after_term {
        if signal_process_group(*pid, libc::SIGKILL, span)? {
            kill_sent += 1;
        }
    }
    let remaining = reap_process_groups_until_timeout(groups, kill_timeout, &mut reaped, span)?;

    Ok(Pid1Shutdown {
        term_sent,
        kill_sent,
        reaped,
        remaining,
    })
}

pub(crate) fn exec(
    invocation: &ProcessInvocation,
    cwd: Option<&Path>,
    policy: &mut dyn CancellationPolicy,
    span: Span,
) -> Result<Value, RuntimeError> {
    let mut command = match command_from_invocation_cwd(invocation, cwd, span) {
        Ok(command) => command,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    if let Err(error) = exec_redirections(&mut command, invocation, policy, span) {
        return Ok(Value::err(Value::Error(Box::new(error))));
    }
    keep_script_sigpipe_disposition(&mut command);
    if let Err(error) = place_this_process(&mut command, invocation, "unix-exec", span) {
        return Ok(Value::err(Value::Error(Box::new(error))));
    }
    Ok(Value::err(Value::Error(Box::new(launch_error("unix-exec", replace_process(&mut command), span)))))
}

pub(crate) fn exec_env(
    invocation: &ProcessInvocation,
    cwd: Option<&Path>,
    argv0: Option<&str>,
    block_signals: &[i32],
    policy: &mut dyn CancellationPolicy,
    span: Span,
) -> Result<Value, RuntimeError> {
    if invocation.env.keys().any(|key| key.is_empty() || key.contains(&0) || key.contains(&b'='))
        || invocation.env.values().any(|value| value.contains(&0))
        || argv0.is_some_and(|value| value.as_bytes().contains(&0))
    {
        return Ok(Value::err(Value::Error(Box::new(RuntimeError::new(
            "unix-exec-env", "invalid environment key, value, or argv0",
        ).with_span(span)))));
    }
    let mut command = match command_from_invocation_cwd(invocation, cwd, span) {
        Ok(command) => command,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    if let Some(argv0) = argv0 { command.arg0(argv0); }
    if let Err(error) = exec_redirections(&mut command, invocation, policy, span) {
        return Ok(Value::err(Value::Error(Box::new(error))));
    }
    keep_script_sigpipe_disposition(&mut command);
    block_signals_in_child(&mut command, block_signals);
    if let Err(error) = place_this_process(&mut command, invocation, "unix-exec-env", span) {
        return Ok(Value::err(Value::Error(Box::new(error))));
    }
    Ok(Value::err(Value::Error(Box::new(launch_error("unix-exec-env", replace_process(&mut command), span)))))
}

// std gives SIGPIPE its default action and empties the signal mask before it
// starts the program, and leaves both so when that fails. The script goes on
// from here, and its next write to a closed pipe would then end it.
fn replace_process(command: &mut Command) -> io::Error {
    // SAFETY: the calls only read and set this process's signal state, through valid pointers.
    unsafe {
        let mut mask: libc::sigset_t = std::mem::zeroed();
        libc::pthread_sigmask(libc::SIG_SETMASK, std::ptr::null(), &mut mask);
        let error = command.exec();
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        libc::pthread_sigmask(libc::SIG_SETMASK, &mask, std::ptr::null_mut());
        error
    }
}

/// Puts the child in its cgroup, then gives it its identity, then its Landlock domain.
fn place_child(command: &mut SpawnCommand, invocation: &ProcessInvocation, kind: &str, span: Span) -> Result<(), RuntimeError> {
    if let Some(cgroup) = &invocation.cgroup {
        command.cgroup(cgroup).map_err(|error| launch_error(kind, error, span))?;
    }
    if let Some(credentials) = &invocation.credentials {
        command.credentials(credentials).map_err(|error| launch_error(kind, error, span))?;
    }
    if let Some(confinement) = &invocation.confinement {
        crate::runtime::confinement::prepare(confinement, command).map_err(|error| process_error(error, span))?;
    }
    Ok(())
}

fn place_this_process(command: &mut Command, invocation: &ProcessInvocation, kind: &str, span: Span) -> Result<(), RuntimeError> {
    let mut setup = SpawnCommand::new("");
    place_child(&mut setup, invocation, kind, span)?;
    setup.transfer_setup_to(command);
    Ok(())
}

fn process_error(error: RunError, span: Span) -> RuntimeError {
    let facets = error.facets();
    let mut runtime = RuntimeError::new(error.kind, error.message).with_span(span);
    runtime.facets = facets;
    runtime
}

fn launch_error(kind: &str, error: io::Error, span: Span) -> RuntimeError {
    if let Some(cause) = crate::runtime::cgroup::join_failure(&error) {
        return RuntimeError::new("cgroup", format!("cannot join the child's cgroup: {cause}"))
            .with_host_facet(&cause)
            .with_span(span);
    }
    match crate::runtime::credentials::change_failure(&error) {
        Some(cause) => RuntimeError::new("unix-credentials", format!("cannot apply the child credentials: {cause}"))
            .with_host_facet(&cause),
        None => RuntimeError::host(kind, &error),
    }
    .with_span(span)
}

// std empties the signal mask of a command it starts; the hook runs after that
// and adds the signals the caller asked to have blocked. SIGKILL and SIGSTOP
// cannot be blocked, which the kernel enforces by ignoring them in the set.
fn block_signals_in_child(command: &mut Command, signals: &[i32]) {
    if signals.is_empty() {
        return;
    }
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut set);
        for signal in signals {
            libc::sigaddset(&mut set, *signal);
        }
    }
    // SAFETY: the hook only calls the async-signal-safe sigprocmask.
    unsafe {
        command.pre_exec(move || {
            if libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }
}

// std resets SIGPIPE to the default action in every command it starts, which
// would discard an inherited or script-chosen ignore across exec. The hook
// runs after that reset.
fn keep_script_sigpipe_disposition(command: &mut Command) {
    // SAFETY: the hook only calls async-signal-safe functions.
    unsafe {
        command.pre_exec(|| {
            crate::runtime::process::apply_sigpipe_disposition_to_child();
            Ok(())
        });
    }
}

// Exec replaces every thread, so bytes input cannot be fed by the usual
// writer thread. An anonymous file owns all input before the image changes.
fn exec_redirections(
    command: &mut Command,
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
    span: Span,
) -> Result<(), RuntimeError> {
    let map_error = |error: crate::runtime::value::RunError| {
        RuntimeError::new(error.kind, error.message).with_span(span)
    };
    validate_input_sources(&invocation.redirections).map_err(map_error)?;
    let mut input = None;
    let mut redirections = invocation.redirections.clone();
    for redirection in &mut redirections {
        if let ProcessRedirection::Input { bytes } = redirection {
            let file = unsafe { libc::tmpfile() };
            if file.is_null() {
                return Err(RuntimeError::host("unix-exec", &io::Error::last_os_error()).with_span(span));
            }
            let fd = unsafe { libc::fileno(file) };
            let owned = unsafe { rio::fcntl_dupfd_cloexec(BorrowedFd::borrow_raw(fd), 3) };
            unsafe { libc::fclose(file) };
            let owned = owned.map_err(|error| RuntimeError::host("unix-exec", &io::Error::from(error)).with_span(span))?;
            let mut file = File::from(owned);
            file.write_all(bytes).and_then(|()| file.rewind())
                .map_err(|error| RuntimeError::host("unix-exec", &error).with_span(span))?;
            *redirection = ProcessRedirection::Dup { stream: RedirectionStream::Stdin, fd: file.as_raw_fd() };
            input = Some(file);
        }
    }
    let mut setup = crate::runtime::spawn::Command::new("");
    crate::runtime::process::inherit_standard_streams(&mut setup, 7, &redirections);
    apply_redirections(&mut setup, &redirections, policy).map_err(map_error)?;
    setup.transfer_setup_to(command);
    drop(input);
    Ok(())
}

pub(crate) fn set_hostname(hostname: &str, span: Span) -> Result<Value, RuntimeError> {
    match rustix::system::sethostname(hostname.as_bytes()) {
        Ok(()) => Ok(ok_unit()),
        Err(e) => Ok(io_error("unix-set-hostname", io::Error::from(e), span)),
    }
}

pub(crate) fn uptime_seconds(span: Span) -> Result<Value, RuntimeError> {
    uptime_seconds_impl(span)
}

pub(crate) fn tty(span: Span) -> Result<Value, RuntimeError> {
    match termios::ttyname(stdio::stdin(), Vec::new()) {
        Ok(cstr) => {
            let bytes = cstr.to_bytes();
            if bytes.is_empty() {
                return Ok(error_value("unix-tty", "stdin is not a tty", span));
            }
            Ok(Value::ok(Value::Str(
                String::from_utf8_lossy(bytes).as_ref().into(),
            )))
        }
        Err(e) => Ok(io_error("unix-tty", io::Error::from(e), span)),
    }
}

pub(crate) fn id(span: Span) -> Result<Value, RuntimeError> {
    let groups = match supplementary_groups(span) {
        Ok(groups) => groups,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    // The kernel's own list, unsorted and without the primary gid unless the
    // kernel holds it there, which is what a privilege dump must show.
    let supplementary = match rprocess::getgroups() {
        Ok(gids) => gids
            .into_iter()
            .map(|gid| Value::Int(i64::from(gid.as_raw())))
            .collect::<Vec<_>>(),
        Err(error) => {
            return Ok(Value::err(Value::Error(Box::new(
                RuntimeError::host("unix-id", &io::Error::from(error)).with_span(span),
            ))));
        }
    };
    Ok(Value::ok(Value::Record(
        crate::runtime::value::RecordMap::from([
            (
                Arc::from("uid"),
                Value::Int(rprocess::getuid().as_raw() as i64),
            ),
            (
                Arc::from("euid"),
                Value::Int(rprocess::geteuid().as_raw() as i64),
            ),
            (
                Arc::from("gid"),
                Value::Int(rprocess::getgid().as_raw() as i64),
            ),
            (
                Arc::from("egid"),
                Value::Int(rprocess::getegid().as_raw() as i64),
            ),
            (Arc::from("groups"), Value::List(groups)),
            (Arc::from("supplementary"), Value::List(supplementary)),
        ]),
    )))
}

pub(crate) fn tty_attrs(fd: i64, span: Span) -> Result<Value, RuntimeError> {
    let fd = match raw_fd_arg(fd, "unix-tty-attrs", span) {
        Ok(fd) => fd,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let attrs = match termios::tcgetattr(borrowed) {
        Ok(a) => a,
        Err(e) => return Ok(io_error("unix-tty-attrs", io::Error::from(e), span)),
    };
    Ok(Value::ok(tty_attrs_record(&attrs)))
}

pub(crate) fn set_tty_attrs(
    record: &crate::runtime::value::RecordMap,
    fd: i64,
    when: &str,
    span: Span,
) -> Result<Value, RuntimeError> {
    let when = match when {
        "now" => termios::OptionalActions::Now,
        "drain" => termios::OptionalActions::Drain,
        "flush" => termios::OptionalActions::Flush,
        other => {
            return Ok(error_value(
                "invalid-argument",
                format!("when must be `now`, `drain`, or `flush`, found `{other}`"),
                span,
            ));
        }
    };
    let fd = match raw_fd_arg(fd, "unix-tty-attrs", span) {
        Ok(fd) => fd,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let mut attrs = match termios::tcgetattr(borrowed) {
        Ok(a) => a,
        Err(e) => return Ok(io_error("unix-tty-attrs", io::Error::from(e), span)),
    };
    #[cfg(target_vendor = "apple")]
    let previous_extproc = attrs.local_modes.bits() & libc::EXTPROC as u64 != 0;
    attrs.input_modes =
        termios::InputModes::from_bits_retain(
            record_uint(record, "iflag", "unix-tty-attrs", span)? as _,
        );
    attrs.output_modes =
        termios::OutputModes::from_bits_retain(
            record_uint(record, "oflag", "unix-tty-attrs", span)? as _,
        );
    attrs.control_modes = termios::ControlModes::from_bits_retain(record_uint(
        record,
        "cflag",
        "unix-tty-attrs",
        span,
    )? as _);
    attrs.local_modes =
        termios::LocalModes::from_bits_retain(
            record_uint(record, "lflag", "unix-tty-attrs", span)? as _,
        );
    if let Some(chars) = record.get("control_chars") {
        let chars = match chars {
            Value::List(items) => items,
            value => {
                return Err(RuntimeError::new(
                    "type-error",
                    format!(
                        "control_chars expected List[Int], found {}",
                        value.type_name()
                    ),
                )
                .with_span(span));
            }
        };
        let nccs = std::mem::size_of_val(&attrs.special_codes);
        for (index, value) in chars.iter().enumerate().take(nccs) {
            let Value::Int(value) = value else {
                return Err(
                    RuntimeError::new("type-error", "control_chars expected List[Int]")
                        .with_span(span),
                );
            };
            if !(0..=u8::MAX as i64).contains(value) {
                return Err(RuntimeError::new(
                    "unix-tty-attrs",
                    "control character values must be between 0 and 255",
                )
                .with_span(span));
            }
            // SpecialCodes wraps [u8; NCCS] with layout verified by rustix's own static checks.
            unsafe {
                *(&mut attrs.special_codes as *mut _ as *mut u8).add(index) = *value as u8;
            }
        }
    }
    if let Some(Value::Int(line)) = record.get("line") {
        match u8::try_from(*line) {
            Ok(line) => {
                #[cfg(any(target_os = "linux", target_os = "android"))]
                {
                    attrs.line_discipline = line;
                }
                #[cfg(not(any(target_os = "linux", target_os = "android")))]
                let _ = line;
            }
            Err(_) => {
                return Ok(error_value(
                    "invalid-argument",
                    "line must be between 0 and 255",
                    span,
                ));
            }
        }
    }
    let ispeed = record_uint(record, "ispeed", "unix-tty-attrs", span)? as u32;
    let ospeed = record_uint(record, "ospeed", "unix-tty-attrs", span)? as u32;
    // Equal speeds use the output baud bits on Linux; setting the same input
    // speed would add an explicit CIBAUD field and change an otherwise exact
    // round trip of the caller's control flags.
    if (ispeed != ospeed && attrs.set_input_speed(ispeed).is_err())
        || attrs.set_output_speed(ospeed).is_err()
    {
        return Ok(io_error(
            "unix-tty-attrs",
            io::Error::from(rustix::io::Errno::INVAL),
            span,
        ));
    }
    if let Err(e) = termios::tcsetattr(borrowed, when, &attrs) {
        return Ok(io_error("unix-tty-attrs", io::Error::from(e), span));
    }
    #[cfg(target_vendor = "apple")]
    {
        let enabled = attrs.local_modes.bits() & libc::EXTPROC as u64 != 0;
        if enabled != previous_extproc {
            let value: libc::c_int = enabled.into();
            // SAFETY: fd is borrowed for this call and TIOCEXT reads one c_int.
            if unsafe { libc::ioctl(fd, libc::TIOCEXT, &value) } == -1 {
                return Ok(io_error("unix-tty-attrs", io::Error::last_os_error(), span));
            }
        }
    }
    Ok(ok_unit())
}

pub(crate) fn kill_all(name: &str, signal: &str, span: Span) -> Result<Value, RuntimeError> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(error_value(
            "unix-kill-all",
            "process name cannot be empty",
            span,
        ));
    }

    let signal = match signal_info(signal, span) {
        Ok(signal) => signal,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    let processes = match list_processes(span) {
        Ok(processes) => processes,
        Err(error) => return Ok(Value::err(Value::Error(Box::new(error)))),
    };
    let mut process_values = Vec::new();
    while let Some(process) = processes.next_live(span)? {
        process_values.push(process);
    }
    let targets = matching_targets(
        process_values.iter(),
        name,
        rprocess::getpid().as_raw_pid() as i64,
    );
    let mut signaled = 0_i64;

    for target in &targets {
        let Some(pid) = rprocess::Pid::from_raw(target.pid as i32) else {
            continue;
        };
        let Some(signal) = signal_from_i32(signal.number) else {
            return Ok(error_value("invalid-signal", "invalid signal", span));
        };
        match rprocess::kill_process(pid, signal) {
            Ok(()) => signaled += 1,
            Err(error) => {
                let error = io::Error::from(error);
                match error.raw_os_error() {
                    Some(libc::ESRCH) => {}
                    Some(libc::EPERM) => {
                        return Ok(error_value("permission-denied", "permission denied", span));
                    }
                    Some(libc::EINVAL) => {
                        return Ok(error_value("invalid-signal", "invalid signal", span));
                    }
                    _ => return Ok(error_value("unix-kill-all", error.to_string(), span)),
                }
            }
        }
    }

    if signaled == 0 {
        return Ok(error_value(
            "process-missing",
            "no matching process was signaled",
            span,
        ));
    }

    Ok(Value::ok(Value::Record(
        crate::runtime::value::RecordMap::from([
            (Arc::from("matched"), Value::Int(targets.len() as i64)),
            (Arc::from("signaled"), Value::Int(signaled)),
        ]),
    )))
}

extern "C" fn handle_signal(signal: libc::c_int) {
    if signal != libc::SIGCHLD {
        PENDING_SIGNAL.store(signal, Ordering::Relaxed);
    }
}

fn install_signal_handler(signal: libc::c_int) -> io::Result<()> {
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = handle_signal as *const () as usize;
    action.sa_flags = 0;
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
    }
    if signal == libc::SIGCHLD {
        set_sigchld_action(&action)
    } else if unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn take_signal() -> Option<libc::c_int> {
    match PENDING_SIGNAL.swap(0, Ordering::Relaxed) {
        0 => None,
        signal => Some(signal),
    }
}

fn signal_name(signal: libc::c_int) -> &'static str {
    match signal {
        libc::SIGHUP => "HUP",
        libc::SIGTERM => "TERM",
        libc::SIGUSR1 => "USR1",
        libc::SIGUSR2 => "USR2",
        libc::SIGINT => "INT",
        _ => "",
    }
}

#[cfg(target_os = "linux")]
fn enable_child_subreaper() -> io::Result<()> {
    // Passing our own (nonzero) pid sets PR_SET_CHILD_SUBREAPER, marking this
    // process as the subreaper for its descendants.
    rprocess::set_child_subreaper(Some(rprocess::getpid())).map_err(io::Error::from)
}

#[cfg(not(target_os = "linux"))]
fn enable_child_subreaper() -> io::Result<()> {
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct ChildEvent {
    pub(crate) pid: i64,
    pub(crate) status: ProcessStatus,
}

#[derive(Clone, Debug)]
pub(crate) struct Pid1Event {
    pub(crate) kind: Pid1EventKind,
    pub(crate) signal: String,
    pub(crate) children: Vec<ChildEvent>,
    pub(crate) ready: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Pid1EventKind {
    Ready,
    Signal,
    Children,
    Poll,
    Timeout,
}

impl Pid1Event {
    fn of(kind: Pid1EventKind) -> Self {
        Self { kind, signal: String::new(), children: Vec::new(), ready: Vec::new() }
    }

    fn signal(signal: &str) -> Self {
        Self { signal: signal.to_string(), ..Self::of(Pid1EventKind::Signal) }
    }

    fn children(children: Vec<ChildEvent>) -> Self {
        Self { children, ..Self::of(Pid1EventKind::Children) }
    }

    fn poll() -> Self {
        Self::of(Pid1EventKind::Poll)
    }

    fn timeout() -> Self {
        Self::of(Pid1EventKind::Timeout)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SpawnedChild {
    pub(crate) pid: i64,
    pub(crate) command: String,
    pub(crate) argv: Vec<String>,
    pub(crate) detach: bool,
    pub(crate) new_session: bool,
    pub(crate) ignore_hup: bool,
    // Read end of the readiness pipe when spawned with `notify: true`, else -1.
    // The child inherits the write end as the fd named by the `NOTIFY_FD` env
    // var and writes a byte when ready; poll this fd with `unix.notify_ready`.
    pub(crate) notify_fd: i64,
}

#[derive(Clone, Debug)]
pub(crate) struct LoggedSpawnedChild {
    pub(crate) pid: i64,
    pub(crate) log_pid: i64,
    pub(crate) command: String,
    pub(crate) argv: Vec<String>,
    pub(crate) detach: bool,
    pub(crate) new_session: bool,
    pub(crate) ignore_hup: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct Pid1Shutdown {
    pub(crate) term_sent: i64,
    pub(crate) kill_sent: i64,
    pub(crate) reaped: Vec<ChildEvent>,
    pub(crate) remaining: Vec<i64>,
}

fn wait_one_child_event(span: Span) -> Result<Option<ChildEvent>, RuntimeError> {
    let Some((pid, status)) = (match wait_any_child_nohang() {
        Ok(wait) => wait,
        Err(error) => {
            if error.raw_os_error() == Some(libc::ECHILD) {
                return Ok(None);
            }
            return Err(RuntimeError::host("unix-waitpid", &error).with_span(span));
        }
    }) else {
        return Ok(None);
    };
    let pid = pid.as_raw_pid() as i64;
    Ok(Some(ChildEvent {
        pid,
        status: child_status_from_wait(pid, status),
    }))
}

pub(crate) fn drain_child_events_native(span: Span) -> Result<Vec<ChildEvent>, RuntimeError> {
    let mut events = Vec::new();
    loop {
        match wait_one_child_event(span)? {
            Some(event) => events.push(event),
            None => return Ok(events),
        }
    }
}

fn child_status_from_wait(pid: i64, status: rprocess::WaitStatus) -> ProcessStatus {
    let (success, kind, code) = if status.exited() {
        let code = status.exit_status().unwrap_or(0);
        (code == 0, ProcessSegmentStatusKind::Exit, Some(code))
    } else if status.signaled() {
        (
            false,
            ProcessSegmentStatusKind::Signal,
            status.terminating_signal(),
        )
    } else {
        (false, ProcessSegmentStatusKind::Signal, None)
    };
    ProcessStatus::from_segments(vec![ProcessSegmentStatus {
        index: 0,
        target: Vec::new(),
        pid: Some(pid as u32),
        success,
        kind,
        code,
        error_kind: None,
        error_message: None,
        errno: None,
        usage: None,
    }])
}

fn child_event_record(event: ChildEvent) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("pid"), Value::Int(event.pid)),
        (Arc::from("status"), Value::Status(event.status)),
    ]))
}

fn spawn_child(
    invocation: &ProcessInvocation,
    session: ChildSession,
    notify: bool,
    span: Span,
) -> Result<SpawnedChild, RuntimeError> {
    let _status_retention = if invocation.cpu_max.is_some() {
        Some(retain_child_status().map_err(|error| RuntimeError::host("unix-spawn", &error).with_span(span))?)
    } else {
        None
    };
    let mut command = spawn_command_from_invocation(invocation, span)?;
    let cgroup = invocation_cgroup(invocation, "xsh-unix", span)?;
    let new_session = !matches!(session, ChildSession::Group);
    if !matches!(session, ChildSession::ControllingTty(_)) {
        command
            .stdin(ChildStdio::Null)
            .stdout(ChildStdio::Null)
            .stderr(ChildStdio::Null);
    }
    let notify_pipe = begin_notify_pipe(&mut command, notify)
        .map_err(|error| RuntimeError::host("unix-notify", &error).with_span(span))?;
    let notify_write = notify_pipe.as_ref().map(|(_, write)| write.as_raw_fd());
    configure_init_child(&mut command, session, notify_write);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Err(launch_error("unix-spawn", error, span));
        }
    };
    if let Err(error) = assign_cgroup_pid(&cgroup, child.id() as i64, span) {
        return Err(cleanup_spawn_failure(error, &mut [&mut child], span));
    }
    Ok(SpawnedChild {
        pid: child.id() as i64,
        command: String::from_utf8_lossy(&invocation.target).into_owned(),
        argv: spawn_argv(&invocation.argv0, &invocation.argv),
        detach: true,
        new_session,
        ignore_hup: true,
        notify_fd: finish_notify_pipe(notify_pipe),
    })
}

fn spawn_command_from_invocation(
    invocation: &ProcessInvocation,
    span: Span,
) -> Result<SpawnCommand, RuntimeError> {
    spawn_command_from_invocation_cwd(invocation, Some(&invocation.cwd), span)
}

fn spawn_command_from_invocation_cwd(
    invocation: &ProcessInvocation,
    cwd: Option<&Path>,
    span: Span,
) -> Result<SpawnCommand, RuntimeError> {
    let executable = resolve_executable(invocation)
        .map_err(|error| process_error(error, span))?;
    let mut command = SpawnCommand::new(executable);
    command
        .arg0(OsStr::from_bytes(&invocation.argv0))
        .args(invocation.argv.iter().map(|arg| OsStr::from_bytes(arg)));
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    for (name, value) in &invocation.env {
        command.env(os_string_from_bytes(name), os_string_from_bytes(value));
    }
    place_child(&mut command, invocation, "unix-spawn", span)?;
    Ok(command)
}

// An inherited directory is already held by the kernel. Re-entering its
// pathname can fail after its permissions change or the directory is removed.
fn command_from_invocation_cwd(
    invocation: &ProcessInvocation,
    cwd: Option<&Path>,
    span: Span,
) -> Result<Command, RuntimeError> {
    let executable = resolve_executable(invocation)
        .map_err(|error| process_error(error, span))?;
    let mut command = Command::new(executable);
    command
        .arg0(OsStr::from_bytes(&invocation.argv0))
        .args(invocation.argv.iter().map(|arg| OsStr::from_bytes(arg)));
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command.env_clear();
    for (name, value) in &invocation.env {
        command.env(os_string_from_bytes(name), os_string_from_bytes(value));
    }
    Ok(command)
}

fn invocation_cgroup(
    invocation: &ProcessInvocation,
    prefix: &str,
    span: Span,
) -> Result<CgroupScope, RuntimeError> {
    CgroupScope::cpu_max(invocation.cpu_max, prefix)
        .map_err(|error| cgroup_runtime_error(error, span))
}

fn assign_cgroup_pid(scope: &CgroupScope, pid: i64, span: Span) -> Result<(), RuntimeError> {
    scope
        .assign_pid(pid)
        .map_err(|error| cgroup_runtime_error(error, span))
}

fn cleanup_spawn_failure(
    mut primary: RuntimeError,
    children: &mut [&mut SpawnChild],
    span: Span,
) -> RuntimeError {
    let group = rprocess::Pid::from_raw(children[0].id() as i32).expect("spawn returns a positive pid");
    if let Err(error) = rprocess::kill_process_group(group, rprocess::Signal::KILL)
        && error != rio::Errno::SRCH
    {
        primary.contexts.push(ErrorContext {
            kind: "unix-spawn-cleanup".to_string(),
            message: Some(format!("cannot terminate process group: {error}")),
            span: Some(span),
        });
    }
    for child in children {
        let stopped = match child.kill() {
            Ok(()) => true,
            Err(error) if error.raw_os_error() == Some(libc::ESRCH) => true,
            Err(error) => {
                primary.contexts.push(ErrorContext {
                    kind: "unix-spawn-cleanup".to_string(),
                    message: Some(format!("cannot terminate child: {error}")),
                    span: Some(span),
                });
                false
            }
        };
        if stopped && let Err(error) = child.wait() {
            primary.contexts.push(ErrorContext {
                kind: "unix-spawn-cleanup".to_string(),
                message: Some(format!("cannot reap child: {error}")),
                span: Some(span),
            });
        }
    }
    primary
}

fn cgroup_runtime_error(error: CgroupError, span: Span) -> RuntimeError {
    RuntimeError::new(error.kind, error.message).with_span(span)
}

enum ChildSession {
    Group,
    Session,
    ControllingTty(CString),
}

fn configure_init_child(
    command: &mut SpawnCommand,
    session: ChildSession,
    notify_write_fd: Option<RawFd>,
) {
    command.reset_signals(SignalReset {
        signals: &[
            libc::SIGHUP,
            libc::SIGINT,
            libc::SIGTERM,
            libc::SIGUSR1,
            libc::SIGUSR2,
        ],
        sigpipe_ignored: false,
    });
    command.ignore_hup();
    if let Some(fd) = notify_write_fd {
        command.inherit_fd(fd);
    }
    match session {
        ChildSession::Group => {
            command.process_group(0);
        }
        ChildSession::Session => {
            command.new_session();
        }
        ChildSession::ControllingTty(tty) => {
            command.controlling_tty(tty);
        }
    }
}

fn configure_logger_child(command: &mut SpawnCommand, service_pid: libc::pid_t) {
    command.reset_signals(SignalReset {
        signals: &[
            libc::SIGHUP,
            libc::SIGINT,
            libc::SIGTERM,
            libc::SIGUSR1,
            libc::SIGUSR2,
        ],
        sigpipe_ignored: false,
    });
    command.ignore_hup();
    command.process_group(service_pid);
}

fn pipe_files() -> io::Result<(File, File)> {
    let (read, write) = rpipe::pipe().map_err(io::Error::from)?;
    set_cloexec(&read)?;
    set_cloexec(&write)?;
    Ok((File::from(read), File::from(write)))
}

fn set_nonblocking(fd: RawFd) {
    unsafe {
        let fd = BorrowedFd::borrow_raw(fd);
        if let Ok(mut flags) = rfs::fcntl_getfl(fd) {
            flags.insert(rfs::OFlags::NONBLOCK);
            let _ = rfs::fcntl_setfl(fd, flags);
        }
    }
}

// Set up a readiness pipe for a child when `notify` is true. The write end's fd
// number is published to the child as `NOTIFY_FD` (sd_notify convention); the
// child's inherit action clears its CLOEXEC so it survives exec. Returns the
// pipe files; the caller passes the write fd to `configure_init_child` and
// finishes with `finish_notify_pipe` after spawn.
fn begin_notify_pipe(command: &mut SpawnCommand, notify: bool) -> io::Result<Option<(File, File)>> {
    if !notify {
        return Ok(None);
    }
    let (read, write) = pipe_files()?;
    command.env("NOTIFY_FD", write.as_raw_fd().to_string());
    Ok(Some((read, write)))
}

// After spawn: the parent drops the write end and keeps the non-blocking read
// end, transferring its ownership out as a raw fd the caller polls with
// `notify_ready_native` and releases with `notify_close_native`.
fn finish_notify_pipe(pipe: Option<(File, File)>) -> i64 {
    match pipe {
        Some((read, write)) => {
            drop(write);
            let fd = read.into_raw_fd();
            set_nonblocking(fd);
            fd as i64
        }
        None => -1,
    }
}

pub(crate) fn notify_ready_native(fd: i64, span: Span) -> Result<bool, RuntimeError> {
    if fd < 0 {
        return Ok(false);
    }
    let fd = unsafe { BorrowedFd::borrow_raw(fd as RawFd) };
    let mut ready = false;
    let mut buf = [0u8; 256];
    loop {
        match rio::read(fd, &mut buf) {
            Ok(n) if n > 0 => {
                ready = true;
                continue;
            }
            Ok(_) => break, // writer closed without (further) notifying
            Err(rio::Errno::INTR) => continue,
            Err(error) if error == rio::Errno::AGAIN || error == rio::Errno::WOULDBLOCK => break,
            Err(error) => {
                return Err(RuntimeError::host("unix-notify", &error).with_span(span));
            }
        }
    }
    Ok(ready)
}

pub(crate) fn notify_close_native(fd: i64, _span: Span) -> Result<(), RuntimeError> {
    if fd < 0 {
        return Ok(());
    }
    // SAFETY: the script owns the notification descriptor it passes.
    unsafe { crate::script_descriptors::close(fd as RawFd) };
    Ok(())
}

fn set_cloexec<Fd: std::os::fd::AsFd>(fd: Fd) -> io::Result<()> {
    let mut flags = rio::fcntl_getfd(&fd).map_err(io::Error::from)?;
    flags.insert(rio::FdFlags::CLOEXEC);
    rio::fcntl_setfd(fd, flags).map_err(io::Error::from)
}

fn duplicate_file(file: &File) -> io::Result<File> {
    rio::fcntl_dupfd_cloexec(file, 0)
        .map(File::from)
        .map_err(io::Error::from)
}

fn signal_from_i32(signal: i32) -> Option<rprocess::Signal> {
    NonZeroI32::new(signal)
        .map(|signal| unsafe { rprocess::Signal::from_raw_nonzero_unchecked(signal) })
}

fn tty_path(id: &str, invocation: &ProcessInvocation) -> PathBuf {
    tty_path_for(id, invocation, cfg!(feature = "native-tests"))
}

fn tty_path_for(id: &str, invocation: &ProcessInvocation, test_host: bool) -> PathBuf {
    if id.contains('/') {
        return PathBuf::from(id);
    }
    if test_host
        && let Some(directory) = invocation
        .env
        .get(b"XSH_UNIX_TTY_DIR".as_slice())
        .or_else(|| invocation.env.get(b"SEED_INIT_TTY_DIR".as_slice()))
    {
        return PathBuf::from(os_string_from_bytes(directory)).join(id);
    }
    PathBuf::from("/dev").join(id)
}

fn spawn_argv(argv0: &[u8], argv: &[Vec<u8>]) -> Vec<String> {
    std::iter::once(argv0)
        .chain(argv.iter().map(Vec::as_slice))
        .map(|item| String::from_utf8_lossy(item).into_owned())
        .collect()
}

fn spawn_record_from_native(child: SpawnedChild) -> Value {
    let argv_values = child
        .argv
        .into_iter()
        .map(|item| Value::Str(item.into()))
        .collect::<Vec<_>>();
    Value::ok(Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("pid"), Value::Int(child.pid)),
        (Arc::from("command"), Value::Str(child.command.into())),
        (Arc::from("argv"), Value::List(argv_values)),
        (Arc::from("detach"), Value::Bool(child.detach)),
        (Arc::from("new_session"), Value::Bool(child.new_session)),
        (Arc::from("ignore_hup"), Value::Bool(child.ignore_hup)),
        (Arc::from("notify_fd"), Value::Int(child.notify_fd)),
    ])))
}

fn logged_spawn_record_from_native(child: LoggedSpawnedChild) -> Value {
    let argv_values = child
        .argv
        .into_iter()
        .map(|item| Value::Str(item.into()))
        .collect::<Vec<_>>();
    Value::ok(Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("pid"), Value::Int(child.pid)),
        (Arc::from("log_pid"), Value::Int(child.log_pid)),
        (Arc::from("command"), Value::Str(child.command.into())),
        (Arc::from("argv"), Value::List(argv_values)),
        (Arc::from("detach"), Value::Bool(child.detach)),
        (Arc::from("new_session"), Value::Bool(child.new_session)),
        (Arc::from("ignore_hup"), Value::Bool(child.ignore_hup)),
    ])))
}

fn os_string_from_bytes(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

// The Linux body of `unix.uptime_seconds` is retired.
//
// On Linux the registry binds the entry to the embedded `unix` module, which
// owns the `/proc/uptime` reading policy and reports read failures with the
// `unix-uptime` kind. Reaching this arm means binding selection regressed, so
// it reports that instead of reading `/proc/uptime` a second way.
#[cfg(target_os = "linux")]
fn uptime_seconds_impl(span: Span) -> Result<Value, RuntimeError> {
    Ok(error_value(
        "unix-uptime",
        "the embedded standard-library implementation owns unix.uptime_seconds on Linux",
        span,
    ))
}

#[cfg(target_os = "macos")]
fn uptime_seconds_impl(span: Span) -> Result<Value, RuntimeError> {
    let mut boot_time: libc::timeval = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::timeval>();
    let mut mib = [libc::CTL_KERN, libc::KERN_BOOTTIME];
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as libc::c_uint,
            &mut boot_time as *mut _ as *mut libc::c_void,
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 {
        return Ok(io_error("unix-uptime", io::Error::last_os_error(), span));
    }
    let now = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => duration.as_secs() as i64,
        Err(error) => return Ok(error_value("unix-uptime", error.to_string(), span)),
    };
    Ok(Value::ok(Value::Int(
        now.saturating_sub(boot_time.tv_sec as i64),
    )))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn uptime_seconds_impl(span: Span) -> Result<Value, RuntimeError> {
    Ok(error_value(
        "unix-unsupported",
        "unix.uptime_seconds is only implemented on Linux and macOS",
        span,
    ))
}

fn matching_targets<'a>(
    processes: impl Iterator<Item = &'a Value>,
    name: &str,
    self_pid: i64,
) -> Vec<ProcessTarget> {
    processes
        .filter_map(ProcessTarget::from_value)
        .filter(|process| process.pid > 1 && process.pid != self_pid && process.matches_name(name))
        .collect()
}

impl ProcessTarget {
    fn from_value(value: &Value) -> Option<Self> {
        let fields = match value {
            Value::Record(fields) => fields,
            _ => return None,
        };
        Some(Self {
            pid: int_field(fields, "pid")?,
            command: str_field(fields, "command"),
            argv0: str_field(fields, "argv0"),
        })
    }

    fn matches_name(&self, target: &str) -> bool {
        self.command == target
            || basename(&self.argv0) == target
            || (self.command.len() == LINUX_COMM_LIMIT && target.starts_with(&self.command))
    }
}

fn int_field(fields: &crate::runtime::value::RecordMap, name: &str) -> Option<i64> {
    match fields.get(name) {
        Some(Value::Int(value)) => Some(*value),
        _ => None,
    }
}

fn supplementary_groups(span: Span) -> Result<Vec<Value>, RuntimeError> {
    let mut gids = rprocess::getgroups()
        .map_err(|e| RuntimeError::host("unix-id", &io::Error::from(e)).with_span(span))?;
    let primary_raw = rprocess::getgid().as_raw();
    if !gids.iter().any(|g| g.as_raw() == primary_raw) {
        gids.push(rprocess::getgid());
    }
    gids.sort_unstable_by_key(|g| g.as_raw());
    gids.dedup_by_key(|g| g.as_raw());
    gids
        .into_iter()
        .map(|gid| {
            let raw = gid.as_raw();
            Ok(Value::Record(crate::runtime::value::RecordMap::from([
                (Arc::from("gid"), Value::Int(raw as i64)),
                (Arc::from("name"), Value::Str(group_name(raw, span)?.into())),
            ])))
        })
        .collect()
}

// Each lookup owns its storage because identity queries may run concurrently.
fn group_name(gid: libc::gid_t, span: Span) -> Result<String, RuntimeError> {
    let mut buffer = vec![0u8; 16_384];
    loop {
        let mut group: libc::group = unsafe { std::mem::zeroed() };
        let mut result = std::ptr::null_mut();
        let rc = unsafe {
            libc::getgrgid_r(gid, &mut group, buffer.as_mut_ptr().cast(), buffer.len(), &mut result)
        };
        if rc == libc::ERANGE {
            let size = buffer.len().checked_mul(2)
                .ok_or_else(|| RuntimeError::new("unix-id", "group lookup buffer is too large").with_span(span))?;
            buffer.try_reserve_exact(size - buffer.len())
                .map_err(|error| RuntimeError::new("unix-id", error.to_string()).with_span(span))?;
            buffer.resize(size, 0);
            continue;
        }
        if rc == libc::ENOENT {
            return Ok(gid.to_string());
        }
        if rc != 0 {
            return Err(RuntimeError::host("unix-id", &io::Error::from_raw_os_error(rc)).with_span(span));
        }
        if result.is_null() {
            return Ok(gid.to_string());
        }
        return Ok(unsafe { std::ffi::CStr::from_ptr(group.gr_name) }.to_string_lossy().into_owned());
    }
}

pub(crate) fn read_fd(fd: i64, max_bytes: i64, span: Span) -> Result<Value, RuntimeError> {
    match read_fd_native(fd, max_bytes, span) {
        Ok(data) => Ok(Value::ok(Value::Bytes(data))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn write_fd(fd: i64, data: &[u8], span: Span) -> Result<Value, RuntimeError> {
    match write_fd_native(fd, data, span) {
        Ok(written) => Ok(Value::ok(Value::Int(written as i64))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn write_all_fd(fd: i64, data: &[u8], span: Span) -> Result<Value, RuntimeError> {
    match write_all_fd_native(fd, data, span) {
        Ok(()) => Ok(Value::ok(Value::Unit)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

/// Tells the kernel how a byte range of a descriptor will be used. A length of
/// zero means to the end of the file. The call reports the error number
/// posix_fadvise returns, which is ESPIPE for a pipe, and the same for any
/// descriptor that is neither a regular file nor a block device.
pub(crate) fn fadvise(
    fd: i64,
    offset: i64,
    length: i64,
    advice: &str,
    span: Span,
) -> Result<Value, RuntimeError> {
    match fadvise_native(fd, offset, length, advice, span) {
        Ok(()) => Ok(Value::ok(Value::Unit)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn fadvise_native(
    fd: i64,
    offset: i64,
    length: i64,
    advice: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    let kind = "unix-fadvise";
    let fd = raw_fd_arg(fd, kind, span)?;
    let advice = match advice {
        "normal" => rfs::Advice::Normal,
        "sequential" => rfs::Advice::Sequential,
        "random" => rfs::Advice::Random,
        "noreuse" => rfs::Advice::NoReuse,
        "willneed" => rfs::Advice::WillNeed,
        "dontneed" => rfs::Advice::DontNeed,
        other => {
            return Err(RuntimeError::new(
                "invalid-argument",
                format!("advice must be normal, sequential, random, noreuse, willneed or dontneed, found `{other}`"),
            )
            .with_span(span));
        }
    };
    if offset < 0 || length < 0 {
        return Err(RuntimeError::new(kind, "offset and length must be non-negative").with_span(span));
    }
    // The kernel treats a zero length as "to the end of the file", which the
    // optional length spells as `None`.
    let length = std::num::NonZeroU64::new(length as u64);
    let offset = offset as u64;
    // The kernel accepts advice for a character device or socket and does
    // nothing with it; the call reports the unseekable kinds the way it does a
    // pipe, so a caller learns that no cache was affected.
    // SAFETY: the number is only addressed by value; the kernel rejects a
    // descriptor that is not open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let status = rfs::fstat(borrowed)
        .map_err(|error| RuntimeError::host(kind, &io::Error::from(error)).with_span(span))?;
    if !matches!(
        rfs::FileType::from_raw_mode(status.st_mode),
        rfs::FileType::RegularFile | rfs::FileType::BlockDevice
    ) {
        return Err(RuntimeError::host(kind, &io::Error::from(rio::Errno::SPIPE)).with_span(span));
    }
    rfs::fadvise(borrowed, offset, length, advice)
        .map_err(|error| RuntimeError::host(kind, &io::Error::from(error)).with_span(span))
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn fadvise_native(
    _fd: i64,
    _offset: i64,
    _length: i64,
    _advice: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    Err(RuntimeError::host("unix-fadvise", &io::Error::from_raw_os_error(libc::ENOSYS)).with_span(span))
}

pub(crate) fn seek_fd(fd: i64, offset: i64, whence: &str, span: Span) -> Result<Value, RuntimeError> {
    match seek_fd_native(fd, offset, whence, span) {
        Ok(position) => Ok(Value::ok(Value::Int(position))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn read_at_fd(fd: i64, offset: i64, length: i64, span: Span) -> Result<Value, RuntimeError> {
    match read_at_fd_native(fd, offset, length, span) {
        Ok(data) => Ok(Value::ok(Value::Bytes(data))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn write_at_fd(fd: i64, offset: i64, data: &[u8], span: Span) -> Result<Value, RuntimeError> {
    match write_at_fd_native(fd, offset, data, span) {
        Ok(written) => Ok(Value::ok(Value::Int(written as i64))),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn fsync_fd(fd: i64, span: Span) -> Result<Value, RuntimeError> {
    match fsync_fd_native(fd, span) {
        Ok(()) => Ok(Value::ok(Value::Unit)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

pub(crate) fn sync_disk_cache_fd(fd: i64, span: Span) -> Result<Value, RuntimeError> {
    match sync_disk_cache_fd_native(fd, span) {
        Ok(()) => Ok(Value::ok(Value::Unit)),
        Err(error) => Ok(Value::err(Value::Error(Box::new(error)))),
    }
}

fn positioned_offset(offset: i64, kind: &str, span: Span) -> Result<libc::off_t, RuntimeError> {
    if offset < 0 {
        return Err(RuntimeError::new(kind, "offset must be non-negative").with_span(span));
    }
    libc::off_t::try_from(offset).map_err(|_| {
        RuntimeError::host(kind, &io::Error::from_raw_os_error(libc::EOVERFLOW)).with_span(span)
    })
}

fn read_at_fd_native(fd: i64, offset: i64, length: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let kind = "unix-read-at-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    let offset = positioned_offset(offset, kind, span)?;
    let count = usize::try_from(length).ok().filter(|count| *count > 0)
        .ok_or_else(|| RuntimeError::new(kind, "length must be positive").with_span(span))?;
    let mut bounce = if is_direct(fd) {
        Some(
            AlignedBuffer::new(count)
                .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?,
        )
    } else {
        None
    };
    let mut data = Vec::new();
    if bounce.is_none() {
        data.try_reserve_exact(count)
            .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?;
        data.resize(count, 0);
    }
    loop {
        let target: &mut [u8] = match bounce.as_mut() {
            Some(buffer) => buffer.bytes(),
            None => &mut data[..],
        };
        // SAFETY: the descriptor number is only addressed by value and the
        // buffer outlives the call; the kernel rejects a bad descriptor.
        let read = unsafe {
            libc::pread(
                fd,
                target.as_mut_ptr().cast(),
                target.len(),
                offset,
            )
        };
        if read >= 0 {
            let read = read as usize;
            if let Some(buffer) = bounce.as_mut() {
                return Ok(buffer.bytes()[..read].to_vec());
            }
            data.truncate(read);
            return Ok(data);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(RuntimeError::host(kind, &error).with_span(span));
    }
}

fn write_at_fd_native(fd: i64, offset: i64, data: &[u8], span: Span) -> Result<usize, RuntimeError> {
    let kind = "unix-write-at-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    let offset = positioned_offset(offset, kind, span)?;
    let count = data.len().min(isize::MAX as usize);
    let mut bounce = if is_direct(fd) && count > 0 {
        let mut buffer = AlignedBuffer::new(count)
            .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?;
        buffer.bytes().copy_from_slice(&data[..count]);
        Some(buffer)
    } else {
        None
    };
    let source: &[u8] = match bounce.as_mut() {
        Some(buffer) => buffer.bytes(),
        None => &data[..count],
    };
    loop {
        // SAFETY: the descriptor number is only addressed by value and the
        // buffer outlives the call; the kernel rejects a bad descriptor.
        let written = unsafe {
            libc::pwrite(
                fd,
                source.as_ptr().cast(),
                source.len(),
                offset,
            )
        };
        if written >= 0 {
            return Ok(written as usize);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(RuntimeError::host(kind, &error).with_span(span));
    }
}

fn fsync_fd_native(fd: i64, span: Span) -> Result<(), RuntimeError> {
    let kind = "unix-fsync-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    loop {
        // SAFETY: the descriptor number is only addressed by value; the
        // kernel rejects a descriptor that is not open.
        let result = unsafe { libc::fsync(fd) };
        if result == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(RuntimeError::host(kind, &error).with_span(span));
    }
}

fn sync_disk_cache_fd_native(fd: i64, span: Span) -> Result<(), RuntimeError> {
    let kind = "unix-sync-disk-cache-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    #[cfg(target_os = "macos")]
    let request: libc::c_ulong = 0x20006416;
    #[cfg(target_os = "linux")]
    let request: libc::c_int = 0x1261;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = fd;
        return Err(RuntimeError::host(
            kind,
            &io::Error::from_raw_os_error(libc::ENOSYS),
        )
        .with_span(span));
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    loop {
        // SAFETY: DKIOCSYNCHRONIZECACHE (macOS) and BLKFLSBUF (Linux) take
        // no argument; the descriptor stays open for the call.
        let result = unsafe { libc::ioctl(fd, request) };
        if result == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(RuntimeError::host(kind, &error).with_span(span));
    }
}

/// Exposes runtime CPU feature detection to scripts that report SIMD policy.
pub(crate) fn cpu_features() -> Value {
    let mut features = Vec::new();
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if !cfg!(target_os = "android") {
        if std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("avx512bw")
        {
            features.push(Value::Str("avx512".into()));
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            features.push(Value::Str("avx2".into()));
        }
        if std::arch::is_x86_feature_detected!("avx") {
            features.push(Value::Str("avx".into()));
        }
        if std::arch::is_x86_feature_detected!("vpclmulqdq") {
            features.push(Value::Str("vpclmulqdq".into()));
        }
        if std::arch::is_x86_feature_detected!("pclmulqdq") {
            features.push(Value::Str("pclmul".into()));
        }
        if std::arch::is_x86_feature_detected!("sse2") {
            features.push(Value::Str("sse2".into()));
        }
    }
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    if !cfg!(target_os = "android") && std::arch::is_aarch64_feature_detected!("asimd") {
        features.push(Value::Str("asimd".into()));
        features.push(Value::Str("vmull".into()));
    }
    Value::List(features)
}

// O_DIRECT transfers must start at an aligned address, which the allocator
// does not promise for script bytes, so a direct descriptor moves its data
// through a page-aligned bounce buffer.
const DIRECT_ALIGNMENT: usize = 4096;

#[cfg(any(target_os = "linux", target_os = "android"))]
fn is_direct(fd: libc::c_int) -> bool {
    // SAFETY: the number is only addressed by value; the kernel rejects a
    // descriptor that is not open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    rfs::fcntl_getfl(borrowed).is_ok_and(|flags| flags.contains(rfs::OFlags::DIRECT))
}

#[cfg(target_os = "macos")]
static DIRECT_FDS: std::sync::Mutex<std::collections::BTreeSet<libc::c_int>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

#[cfg(not(target_os = "macos"))]
pub(crate) fn mark_direct_fd(_fd: libc::c_int) {}

#[cfg(not(target_os = "macos"))]
pub(crate) fn clear_direct_fd(_fd: libc::c_int) {}

#[cfg(target_os = "macos")]
pub(crate) fn mark_direct_fd(fd: libc::c_int) {
    if let Ok(mut set) = DIRECT_FDS.lock() {
        set.insert(fd);
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn clear_direct_fd(fd: libc::c_int) {
    if let Ok(mut set) = DIRECT_FDS.lock() {
        set.remove(&fd);
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn is_direct(fd: libc::c_int) -> bool {
    DIRECT_FDS.lock().map(|set| set.contains(&fd)).unwrap_or(false)
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
fn is_direct(_fd: libc::c_int) -> bool {
    false
}

struct AlignedBuffer {
    backing: Vec<u8>,
    start: usize,
    len: usize,
}

impl AlignedBuffer {
    fn new(len: usize) -> Result<Self, std::collections::TryReserveError> {
        let mut backing = Vec::new();
        backing.try_reserve_exact(len + DIRECT_ALIGNMENT)?;
        backing.resize(len + DIRECT_ALIGNMENT, 0);
        let start = backing.as_ptr().align_offset(DIRECT_ALIGNMENT);
        Ok(Self { backing, start, len })
    }

    fn bytes(&mut self) -> &mut [u8] {
        &mut self.backing[self.start..self.start + self.len]
    }
}

// A single descriptor write exposes short writes to the caller instead of
// hiding stream progress behind a buffer or retry loop.
fn write_fd_native(fd: i64, data: &[u8], span: Span) -> Result<usize, RuntimeError> {
    let kind = "unix-write-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    let count = data.len().min(isize::MAX as usize);
    let mut bounce = if is_direct(fd) && count > 0 {
        let mut buffer = AlignedBuffer::new(count)
            .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?;
        buffer.bytes().copy_from_slice(&data[..count]);
        Some(buffer)
    } else {
        None
    };
    let source: &[u8] = match bounce.as_mut() {
        Some(buffer) => buffer.bytes(),
        None => &data[..count],
    };
    // SAFETY: the number is only addressed by value; the kernel rejects a
    // descriptor that is not open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    loop {
        match rio::write(borrowed, source) {
            Ok(written) => return Ok(written),
            Err(rio::Errno::INTR) => continue,
            Err(error) => {
                return Err(RuntimeError::host(kind, &io::Error::from(error)).with_span(span));
            }
        }
    }
}

/// The writer whose turn it is for each descriptor number.
static WRITERS: std::sync::Mutex<std::collections::BTreeMap<i64, std::sync::Arc<std::sync::Mutex<()>>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn write_all_fd_native(fd: i64, mut data: &[u8], span: Span) -> Result<(), RuntimeError> {
    let kind = "unix-write-all-fd";
    let raw = raw_fd_arg(fd, kind, span)?;
    let turn = std::sync::Arc::clone(
        WRITERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(fd).or_default(),
    );
    let _turn = turn.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    while !data.is_empty() {
        match write_fd_native(fd, data, span) {
            Ok(0) => return Err(RuntimeError::new(kind, "the descriptor accepted no bytes").with_span(span)),
            Ok(written) => data = &data[written..],
            Err(error) if error.errno() == Some(i64::from(libc::EAGAIN)) => {
                // SAFETY: the number is only addressed by value.
                let borrowed = unsafe { BorrowedFd::borrow_raw(raw) };
                let mut ready = [rustix::event::PollFd::from_borrowed_fd(borrowed, rustix::event::PollFlags::OUT)];
                match rustix::event::poll(&mut ready, None) {
                    Ok(_) | Err(rio::Errno::INTR) => {}
                    Err(error) => return Err(RuntimeError::host(kind, &io::Error::from(error)).with_span(span)),
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn seek_fd_native(fd: i64, offset: i64, whence: &str, span: Span) -> Result<i64, RuntimeError> {
    let kind = "unix-seek-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    let from = match whence {
        "start" if offset < 0 => {
            return Err(RuntimeError::new(kind, "offset must be non-negative").with_span(span));
        }
        "start" => rfs::SeekFrom::Start(offset as u64),
        "current" => rfs::SeekFrom::Current(offset),
        "end" => rfs::SeekFrom::End(offset),
        _ => return Err(RuntimeError::new(kind, "whence must be start, current, or end").with_span(span)),
    };
    // SAFETY: the number is only addressed by value; the kernel rejects a
    // descriptor that is not open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    loop {
        match rfs::seek(borrowed, from) {
            Ok(position) => return i64::try_from(position).map_err(|_| {
                RuntimeError::host(kind, &io::Error::from_raw_os_error(libc::EOVERFLOW)).with_span(span)
            }),
            Err(rio::Errno::INTR) => continue,
            Err(error) => {
                return Err(RuntimeError::host(kind, &io::Error::from(error)).with_span(span));
            }
        }
    }
}

// One descriptor read preserves short reads and leaves subsequent bytes for
// the next reader, including child processes that inherit this descriptor.
fn read_fd_native(fd: i64, max_bytes: i64, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let kind = "unix-read-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    let count = usize::try_from(max_bytes).ok().filter(|count| *count > 0)
        .ok_or_else(|| RuntimeError::new(kind, "max_bytes must be positive").with_span(span))?;
    let mut bounce = if is_direct(fd) {
        Some(
            AlignedBuffer::new(count)
                .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?,
        )
    } else {
        None
    };
    let mut data = Vec::new();
    if bounce.is_none() {
        data.try_reserve_exact(count)
            .map_err(|error| RuntimeError::new(kind, error.to_string()).with_span(span))?;
        data.resize(count, 0);
    }
    // SAFETY: the number is only addressed by value; the kernel rejects a
    // descriptor that is not open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    loop {
        let target: &mut [u8] = match bounce.as_mut() {
            Some(buffer) => buffer.bytes(),
            None => &mut data[..],
        };
        match rio::read(borrowed, target) {
            Ok(read) => {
                if let Some(buffer) = bounce.as_mut() {
                    return Ok(buffer.bytes()[..read].to_vec());
                }
                data.truncate(read);
                return Ok(data);
            }
            Err(rio::Errno::INTR) => continue,
            Err(error) => {
                return Err(RuntimeError::host(kind, &io::Error::from(error)).with_span(span));
            }
        }
    }
}

pub(crate) fn poll_fd_interest(
    fd: i64,
    events: &[String],
    timeout_ms: i64,
    span: Span,
) -> Result<(poll::PollInterest, Option<Instant>), RuntimeError> {
    let kind = "unix-poll-fd";
    let fd = raw_fd_arg(fd, kind, span)?;
    if timeout_ms < -1 {
        return Err(RuntimeError::new(kind, "timeout_ms must be -1 or non-negative").with_span(span));
    }
    let mut requested = Vec::with_capacity(events.len());
    for event in events {
        requested.push(match event.as_str() {
            "readable" => poll::Request::Readable,
            "writable" => poll::Request::Writable,
            _ => return Err(RuntimeError::new(kind,
                format!("unknown requested event {event}; expected readable or writable")).with_span(span)),
        });
    }
    let deadline = if timeout_ms == -1 {
        None
    } else {
        Some(Instant::now().checked_add(Duration::from_millis(timeout_ms as u64))
            .ok_or_else(|| RuntimeError::new(kind, "timeout_ms is too large").with_span(span))?)
    };
    Ok((poll::PollInterest::new(fd, &requested), deadline))
}

fn raw_fd_arg(fd: i64, kind: &str, span: Span) -> Result<libc::c_int, RuntimeError> {
    if (0..=libc::c_int::MAX as i64).contains(&fd) {
        crate::startup_stdio::check(fd as libc::c_int)
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
        Ok(fd as libc::c_int)
    } else {
        Err(RuntimeError::new(kind, "fd must be non-negative").with_span(span))
    }
}

/// The line discipline (`c_line`), which only Linux-like hosts carry.
fn line_discipline(attrs: &termios::Termios) -> i64 {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    return i64::from(attrs.line_discipline);
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = attrs;
        0
    }
}

fn tty_attrs_record(attrs: &termios::Termios) -> Value {
    // SpecialCodes wraps [u8; NCCS] with layout verified by rustix's own static checks.
    let nccs = std::mem::size_of_val(&attrs.special_codes);
    let control_chars: Vec<Value> =
        unsafe { std::slice::from_raw_parts(&attrs.special_codes as *const _ as *const u8, nccs) }
            .iter()
            .map(|&b| Value::Int(b as i64))
            .collect();
    Value::Record(crate::runtime::value::RecordMap::from([
        (
            Arc::from("iflag"),
            Value::Int(attrs.input_modes.bits() as i64),
        ),
        (
            Arc::from("oflag"),
            Value::Int(attrs.output_modes.bits() as i64),
        ),
        (
            Arc::from("cflag"),
            Value::Int(attrs.control_modes.bits() as i64),
        ),
        (
            Arc::from("lflag"),
            Value::Int(attrs.local_modes.bits() as i64),
        ),
        (Arc::from("line"), Value::Int(line_discipline(attrs))),
        (Arc::from("ispeed"), Value::Int(attrs.input_speed() as i64)),
        (Arc::from("ospeed"), Value::Int(attrs.output_speed() as i64)),
        (
            Arc::from("echo"),
            Value::Bool(attrs.local_modes.contains(termios::LocalModes::ECHO)),
        ),
        (
            Arc::from("raw"),
            Value::Bool(
                !attrs.local_modes.intersects(
                    termios::LocalModes::ICANON
                        | termios::LocalModes::ECHO
                        | termios::LocalModes::ISIG,
                ) && !attrs
                    .input_modes
                    .intersects(termios::InputModes::ICRNL | termios::InputModes::IXON),
            ),
        ),
        (
            Arc::from("crnl"),
            Value::Bool(attrs.input_modes.contains(termios::InputModes::ICRNL)),
        ),
        (Arc::from("control_chars"), Value::List(control_chars)),
    ]))
}

fn record_uint(
    record: &crate::runtime::value::RecordMap,
    name: &str,
    kind: &'static str,
    span: Span,
) -> Result<u64, RuntimeError> {
    match record.get(name) {
        Some(Value::Int(value)) if *value >= 0 => Ok(*value as u64),
        Some(Value::Int(_)) => {
            Err(RuntimeError::new(kind, format!("{name} cannot be negative")).with_span(span))
        }
        Some(value) => Err(RuntimeError::new(
            "type-error",
            format!("{name} expected Int, found {}", value.type_name()),
        )
        .with_span(span)),
        None => Err(RuntimeError::new(kind, format!("missing `{name}` field")).with_span(span)),
    }
}

fn str_field(fields: &crate::runtime::value::RecordMap, name: &str) -> String {
    match fields.get(name) {
        Some(Value::Str(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn basename(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

fn cstring_path(path: &Path, kind: &str, span: Span) -> Result<CString, RuntimeError> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|_| RuntimeError::new(kind, "path contains NUL").with_span(span))
}

fn ok_unit() -> Value {
    Value::ok(Value::Unit)
}

fn io_error(kind: &str, error: io::Error, span: Span) -> Value {
    Value::err(Value::Error(Box::new(
        RuntimeError::host(kind, &error).with_span(span),
    )))
}

fn error_value(kind: &str, message: impl Into<String>, span: Span) -> Value {
    Value::err(Value::Error(Box::new(
        RuntimeError::new(kind, message.into()).with_span(span),
    )))
}

#[cfg(test)]
mod tests {
    use super::{Arc, Value, matching_targets, tty_path_for};
    #[cfg(target_os = "macos")]
    use super::{
        spawn_logged_process_group_native, spawn_process_group_native,
        spawn_with_tty_native,
    };
    use crate::runtime::process::ProcessInvocation;
    #[cfg(target_os = "macos")]
    use crate::source::{SourceId, Span};
    use std::collections::BTreeMap;
    #[cfg(target_os = "macos")]
    use std::os::fd::AsRawFd;
    use std::path::PathBuf;

    fn process(pid: i64, command: &str, argv0: &str) -> Value {
        Value::Record(crate::runtime::value::RecordMap::from([
            (Arc::from("pid"), Value::Int(pid)),
            (Arc::from("command"), Value::Str(command.into())),
            (Arc::from("argv0"), Value::Str(argv0.into())),
        ]))
    }

    #[test]
    fn matches_exact_process_name_and_argv0_basename() {
        let records = [
            process(10, "match-killall-target", "./match-killall-target"),
            process(11, "helper", "/usr/bin/helper"),
        ];

        let matches = matching_targets(records.iter(), "match-killall-target", 99);

        assert_eq!(
            matches.iter().map(|item| item.pid).collect::<Vec<_>>(),
            [10]
        );
    }

    #[test]
    fn does_not_match_later_shell_argv_tokens() {
        let records = [process(10, "sh", "sh")];

        let matches = matching_targets(records.iter(), "wrapper-killall-target", 99);

        assert!(matches.is_empty());
    }

    #[test]
    fn matches_linux_comm_truncation_only_as_prefix() {
        let records = [
            process(10, "match-killall-t", "sh"),
            process(11, "worker-killall-", "sh"),
        ];

        let matches = matching_targets(records.iter(), "match-killall-target", 99);

        assert_eq!(
            matches.iter().map(|item| item.pid).collect::<Vec<_>>(),
            [10]
        );
    }

    #[test]
    fn skips_self_and_pid1() {
        let records = [
            process(1, "target", "target"),
            process(10, "target", "target"),
            process(11, "target", "target"),
        ];

        let matches = matching_targets(records.iter(), "target", 10);

        assert_eq!(
            matches.iter().map(|item| item.pid).collect::<Vec<_>>(),
            [11]
        );
    }

    fn tty_invocation(variable: &[u8], directory: &str) -> ProcessInvocation {
        ProcessInvocation {
            target: Vec::new(),
            argv0: Vec::new(),
            argv: Vec::new(),
            cwd: PathBuf::from("/"),
            env: BTreeMap::from([(variable.to_vec(), directory.as_bytes().to_vec())]),
            env_overlay: BTreeMap::new(),
            redirections: Vec::new(),
            timeout: None,
            cpu_max: None,
            child_umask: None,
            address_space: None,
            cgroup: None, credentials: None,
            accepted_exit_codes: None,
            namespaces: None,
            confinement: None,
            rooted_executable: None,
        }
    }

    #[test]
    fn tty_directory_override_is_a_native_test_seam() {
        let xsh = tty_invocation(b"XSH_UNIX_TTY_DIR", "/fixture/tty");
        assert_eq!(
            tty_path_for("tty-test", &xsh, false),
            PathBuf::from("/dev/tty-test")
        );
        assert_eq!(
            tty_path_for("tty-test", &xsh, true),
            PathBuf::from("/fixture/tty/tty-test")
        );
        assert_eq!(
            tty_path_for("/absolute/tty", &xsh, false),
            PathBuf::from("/absolute/tty")
        );

        let seed = tty_invocation(b"SEED_INIT_TTY_DIR", "/fixture/seed");
        assert_eq!(
            tty_path_for("tty-test", &seed, false),
            PathBuf::from("/dev/tty-test")
        );
        assert_eq!(
            tty_path_for("tty-test", &seed, true),
            PathBuf::from("/fixture/seed/tty-test")
        );
    }

    #[cfg(target_os = "macos")]
    fn invocation_with_script(script: &str) -> ProcessInvocation {
        ProcessInvocation {
            target: b"/bin/sh".to_vec(),
            argv0: b"sh".to_vec(),
            argv: vec![b"-c".to_vec(), script.as_bytes().to_vec()],
            cwd: std::env::current_dir().unwrap(),
            env: BTreeMap::new(),
            env_overlay: BTreeMap::new(),
            redirections: Vec::new(),
            timeout: None,
            cpu_max: None,
            child_umask: None,
            address_space: None,
            cgroup: None, credentials: None,
            accepted_exit_codes: None,
            namespaces: None,
            confinement: None,
            rooted_executable: None,
        }
    }

    #[cfg(target_os = "macos")]
    fn unlisted_descriptor() -> (rustix::fd::OwnedFd, i32) {
        let descriptor = rustix::net::socket(
            rustix::net::AddressFamily::INET,
            rustix::net::SocketType::STREAM,
            Some(rustix::net::ipproto::TCP),
        )
        .unwrap();
        rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::empty()).unwrap();
        let raw = descriptor.as_raw_fd();
        (descriptor, raw)
    }

    #[cfg(target_os = "macos")]
    fn wait_exit(pid: i64) -> Option<i32> {
        let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
        let (_, status) = rustix::process::waitpid(Some(pid), rustix::process::WaitOptions::empty())
            .unwrap()
            .unwrap();
        status.exit_status()
    }

    #[cfg(target_os = "macos")]
    fn descriptor_check_script(raw: i32) -> String {
        format!("if test -e /dev/fd/{raw}; then exit 7; else exit 0; fi")
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_process_group_spawn_closes_unlisted_descriptors() {
        let (_descriptor, raw) = unlisted_descriptor();
        let span = Span::new(SourceId::new(0), 0, 0);
        let child = spawn_process_group_native(
            &invocation_with_script(&descriptor_check_script(raw)),
            false,
            false,
            span,
        )
        .unwrap();
        assert_eq!(wait_exit(child.pid), Some(0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_with_tty_spawn_closes_unlisted_descriptors() {
        let (_descriptor, raw) = unlisted_descriptor();
        let directory = tempfile::tempdir().unwrap();
        let tty = directory.path().join("tty-test");
        std::fs::write(&tty, "").unwrap();
        let span = Span::new(SourceId::new(0), 0, 0);
        let child = spawn_with_tty_native(
            &invocation_with_script(&descriptor_check_script(raw)),
            tty.to_str().unwrap(),
            span,
        )
        .unwrap();
        assert_eq!(wait_exit(child.pid), Some(0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_logged_process_group_spawn_closes_unlisted_descriptors() {
        let (_descriptor, raw) = unlisted_descriptor();
        let span = Span::new(SourceId::new(0), 0, 0);
        let child = spawn_logged_process_group_native(
            &invocation_with_script(&descriptor_check_script(raw)),
            &invocation_with_script("cat >/dev/null"),
            span,
        )
        .unwrap();
        assert_eq!(wait_exit(child.pid), Some(0));
        assert_eq!(wait_exit(child.log_pid), Some(0));
    }
}
