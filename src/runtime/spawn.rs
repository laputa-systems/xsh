use crate::runtime::process::{ChildUsage, timeval_ns};
use rustix::{fs as rfs, process as rprocess, stdio as rstdio, termios};
use rustix::process::{Pid, Signal, WaitOptions};
use std::collections::BTreeSet;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{ChildStderr, ChildStdin, ChildStdout, ExitStatus, Stdio};

/// Linux refuses to exec a file that any process holds open for writing. A
/// thread that forks while another thread writes the target hands the writable
/// descriptor to its child until that child execs, so exec of a file written a
/// moment earlier can fail with ETXTBSY after its writer closed it. The
/// condition clears within milliseconds, so retry for a bounded time.
fn retry_busy_executable<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const RETRIES: u32 = 20;
    let mut delay = std::time::Duration::from_millis(1);
    for _ in 0..RETRIES {
        match attempt() {
            Err(error) if error.raw_os_error() == Some(libc::ETXTBSY) => {
                std::thread::sleep(delay);
                delay = (delay * 2).min(std::time::Duration::from_millis(50));
            }
            result => return result,
        }
    }
    attempt()
}

pub(crate) enum ChildStdio {
    Inherit,
    Null,
    Piped,
    Fd(OwnedFd),
}

impl From<OwnedFd> for ChildStdio {
    fn from(fd: OwnedFd) -> Self {
        Self::Fd(fd)
    }
}

impl From<ChildStdout> for ChildStdio {
    fn from(stdout: ChildStdout) -> Self {
        Self::Fd(stdout.into())
    }
}

impl From<io::PipeWriter> for ChildStdio {
    fn from(writer: io::PipeWriter) -> Self {
        Self::Fd(writer.into())
    }
}

impl From<ChildStdio> for Stdio {
    fn from(stdio: ChildStdio) -> Self {
        match stdio {
            ChildStdio::Inherit => Stdio::inherit(),
            ChildStdio::Null => Stdio::null(),
            ChildStdio::Piped => Stdio::piped(),
            ChildStdio::Fd(fd) => Stdio::from(fd),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SignalReset {
    pub signals: &'static [libc::c_int],
    pub sigpipe_ignored: bool,
}

type ChildHook = Box<dyn FnMut() -> io::Result<()> + Send + Sync + 'static>;

pub(crate) enum PlannedFd {
    Raw(i32),
    Owned(OwnedFd),
}

impl PlannedFd {
    #[cfg(target_os = "macos")]
    fn raw_fd(&self) -> i32 {
        match self {
            Self::Raw(fd) => *fd,
            Self::Owned(fd) => fd.as_raw_fd(),
        }
    }

    fn borrowed(&self) -> io::Result<std::os::fd::BorrowedFd<'_>> {
        match self {
            Self::Owned(fd) => Ok(fd.as_fd()),
            Self::Raw(fd) => {
                if *fd < 0 {
                    return Err(io::Error::from_raw_os_error(libc::EBADF));
                }
                // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
                if unsafe { libc::fcntl(*fd, libc::F_GETFD) } < 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: F_GETFD established that the descriptor is open, and the
                // command plan outlives the child hook that uses this borrow.
                Ok(unsafe { std::os::fd::BorrowedFd::borrow_raw(*fd) })
            }
        }
    }
}

pub(crate) enum SpawnAction {
    Close(i32),
    Dup2 { source: PlannedFd, target: i32 },
    Inherit(PlannedFd),
    IgnoreHup,
    NewSession,
    ControllingTty(CString),
    Umask(rfs::Mode),
    /// Marks every descriptor above standard error close-on-exec.
    #[cfg(target_os = "linux")]
    CloseOnExec,
}

impl SpawnAction {
    fn into_hook(self) -> ChildHook {
        match self {
            Self::Close(fd) => Box::new(move || {
                // SAFETY: close is async-signal-safe and addresses only the child's descriptor.
                match unsafe { rustix::io::try_close(fd) } {
                    Ok(()) | Err(rustix::io::Errno::BADF) => Ok(()),
                    Err(error) => Err(io::Error::from(error)),
                }
            }),
            Self::Dup2 { source, target } => Box::new(move || {
                let source = source.borrowed()?;
                duplicate_child_stdio(source, target)
            }),
            Self::Inherit(fd) => Box::new(move || {
                let fd = fd.borrowed()?;
                let flags = rustix::io::fcntl_getfd(fd)?;
                rustix::io::fcntl_setfd(fd, flags & !rustix::io::FdFlags::CLOEXEC)?;
                Ok(())
            }),
            Self::IgnoreHup => Box::new(|| {
                // SAFETY: signal is async-signal-safe.
                unsafe {
                    libc::signal(libc::SIGHUP, libc::SIG_IGN);
                }
                Ok(())
            }),
            Self::NewSession => Box::new(|| rprocess::setsid().map(drop).map_err(io::Error::from)),
            Self::ControllingTty(tty) => Box::new(move || configure_controlling_tty(&tty)),
            Self::Umask(mode) => Box::new(move || {
                rprocess::umask(mode);
                Ok(())
            }),
            #[cfg(target_os = "linux")]
            Self::CloseOnExec => Box::new(|| {
                // SAFETY: a raw system call that changes only the child's descriptor flags.
                let marked = unsafe {
                    libc::syscall(libc::SYS_close_range, 3 as libc::c_uint, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC)
                };
                if marked == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
            }),
        }
    }
}

#[derive(Default)]
pub(crate) struct SpawnPlan {
    actions: Vec<SpawnAction>,
    closed: BTreeSet<i32>,
}

impl SpawnPlan {
    fn push(&mut self, action: SpawnAction) {
        match &action {
            SpawnAction::Close(fd) => {
                if !self.closed.insert(*fd) {
                    return;
                }
            }
            SpawnAction::Dup2 { target, .. } => {
                self.closed.remove(target);
            }
            SpawnAction::Inherit(_)
            | SpawnAction::IgnoreHup
            | SpawnAction::NewSession
            | SpawnAction::ControllingTty(_)
            | SpawnAction::Umask(_) => {}
            #[cfg(target_os = "linux")]
            SpawnAction::CloseOnExec => {}
        }
        self.actions.push(action);
    }

    #[cfg(not(target_os = "macos"))]
    fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    #[cfg(target_os = "macos")]
    fn has_ignore_hup(&self) -> bool {
        self.actions.iter().any(|action| matches!(action, SpawnAction::IgnoreHup))
    }

    #[cfg(target_os = "macos")]
    fn has_new_session(&self) -> bool {
        self.actions.iter().any(|action| matches!(action, SpawnAction::NewSession))
    }

    #[cfg(target_os = "macos")]
    fn has_controlling_tty(&self) -> bool {
        self.actions.iter().any(|action| matches!(action, SpawnAction::ControllingTty(_)))
    }

    #[cfg(target_os = "macos")]
    fn controlling_tty(&self) -> Option<&CString> {
        self.actions.iter().find_map(|action| match action {
            SpawnAction::ControllingTty(tty) => Some(tty),
            _ => None,
        })
    }

    #[cfg(target_os = "macos")]
    fn umask(&self) -> Option<rfs::Mode> {
        self.actions.iter().rev().find_map(|action| match action {
            SpawnAction::Umask(mode) => Some(*mode),
            _ => None,
        })
    }

    #[cfg(target_os = "macos")]
    fn referenced_fds(&self, fds: &mut BTreeSet<i32>) {
        for action in &self.actions {
            match action {
                SpawnAction::Close(fd) => { fds.insert(*fd); }
                SpawnAction::Dup2 { source, target } => {
                    fds.insert(source.raw_fd());
                    fds.insert(*target);
                }
                SpawnAction::Inherit(fd) => { fds.insert(fd.raw_fd()); }
                SpawnAction::IgnoreHup
                | SpawnAction::NewSession
                | SpawnAction::ControllingTty(_)
                | SpawnAction::Umask(_) => {}
            }
        }
    }

    fn into_hooks(self) -> Vec<ChildHook> {
        self.actions.into_iter().map(SpawnAction::into_hook).collect()
    }

    #[cfg(any(target_os = "macos", test))]
    fn actions(&self) -> &[SpawnAction] {
        &self.actions
    }
}

fn duplicate_child_stdio(source: std::os::fd::BorrowedFd<'_>, target: i32) -> io::Result<()> {
    rustix::io::fcntl_getfd(source)?;
    match target {
        libc::STDIN_FILENO => rustix::stdio::dup2_stdin(source)?,
        libc::STDOUT_FILENO => rustix::stdio::dup2_stdout(source)?,
        libc::STDERR_FILENO => rustix::stdio::dup2_stderr(source)?,
        _ => return Err(io::Error::from_raw_os_error(libc::EINVAL)),
    }
    Ok(())
}

pub(crate) struct Command {
    program: OsString,
    arg0: Option<OsString>,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    env: Vec<(OsString, OsString)>,
    stdio: [Option<ChildStdio>; 3],
    group: Option<libc::pid_t>,
    reset: Option<SignalReset>,
    signal_mask: Option<Vec<libc::c_int>>,
    plan: SpawnPlan,
    hooks: Vec<ChildHook>,
}

impl Command {
    /// The environment starts empty: only variables added with `env` reach the child.
    pub(crate) fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            program: program.as_ref().to_owned(),
            arg0: None,
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            stdio: [None, None, None],
            group: None,
            reset: None,
            signal_mask: None,
            plan: SpawnPlan::default(),
            hooks: Vec::new(),
        }
    }

    pub(crate) fn arg0(&mut self, arg0: impl AsRef<OsStr>) -> &mut Self {
        self.arg0 = Some(arg0.as_ref().to_owned());
        self
    }

    pub(crate) fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args.extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));
        self
    }

    pub(crate) fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        self.cwd = Some(dir.as_ref().to_owned());
        self
    }

    pub(crate) fn env(&mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        let name = name.as_ref();
        let value = value.as_ref().to_owned();
        match self.env.iter_mut().find(|(existing, _)| existing == name) {
            Some(entry) => entry.1 = value,
            None => self.env.push((name.to_owned(), value)),
        }
        self
    }

    pub(crate) fn stdin(&mut self, stdio: impl Into<ChildStdio>) -> &mut Self {
        self.stdio[0] = Some(stdio.into());
        self
    }

    pub(crate) fn stdout(&mut self, stdio: impl Into<ChildStdio>) -> &mut Self {
        self.stdio[1] = Some(stdio.into());
        self
    }

    pub(crate) fn stderr(&mut self, stdio: impl Into<ChildStdio>) -> &mut Self {
        self.stdio[2] = Some(stdio.into());
        self
    }

    pub(crate) fn process_group(&mut self, pgid: libc::pid_t) -> &mut Self {
        self.group = Some(pgid);
        self
    }

    /// Starts the child with `reset.signals` at their default action even
    /// when this process ignores them, and SIGPIPE as the script sees it.
    pub(crate) fn reset_signals(&mut self, reset: SignalReset) -> &mut Self {
        self.reset = Some(reset);
        self
    }

    /// Starts the child with exactly `signals` blocked instead of the default mask.
    pub(crate) fn signal_mask(&mut self, signals: &[libc::c_int]) -> &mut Self {
        self.signal_mask = Some(signals.to_vec());
        self
    }

    pub(crate) fn close_fd(&mut self, fd: i32) -> &mut Self {
        self.plan.push(SpawnAction::Close(fd));
        self
    }

    pub(crate) fn dup_fd(&mut self, source: i32, target: i32) -> &mut Self {
        self.plan.push(SpawnAction::Dup2 { source: PlannedFd::Raw(source), target });
        self
    }

    pub(crate) fn dup_owned_fd(&mut self, source: OwnedFd, target: i32) -> &mut Self {
        if source.as_raw_fd() == target {
            self.plan.push(SpawnAction::Inherit(PlannedFd::Owned(source)));
        } else {
            self.plan.push(SpawnAction::Dup2 { source: PlannedFd::Owned(source), target });
        }
        self
    }

    pub(crate) fn inherit_fd(&mut self, fd: i32) -> &mut Self {
        self.plan.push(SpawnAction::Inherit(PlannedFd::Raw(fd)));
        self
    }

    pub(crate) fn controlling_tty(&mut self, tty: CString) -> &mut Self {
        self.plan.push(SpawnAction::ControllingTty(tty));
        self
    }

    pub(crate) fn ignore_hup(&mut self) -> &mut Self {
        self.plan.push(SpawnAction::IgnoreHup);
        self
    }

    pub(crate) fn new_session(&mut self) -> &mut Self {
        self.plan.push(SpawnAction::NewSession);
        self
    }

    /// Runs `hook` in the child before the exec, which makes the spawn fork.
    ///
    /// # Safety
    /// The hook runs between fork and exec of a multi-threaded process, so it
    /// may call only async-signal-safe functions and must not allocate.
    #[cfg(target_os = "linux")]
    pub(crate) unsafe fn pre_exec(
        &mut self,
        hook: impl FnMut() -> io::Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.hooks.push(Box::new(hook));
        self
    }

    /// Starts the child with `mask` as its file creation mask; this process keeps its own.
    pub(crate) fn child_umask(&mut self, mask: u16) -> &mut Self {
        self.plan.push(SpawnAction::Umask(rfs::Mode::from_raw_mode(mask as rfs::RawMode)));
        self
    }

    /// Keeps every descriptor above standard error from the program, except those passed with `inherit_fd`.
    #[cfg(target_os = "linux")]
    pub(crate) fn close_undeclared_fds(&mut self) {
        self.plan.actions.insert(0, SpawnAction::CloseOnExec);
    }

    /// Starts the child inside the cgroup at `path`.
    pub(crate) fn cgroup(&mut self, path: &std::path::Path) -> io::Result<()> {
        self.hooks.push(Box::new(crate::runtime::cgroup::join_hook(path)?));
        Ok(())
    }

    /// Starts the child as `credentials`; hooks added later run with them.
    pub(crate) fn credentials(&mut self, credentials: &crate::runtime::credentials::Credentials) -> io::Result<()> {
        self.hooks.push(Box::new(crate::runtime::credentials::child_hook(credentials)?));
        Ok(())
    }

    /// Lowers both `RLIMIT_AS` bounds in the child, never above its inherited hard bound.
    #[cfg(target_os = "linux")]
    pub(crate) fn child_address_space(&mut self, bytes: u64) {
        // SAFETY: getrlimit and setrlimit are async-signal-safe and change only this child.
        unsafe {
            self.pre_exec(move || {
                let inherited = rprocess::getrlimit(rprocess::Resource::As);
                let bound = Some(inherited.maximum.map_or(bytes, |maximum| maximum.min(bytes)));
                rprocess::setrlimit(rprocess::Resource::As, rprocess::Rlimit { current: bound, maximum: bound })
                    .map_err(io::Error::from)
            });
        }
    }

    pub(crate) fn spawns_directly(&self) -> bool {
        if !direct::SUPPORTED
            || !self.hooks.is_empty()
            || !Path::new(&self.program).is_absolute()
            || !direct::standard_descriptors_open()
        {
            return false;
        }
        #[cfg(target_os = "macos")]
        { true }
        #[cfg(not(target_os = "macos"))]
        { self.reset.is_some() && self.plan.is_empty() }
    }

    pub(crate) fn spawn(self) -> io::Result<Child> {
        if self.spawns_directly() {
            return direct::spawn(self);
        }
        #[cfg(target_os = "macos")]
        { return direct::spawn_residual(self); }
        #[cfg(not(target_os = "macos"))]
        { self.spawn_standard() }
    }

    #[cfg(not(target_os = "macos"))]
    fn spawn_standard(self) -> io::Result<Child> {
        let Command { program, arg0, args, cwd, env, stdio, group, reset, signal_mask, plan, hooks } = self;
        let mut command = std::process::Command::new(&program);
        if let Some(arg0) = &arg0 {
            command.arg0(arg0);
        }
        command.args(&args);
        if let Some(cwd) = &cwd {
            command.current_dir(cwd);
        }
        command.env_clear();
        command.envs(env.iter().map(|(name, value)| (name, value)));
        let [stdin, stdout, stderr] = stdio;
        if let Some(stdio) = stdin {
            command.stdin(Stdio::from(stdio));
        }
        if let Some(stdio) = stdout {
            command.stdout(Stdio::from(stdio));
        }
        if let Some(stdio) = stderr {
            command.stderr(Stdio::from(stdio));
        }
        if let Some(pgid) = group {
            command.process_group(pgid);
        }
        if let Some(reset) = reset {
            // SAFETY: signal is async-signal-safe and the closure allocates nothing.
            unsafe {
                command.pre_exec(move || {
                    reset_signal_dispositions(reset);
                    Ok(())
                });
            }
        }
        if let Some(signals) = signal_mask {
            let set = signal_set(&signals);
            // SAFETY: pthread_sigmask is async-signal-safe and set lives in the closure.
            unsafe {
                command.pre_exec(move || {
                    let error = libc::pthread_sigmask(
                        libc::SIG_SETMASK,
                        &set,
                        std::ptr::null_mut(),
                    );
                    if error == 0 {
                        Ok(())
                    } else {
                        Err(io::Error::from_raw_os_error(error))
                    }
                });
            }
        }
        for hook in plan.into_hooks() {
            // SAFETY: the plan hook follows the child's async-signal-safe contract.
            unsafe {
                command.pre_exec(hook);
            }
        }
        for hook in hooks {
            // SAFETY: `Command::pre_exec` requires the caller to uphold this.
            unsafe {
                command.pre_exec(hook);
            }
        }
        retry_busy_executable(|| command.spawn()).map(Child::from_std)
    }

    /// Hands the stdio choices and child hooks to a standard command, for
    /// callers that spawn through the standard library themselves.
    pub(crate) fn transfer_setup_to(self, target: &mut std::process::Command) {
        let [stdin, stdout, stderr] = self.stdio;
        if let Some(stdio) = stdin {
            target.stdin(Stdio::from(stdio));
        }
        if let Some(stdio) = stdout {
            target.stdout(Stdio::from(stdio));
        }
        if let Some(stdio) = stderr {
            target.stderr(Stdio::from(stdio));
        }
        for hook in self.plan.into_hooks() {
            // SAFETY: the plan hook follows the child's async-signal-safe contract.
            unsafe {
                target.pre_exec(hook);
            }
        }
        for hook in self.hooks {
            // SAFETY: `Command::pre_exec` requires the caller to uphold this.
            unsafe {
                target.pre_exec(hook);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn reset_signal_dispositions(reset: SignalReset) {
    for &signal in reset.signals {
        // SAFETY: signal is async-signal-safe.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
        }
    }
    let sigpipe = if reset.sigpipe_ignored { libc::SIG_IGN } else { libc::SIG_DFL };
    // SAFETY: signal is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGPIPE, sigpipe);
    }
}

fn signal_set(signals: &[libc::c_int]) -> libc::sigset_t {
    // SAFETY: sigemptyset initializes this storage before any use.
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: set is live writable storage and signal numbers were validated.
    unsafe {
        libc::sigemptyset(&mut set);
        for &signal in signals {
            libc::sigaddset(&mut set, signal);
        }
    }
    set
}

fn configure_controlling_tty(tty: &CStr) -> io::Result<()> {
    if let Err(error) = rprocess::setsid() {
        let error = io::Error::from(error);
        if error.raw_os_error() != Some(libc::EPERM) {
            return Err(error);
        }
    }
    let fd = rfs::open(
        tty,
        rfs::OFlags::RDWR | rfs::OFlags::CLOEXEC,
        rfs::Mode::empty(),
    )
    .map_err(io::Error::from)?;
    rstdio::dup2_stdin(&fd).map_err(io::Error::from)?;
    rstdio::dup2_stdout(&fd).map_err(io::Error::from)?;
    rstdio::dup2_stderr(&fd).map_err(io::Error::from)?;

    let raw_fd = fd.as_raw_fd();
    if termios::isatty(&fd) {
        rprocess::ioctl_tiocsctty(&fd).map_err(io::Error::from)?;
    }
    if raw_fd <= libc::STDERR_FILENO {
        std::mem::forget(fd);
    }
    Ok(())
}

/// One child event, with what the kernel had charged to that child.
pub(crate) struct WaitEvent {
    pub(crate) pid: Pid,
    pub(crate) status: libc::c_int,
    pub(crate) usage: ChildUsage,
}

/// `waitpid(2)` by way of `wait4`, which also reports the child's resource
/// usage. `target` selects children as it does for `waitpid`.
pub(crate) fn wait4(target: libc::pid_t, options: WaitOptions) -> rustix::io::Result<Option<WaitEvent>> {
    let mut status = 0;
    // SAFETY: `rusage` holds only integers, for which all zeroes is a value.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for writes for the whole call.
    let waited = unsafe { libc::wait4(target, &mut status, options.bits() as libc::c_int, &mut usage) };
    if waited == -1 {
        let error = io::Error::last_os_error();
        return Err(rustix::io::Errno::from_io_error(&error).unwrap_or(rustix::io::Errno::IO));
    }
    Ok(Pid::from_raw(waited).map(|pid| WaitEvent { pid, status, usage: child_usage(&usage) }))
}

fn child_usage(usage: &libc::rusage) -> ChildUsage {
    // Linux reports `ru_maxrss` in KiB and macOS in bytes.
    const MAX_RSS_UNIT: i64 = if cfg!(target_os = "macos") { 1 } else { 1024 };
    ChildUsage {
        user_ns: timeval_ns(usage.ru_utime),
        system_ns: timeval_ns(usage.ru_stime),
        max_rss_bytes: usage.ru_maxrss.saturating_mul(MAX_RSS_UNIT),
    }
}

pub(crate) struct Child {
    pid: u32,
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    pub(crate) stderr: Option<ChildStderr>,
    status: Option<ExitStatus>,
}

impl Child {
    #[cfg(not(target_os = "macos"))]
    fn from_std(mut child: std::process::Child) -> Self {
        Self {
            pid: child.id(),
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            stderr: child.stderr.take(),
            status: None,
        }
    }

    pub(crate) fn id(&self) -> u32 {
        self.pid
    }

    fn pid(&self) -> io::Result<Pid> {
        Pid::from_raw(self.pid as i32)
            .ok_or_else(|| io::Error::from_raw_os_error(libc::ESRCH))
    }

    fn reap(&mut self, options: WaitOptions) -> io::Result<Option<ExitStatus>> {
        let pid = self.pid()?;
        loop {
            match wait4(pid.as_raw_nonzero().get(), options) {
                Ok(None) => return Ok(None),
                Ok(Some(event)) => {
                    let status = ExitStatus::from_raw(event.status);
                    self.status = Some(status);
                    return Ok(Some(status));
                }
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub(crate) fn wait(&mut self) -> io::Result<ExitStatus> {
        drop(self.stdin.take());
        if let Some(status) = self.status {
            return Ok(status);
        }
        Ok(self.reap(WaitOptions::empty())?.expect("a blocking wait returns a status"))
    }

    pub(crate) fn kill(&mut self) -> io::Result<()> {
        if self.status.is_some() {
            return Ok(());
        }
        rprocess::kill_process(self.pid()?, Signal::KILL).map_err(io::Error::from)
    }
}

#[cfg(target_os = "macos")]
mod direct {
    use super::{
        Child, ChildStdio, Command, SignalReset, SpawnAction, SpawnPlan,
        configure_controlling_tty, retry_busy_executable, signal_set, wait4,
    };
    use std::collections::BTreeSet;
    use std::ffi::{CStr, CString, OsStr};
    use std::io;
    use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::process::{ChildStderr, ChildStdin, ChildStdout};
    use crate::inherited_descriptors::Pinned;
    use rustix::process::WaitOptions;

    pub(super) const SUPPORTED: bool = true;

    #[cfg(test)]
    type BeforeSpawn = Box<dyn FnOnce() -> OwnedFd>;

    #[cfg(test)]
    thread_local! {
        pub(super) static BEFORE_SPAWN: std::cell::Cell<Option<BeforeSpawn>> =
            const { std::cell::Cell::new(None) };
    }

    pub(super) fn standard_descriptors_open() -> bool {
        (0..=libc::STDERR_FILENO).all(|fd| {
            // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
            unsafe { libc::fcntl(fd, libc::F_GETFD) >= 0 }
        })
    }

    const POSIX_SPAWN_SETSID: libc::c_int = 0x0400;
    const HELPER_MARKER_PREFIX: &[u8] = b"XSH-SPAWN-HELPER:3:";
    const HELPER_TTY_MAX: usize = 1024;

    unsafe extern "C" {
        fn posix_spawn_file_actions_addinherit_np(
            actions: *mut libc::posix_spawn_file_actions_t,
            fd: libc::c_int,
        ) -> libc::c_int;
    }

    struct HelperMarker {
        ignore_hup: bool,
        umask: Option<libc::mode_t>,
        error_fd: libc::c_int,
        tty_len: usize,
    }

    fn hex_digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }

    fn parse_helper_marker(arg0: &[u8], tty: &mut [u8; HELPER_TTY_MAX]) -> Option<HelperMarker> {
        let rest = arg0.strip_prefix(HELPER_MARKER_PREFIX)?;
        let mut parts = rest.split(|&byte| byte == b':');
        let flags = parts.next()?;
        let umask_octal = parts.next()?;
        let fd = parts.next()?;
        let tty_hex = parts.next()?;
        if parts.next().is_some() || flags.len() != 1 || fd.is_empty() || !tty_hex.len().is_multiple_of(2) {
            return None;
        }
        let ignore_hup = match flags[0] {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        if umask_octal.len() > 3 {
            return None;
        }
        let mut umask = None;
        for &byte in umask_octal {
            if !(b'0'..=b'7').contains(&byte) {
                return None;
            }
            umask = Some((umask.unwrap_or(0) << 3) | libc::mode_t::from(byte - b'0'));
        }
        let mut value: libc::c_int = 0;
        for &byte in fd {
            if !byte.is_ascii_digit() {
                return None;
            }
            value = value.checked_mul(10)?.checked_add(i32::from(byte - b'0'))?;
        }
        if value < 3 {
            return None;
        }
        let tty_len = tty_hex.len() / 2;
        if tty_len >= HELPER_TTY_MAX {
            return None;
        }
        for index in 0..tty_len {
            let high = hex_digit(tty_hex[index * 2])?;
            let low = hex_digit(tty_hex[index * 2 + 1])?;
            let byte = (high << 4) | low;
            if byte == 0 {
                return None;
            }
            tty[index] = byte;
        }
        Some(HelperMarker {
            ignore_hup,
            umask,
            error_fd: value,
            tty_len,
        })
    }

    fn hex_encode(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(bytes.len() * 2);
        for &byte in bytes {
            text.push(char::from(DIGITS[usize::from(byte >> 4)]));
            text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
        }
        text
    }

    extern "C" fn spawn_helper_init() {
        let mut tty = [0u8; HELPER_TTY_MAX];
        let parsed = unsafe {
            // SAFETY: Darwin returns process-lifetime pointers to the argument
            // vector and count of this exec; argc >= 3 guarantees indices 0..=2
            // exist, argv entries before argc are non-null NUL-terminated C
            // strings, and the argument vector ends in a null pointer.
            let argc = *libc::_NSGetArgc();
            let argv = *libc::_NSGetArgv();
            if argc < 3 || argv.is_null() {
                return;
            }
            let arg0_ptr = *argv;
            if arg0_ptr.is_null() {
                return;
            }
            let arg0 = CStr::from_ptr(arg0_ptr).to_bytes();
            let Some(marker) = parse_helper_marker(arg0, &mut tty) else {
                return;
            };
            let program = *argv.add(1);
            if program.is_null() {
                return;
            }
            let target_argv = argv.add(2) as *const *const libc::c_char;
            (
                marker,
                program as *const libc::c_char,
                target_argv,
            )
        };
        let (marker, program, target_argv) = parsed;
        unsafe {
            // SAFETY: this constructor runs in the fresh single-threaded helper
            // image. signal and umask are async-signal-safe; F_GETFD establishes that
            // marker.error_fd is open before BorrowedFd::borrow_raw, and the
            // descriptor stays open until the process execs or exits. The tty
            // bytes are NUL-terminated inside this stack buffer. The environment
            // and target argument pointers come from this process's exec and
            // remain valid until execve or _exit, which never returns; write
            // uses only the validated descriptor. The test-only busy marker is
            // a NUL-terminated environment string.
            if marker.ignore_hup {
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
            }
            if let Some(umask) = marker.umask {
                rustix::process::umask(rustix::fs::Mode::from_raw_mode(umask));
            }
            let error_fd = if libc::fcntl(marker.error_fd, libc::F_GETFD) >= 0 {
                Some(BorrowedFd::borrow_raw(marker.error_fd))
            } else {
                None
            };
            if let Some(error_fd) = error_fd
                && let Ok(flags) = rustix::io::fcntl_getfd(error_fd)
            {
                let _ = rustix::io::fcntl_setfd(error_fd, flags | rustix::io::FdFlags::CLOEXEC);
            }
            if marker.tty_len > 0 {
                tty[marker.tty_len] = 0;
                let Ok(tty_c) = CStr::from_bytes_with_nul(&tty[..=marker.tty_len]) else {
                    libc::_exit(127);
                };
                if let Err(error) = configure_controlling_tty(tty_c) {
                    let code = error.raw_os_error().unwrap_or(libc::EIO);
                    if let Some(error_fd) = error_fd {
                        let bytes = code.to_ne_bytes();
                        let _ = rustix::io::write(error_fd, &bytes);
                    }
                    libc::_exit(127);
                }
            }
            #[cfg(test)]
            {
                // macOS does not return ETXTBSY when execve targets a file held
                // open for writing; this test-only marker injects that error.
                let key = c"XSH_TEST_HELPER_EXEC_BUSY_MARKER";
                let marker = libc::getenv(key.as_ptr());
                if !marker.is_null()
                    && rustix::fs::access(
                        CStr::from_ptr(marker),
                        rustix::fs::Access::EXISTS,
                    )
                    .is_ok()
                {
                    let bytes = libc::ETXTBSY.to_ne_bytes();
                    if let Some(error_fd) = error_fd {
                        let _ = rustix::io::write(error_fd, &bytes);
                    }
                    libc::_exit(127);
                }
            }
            let envp = *libc::_NSGetEnviron() as *const *const libc::c_char;
            libc::execve(program, target_argv, envp);
            let error = *libc::__error();
            let bytes = error.to_ne_bytes();
            if let Some(error_fd) = error_fd {
                let _ = rustix::io::write(error_fd, &bytes);
            }
            libc::_exit(127);
        }
    }

    #[used]
    #[unsafe(link_section = "__DATA,__mod_init_func")]
    static SPAWN_HELPER_CTOR: extern "C" fn() = spawn_helper_init;

    struct SpawnAttributes(libc::posix_spawnattr_t);

    impl SpawnAttributes {
        fn new() -> io::Result<Self> {
            // SAFETY: the structure is plain data that init fully sets.
            let mut raw: libc::posix_spawnattr_t = unsafe { std::mem::zeroed() };
            check(unsafe { libc::posix_spawnattr_init(&mut raw) })?;
            Ok(Self(raw))
        }
    }

    impl Drop for SpawnAttributes {
        fn drop(&mut self) {
            // SAFETY: the value was initialized by `posix_spawnattr_init`.
            unsafe {
                libc::posix_spawnattr_destroy(&mut self.0);
            }
        }
    }

    struct FileActions(libc::posix_spawn_file_actions_t);

    impl FileActions {
        fn new() -> io::Result<Self> {
            // SAFETY: the structure is plain data that init fully sets.
            let mut raw: libc::posix_spawn_file_actions_t = unsafe { std::mem::zeroed() };
            check(unsafe { libc::posix_spawn_file_actions_init(&mut raw) })?;
            Ok(Self(raw))
        }
    }

    impl Drop for FileActions {
        fn drop(&mut self) {
            // SAFETY: the value was initialized by `posix_spawn_file_actions_init`.
            unsafe {
                libc::posix_spawn_file_actions_destroy(&mut self.0);
            }
        }
    }

    fn check(code: libc::c_int) -> io::Result<()> {
        if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
    }

    fn c_string(value: &OsStr) -> io::Result<CString> {
        CString::new(value.as_bytes()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "nul byte found in provided data")
        })
    }

    fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
        let (read, write) = io::pipe()?;
        Ok((read.into(), write.into()))
    }

    fn ensure_high_cloexec(fd: OwnedFd, referenced: &BTreeSet<i32>) -> io::Result<OwnedFd> {
        let flags = rustix::io::fcntl_getfd(&fd).map_err(io::Error::from)?;
        if !flags.contains(rustix::io::FdFlags::CLOEXEC) {
            rustix::io::fcntl_setfd(&fd, flags | rustix::io::FdFlags::CLOEXEC)
                .map_err(io::Error::from)?;
        }
        if fd.as_raw_fd() >= 3 && !referenced.contains(&fd.as_raw_fd()) {
            return Ok(fd);
        }
        let mut min = 3;
        loop {
            let duplicate = rustix::io::fcntl_dupfd_cloexec(&fd, min).map_err(io::Error::from)?;
            if !referenced.contains(&duplicate.as_raw_fd()) {
                return Ok(duplicate);
            }
            min = duplicate
                .as_raw_fd()
                .checked_add(1)
                .ok_or_else(|| io::Error::from_raw_os_error(libc::EMFILE))?;
        }
    }

    enum PreparedStdio {
        Inherit(i32),
        Null(i32),
        Dup2 { source: i32, target: i32 },
    }

    fn referenced_fds(prepared_stdio: &[PreparedStdio], plan: &SpawnPlan) -> BTreeSet<i32> {
        let mut referenced = BTreeSet::from([0, 1, 2]);
        for entry in prepared_stdio {
            if let PreparedStdio::Dup2 { source, .. } = entry {
                referenced.insert(*source);
            }
        }
        plan.referenced_fds(&mut referenced);
        referenced
    }

    fn helper_pipe(referenced: &BTreeSet<i32>, inherited: &[Pinned]) -> io::Result<(OwnedFd, OwnedFd)> {
        let mut referenced = referenced.clone();
        referenced.extend(inherited.iter().map(|pinned| pinned.target));
        let (read, write) = pipe()?;
        let read = ensure_high_cloexec(read, &referenced)?;
        let write = ensure_high_cloexec(write, &referenced)?;
        Ok((read, write))
    }

    fn append_inherited_fds(actions: &mut FileActions, inherited: &[Pinned]) -> io::Result<()> {
        for pinned in inherited {
            // SAFETY: the actions are initialized and the pin holds its source open past the spawn.
            check(unsafe {
                libc::posix_spawn_file_actions_adddup2(&mut actions.0, pinned.source.as_raw_fd(), pinned.target)
            })?;
        }
        Ok(())
    }

    fn append_plan_actions(
        actions: &mut FileActions,
        plan: &SpawnPlan,
        use_helper: bool,
        open_fds: &mut BTreeSet<i32>,
    ) -> io::Result<()> {
        for action in plan.actions() {
            match action {
                SpawnAction::Close(fd) => {
                    let opened = open_fds.remove(fd);
                    if !opened {
                        // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
                        let flags = unsafe { libc::fcntl(*fd, libc::F_GETFD) };
                        if flags < 0 {
                            let error = io::Error::last_os_error();
                            if error.raw_os_error() == Some(libc::EBADF) {
                                continue;
                            }
                            return Err(error);
                        }
                    }
                    // SAFETY: the actions are initialized and fd is a descriptor number.
                    check(unsafe { libc::posix_spawn_file_actions_addclose(&mut actions.0, *fd) })?;
                }
                SpawnAction::Dup2 { source, target } => {
                    if !(0..=2).contains(target) {
                        return Err(io::Error::from_raw_os_error(libc::EINVAL));
                    }
                    let fd = source.raw_fd();
                    if fd < 0 {
                        return Err(io::Error::from_raw_os_error(libc::EBADF));
                    }
                    // SAFETY: the actions are initialized and the source descriptor outlives the spawn.
                    check(unsafe { libc::posix_spawn_file_actions_adddup2(&mut actions.0, fd, *target) })?;
                    open_fds.insert(*target);
                }
                SpawnAction::Inherit(fd) => {
                    let raw = fd.raw_fd();
                    if raw < 0 {
                        return Err(io::Error::from_raw_os_error(libc::EBADF));
                    }
                    // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
                    if unsafe { libc::fcntl(raw, libc::F_GETFD) } < 0 {
                        return Err(io::Error::last_os_error());
                    }
                    // SAFETY: the actions are initialized and raw is a descriptor number.
                    check(unsafe { posix_spawn_file_actions_addinherit_np(&mut actions.0, raw) })?;
                }
                SpawnAction::IgnoreHup => {
                    if !use_helper {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "SIGHUP ignore needs the spawn helper",
                        ));
                    }
                }
                SpawnAction::NewSession => {}
                SpawnAction::Umask(_) => {
                    if !use_helper {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "a child umask needs the spawn helper",
                        ));
                    }
                }
                SpawnAction::ControllingTty(_) => {
                    if !use_helper {
                        return Err(io::Error::new(
                            io::ErrorKind::Unsupported,
                            "controlling tty needs the spawn helper",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn spawn_modes(command: Command, use_helper: bool) -> io::Result<Child> {
        let Command { program, arg0, args, cwd, env, stdio, group, reset, signal_mask, plan, hooks } = command;
        if !hooks.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "closure child hooks have no direct route",
            ));
        }
        let target_argv_storage = {
            let mut argv_storage = vec![c_string(arg0.as_ref().unwrap_or(&program))?];
            for arg in &args {
                argv_storage.push(c_string(arg)?);
            }
            argv_storage
        };
        let mut env_storage = Vec::with_capacity(env.len());
        for (name, value) in &env {
            let mut entry = name.as_bytes().to_vec();
            entry.push(b'=');
            entry.extend_from_slice(value.as_bytes());
            env_storage.push(CString::new(entry).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "nul byte found in provided data")
            })?);
        }
        let envp: Vec<*mut libc::c_char> = env_storage
            .iter()
            .map(|entry| entry.as_ptr().cast_mut())
            .chain(std::iter::once(std::ptr::null_mut()))
            .collect();
        let cwd = cwd.as_deref().map(|cwd| c_string(cwd.as_os_str())).transpose()?;
        let launch_program = if use_helper {
            c_string(std::env::current_exe()?.as_os_str())?
        } else {
            c_string(&program)?
        };
        let tty_hex = if use_helper {
            match plan.controlling_tty() {
                Some(tty) if tty.as_bytes().len() >= HELPER_TTY_MAX => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "controlling tty path is too long for the spawn helper",
                    ));
                }
                Some(tty) => hex_encode(tty.as_bytes()),
                None => String::new(),
            }
        } else {
            String::new()
        };
        let mut prepared_stdio = Vec::with_capacity(3);
        let mut child_ends: Vec<OwnedFd> = Vec::new();
        let mut parent_ends: [Option<OwnedFd>; 3] = [None, None, None];
        for (target, choice) in stdio.into_iter().enumerate() {
            let target = target as libc::c_int;
            match choice {
                None | Some(ChildStdio::Inherit) => {
                    prepared_stdio.push(PreparedStdio::Inherit(target));
                }
                Some(ChildStdio::Null) => {
                    prepared_stdio.push(PreparedStdio::Null(target));
                }
                Some(ChildStdio::Piped) => {
                    let (read, write) = pipe()?;
                    let (child_end, parent_end) = if target == 0 { (read, write) } else { (write, read) };
                    prepared_stdio.push(PreparedStdio::Dup2 {
                        source: child_end.as_raw_fd(),
                        target,
                    });
                    child_ends.push(child_end);
                    parent_ends[target as usize] = Some(parent_end);
                }
                Some(ChildStdio::Fd(fd)) => {
                    prepared_stdio.push(PreparedStdio::Dup2 {
                        source: fd.as_raw_fd(),
                        target,
                    });
                    child_ends.push(fd);
                }
            }
        }

        let mut attributes = SpawnAttributes::new()?;
        let mut flags = libc::POSIX_SPAWN_SETSIGDEF
            | libc::POSIX_SPAWN_SETSIGMASK
            | libc::POSIX_SPAWN_CLOEXEC_DEFAULT;
        if plan.has_new_session() {
            flags |= POSIX_SPAWN_SETSID;
        }
        let reset = reset.unwrap_or(SignalReset { signals: &[], sigpipe_ignored: false });
        let mut default_signals = reset.signals.to_vec();
        if !reset.sigpipe_ignored {
            default_signals.push(libc::SIGPIPE);
        }
        let defaults = signal_set(&default_signals);
        // SAFETY: the attributes were initialized and the signal set is valid.
        check(unsafe { libc::posix_spawnattr_setsigdefault(&mut attributes.0, &defaults) })?;
        let mask = signal_set(signal_mask.as_deref().unwrap_or(&[]));
        // SAFETY: the attributes were initialized and the signal set is valid.
        check(unsafe { libc::posix_spawnattr_setsigmask(&mut attributes.0, &mask) })?;
        if let Some(pgid) = group {
            flags |= libc::POSIX_SPAWN_SETPGROUP;
            // SAFETY: the attributes were initialized.
            check(unsafe { libc::posix_spawnattr_setpgroup(&mut attributes.0, pgid) })?;
        }
        // SAFETY: the attributes were initialized.
        check(unsafe { libc::posix_spawnattr_setflags(&mut attributes.0, flags as _) })?;

        let referenced = referenced_fds(&prepared_stdio, &plan);
        let pid = retry_busy_executable(|| -> io::Result<libc::pid_t> {
            let mut registered = crate::inherited_descriptors::snapshot()?;
            let inherited = registered.pin(&referenced)?;
            let helper = if use_helper {
                let (error_read, error_write) = helper_pipe(&referenced, &inherited)?;
                let marker = format!(
                    "XSH-SPAWN-HELPER:3:{}:{}:{}:{}",
                    u8::from(plan.has_ignore_hup()),
                    plan.umask().map(|mode| format!("{:o}", mode.as_raw_mode())).unwrap_or_default(),
                    error_write.as_raw_fd(),
                    tty_hex
                );
                let mut argv_storage = Vec::with_capacity(target_argv_storage.len() + 2);
                argv_storage.push(c_string(OsStr::new(&marker))?);
                argv_storage.push(c_string(&program)?);
                argv_storage.extend(target_argv_storage.iter().cloned());
                Some((argv_storage, (error_read, error_write)))
            } else {
                None
            };
            let (argv_storage, error_pipe) = match helper {
                Some((argv_storage, pipe)) => (argv_storage, Some(pipe)),
                None => (target_argv_storage.clone(), None),
            };
            let argv: Vec<*mut libc::c_char> = argv_storage
                .iter()
                .map(|arg| arg.as_ptr().cast_mut())
                .chain(std::iter::once(std::ptr::null_mut()))
                .collect();

            let mut actions = FileActions::new()?;
            append_inherited_fds(&mut actions, &inherited)?;
            let mut open_targets: BTreeSet<i32> = inherited.iter().map(|pinned| pinned.target).collect();
            for entry in &prepared_stdio {
                match *entry {
                    PreparedStdio::Inherit(target) => {
                        // SAFETY: F_GETFD reads flags for a descriptor number without dereferencing pointers.
                        let flags = unsafe { libc::fcntl(target, libc::F_GETFD) };
                        if flags < 0 {
                            let error = io::Error::last_os_error();
                            if error.raw_os_error() != Some(libc::EBADF) { return Err(error); }
                        } else {
                            open_targets.insert(target);
                            if !rustix::io::FdFlags::from_bits_retain(flags as u32)
                                .contains(rustix::io::FdFlags::CLOEXEC)
                            {
                                // SAFETY: the actions are initialized and target is a descriptor number.
                                check(unsafe { posix_spawn_file_actions_addinherit_np(&mut actions.0, target) })?;
                            }
                        }
                    }
                    PreparedStdio::Null(target) => {
                        let access = if target == 0 { libc::O_RDONLY } else { libc::O_WRONLY };
                        // SAFETY: the actions were initialized and the path is a C string literal.
                        check(unsafe {
                            libc::posix_spawn_file_actions_addopen(
                                &mut actions.0,
                                target,
                                c"/dev/null".as_ptr(),
                                access,
                                0,
                            )
                        })?;
                        open_targets.insert(target);
                    }
                    PreparedStdio::Dup2 { source, target } => {
                        // SAFETY: the actions were initialized and the source descriptor outlives the spawn.
                        check(unsafe {
                            libc::posix_spawn_file_actions_adddup2(&mut actions.0, source, target)
                        })?;
                        open_targets.insert(target);
                    }
                }
            }
            append_plan_actions(&mut actions, &plan, use_helper, &mut open_targets)?;
            if let Some((_, error_write)) = &error_pipe {
                // SAFETY: the actions are initialized and error_write outlives the spawn.
                check(unsafe {
                    posix_spawn_file_actions_addinherit_np(&mut actions.0, error_write.as_raw_fd())
                })?;
            }
            if let Some(cwd) = &cwd {
                // SAFETY: the actions were initialized and the path outlives the spawn.
                check(unsafe { libc::posix_spawn_file_actions_addchdir_np(&mut actions.0, cwd.as_ptr()) })?;
            }

            #[cfg(test)]
            let _replacement = BEFORE_SPAWN.take().map(|replace| replace());
            let mut pid: libc::pid_t = 0;
            // SAFETY: every pointer refers to storage that lives until the call returns,
            // and the argument and environment arrays are null-terminated.
            let code = unsafe {
                libc::posix_spawn(
                    &mut pid,
                    launch_program.as_ptr(),
                    &actions.0,
                    &attributes.0,
                    argv.as_ptr(),
                    envp.as_ptr(),
                )
            };
            check(code)?;
            drop(inherited);
            drop(registered);

            if let Some((error_read, error_write)) = error_pipe {
                drop(error_write);
                let mut error = Vec::new();
                let mut chunk = [0u8; 64];
                loop {
                    match rustix::io::read(&error_read, &mut chunk) {
                        Ok(0) => break,
                        Ok(count) => error.extend_from_slice(&chunk[..count]),
                        Err(rustix::io::Errno::INTR) => continue,
                        Err(error) => return Err(io::Error::from(error)),
                    }
                }
                if !error.is_empty() {
                    loop {
                        match wait4(pid, WaitOptions::empty()) {
                            Ok(_) => break,
                            Err(rustix::io::Errno::INTR) => continue,
                            Err(_) => break,
                        }
                    }
                    let code = if error.len() == 4 {
                        i32::from_ne_bytes([error[0], error[1], error[2], error[3]])
                    } else {
                        libc::EIO
                    };
                    return Err(io::Error::from_raw_os_error(code));
                }
            }
            Ok(pid)
        })?;
        drop(child_ends);

        let [stdin, stdout, stderr] = parent_ends;
        Ok(Child {
            pid: pid as u32,
            stdin: stdin.map(ChildStdin::from),
            stdout: stdout.map(ChildStdout::from),
            stderr: stderr.map(ChildStderr::from),
            status: None,
        })
    }

    pub(super) fn spawn(command: Command) -> io::Result<Child> {
        let use_helper = command.plan.has_ignore_hup()
            || command.plan.has_controlling_tty()
            || command.plan.umask().is_some();
        spawn_modes(command, use_helper)
    }

    pub(super) fn spawn_residual(command: Command) -> io::Result<Child> {
        spawn_modes(command, true)
    }
}

#[cfg(all(target_os = "linux", target_env = "musl"))]
mod direct {
    use super::{Child, ChildStdio, Command, SignalReset, signal_set};
    use std::ffi::{CString, OsStr};
    use std::io;
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::process::{ChildStderr, ChildStdin, ChildStdout};

    pub(super) const SUPPORTED: bool = true;

    pub(super) fn standard_descriptors_open() -> bool {
        #[cfg(target_os = "macos")]
        {
            (0..=libc::STDERR_FILENO).all(|fd| {
                // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
                unsafe { libc::fcntl(fd, libc::F_GETFD) >= 0 }
            })
        }
        #[cfg(not(target_os = "macos"))]
        { true }
    }

    struct SpawnAttributes(libc::posix_spawnattr_t);

    impl SpawnAttributes {
        fn new() -> io::Result<Self> {
            // SAFETY: the structure is plain data that init fully sets.
            let mut raw: libc::posix_spawnattr_t = unsafe { std::mem::zeroed() };
            check(unsafe { libc::posix_spawnattr_init(&mut raw) })?;
            Ok(Self(raw))
        }
    }

    impl Drop for SpawnAttributes {
        fn drop(&mut self) {
            // SAFETY: the value was initialized by `posix_spawnattr_init`.
            unsafe {
                libc::posix_spawnattr_destroy(&mut self.0);
            }
        }
    }

    struct FileActions(libc::posix_spawn_file_actions_t);

    impl FileActions {
        fn new() -> io::Result<Self> {
            // SAFETY: the structure is plain data that init fully sets.
            let mut raw: libc::posix_spawn_file_actions_t = unsafe { std::mem::zeroed() };
            check(unsafe { libc::posix_spawn_file_actions_init(&mut raw) })?;
            Ok(Self(raw))
        }
    }

    impl Drop for FileActions {
        fn drop(&mut self) {
            // SAFETY: the value was initialized by `posix_spawn_file_actions_init`.
            unsafe {
                libc::posix_spawn_file_actions_destroy(&mut self.0);
            }
        }
    }

    fn check(code: libc::c_int) -> io::Result<()> {
        if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
    }

    fn c_string(value: &OsStr) -> io::Result<CString> {
        CString::new(value.as_bytes()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "nul byte found in provided data")
        })
    }

    fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
        #[cfg(target_os = "macos")]
        {
            let (read, write) = io::pipe()?;
            Ok((read.into(), write.into()))
        }
        #[cfg(not(target_os = "macos"))]
        {
            rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC).map_err(io::Error::from)
        }
    }

    pub(super) fn spawn(command: Command) -> io::Result<Child> {
        let Command { program, arg0, args, cwd, env, stdio, group, reset, signal_mask, plan: _, hooks: _ } = command;
        let SignalReset { signals, sigpipe_ignored } = reset.expect("a direct spawn resets signals");

        let mut argv_storage = vec![c_string(arg0.as_ref().unwrap_or(&program))?];
        let program = c_string(&program)?;
        for arg in &args {
            argv_storage.push(c_string(arg)?);
        }
        let mut env_storage = Vec::with_capacity(env.len());
        for (name, value) in &env {
            let mut entry = name.as_bytes().to_vec();
            entry.push(b'=');
            entry.extend_from_slice(value.as_bytes());
            env_storage.push(CString::new(entry).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "nul byte found in provided data")
            })?);
        }
        let cwd = cwd.as_deref().map(|cwd| c_string(cwd.as_os_str())).transpose()?;
        let argv: Vec<*mut libc::c_char> = argv_storage
            .iter()
            .map(|arg| arg.as_ptr().cast_mut())
            .chain(std::iter::once(std::ptr::null_mut()))
            .collect();
        let envp: Vec<*mut libc::c_char> = env_storage
            .iter()
            .map(|entry| entry.as_ptr().cast_mut())
            .chain(std::iter::once(std::ptr::null_mut()))
            .collect();

        let mut attributes = SpawnAttributes::new()?;
        let mut actions = FileActions::new()?;
        let mut flags = libc::POSIX_SPAWN_SETSIGDEF | libc::POSIX_SPAWN_SETSIGMASK;
        #[cfg(target_os = "macos")]
        { flags |= libc::POSIX_SPAWN_CLOEXEC_DEFAULT; }

        let mut default_signals = signals.to_vec();
        if !sigpipe_ignored {
            default_signals.push(libc::SIGPIPE);
        }
        let defaults = signal_set(&default_signals);
        // SAFETY: the attributes were initialized and the signal set is valid.
        check(unsafe { libc::posix_spawnattr_setsigdefault(&mut attributes.0, &defaults) })?;
        let mask = signal_set(signal_mask.as_deref().unwrap_or(&[]));
        // SAFETY: the attributes were initialized and the signal set is valid.
        check(unsafe { libc::posix_spawnattr_setsigmask(&mut attributes.0, &mask) })?;
        if let Some(pgid) = group {
            flags |= libc::POSIX_SPAWN_SETPGROUP;
            // SAFETY: the attributes were initialized.
            check(unsafe { libc::posix_spawnattr_setpgroup(&mut attributes.0, pgid) })?;
        }
        // SAFETY: the attributes were initialized.
        check(unsafe { libc::posix_spawnattr_setflags(&mut attributes.0, flags as _) })?;

        let mut child_ends: Vec<OwnedFd> = Vec::new();
        let mut parent_ends: [Option<OwnedFd>; 3] = [None, None, None];
        for (target, choice) in stdio.into_iter().enumerate() {
            let target = target as libc::c_int;
            match choice {
                None | Some(ChildStdio::Inherit) => {
                    #[cfg(target_os = "macos")]
                    {
                        unsafe extern "C" {
                            unsafe fn posix_spawn_file_actions_addinherit_np(
                                actions: *mut libc::posix_spawn_file_actions_t,
                                fd: libc::c_int,
                            ) -> libc::c_int;
                        }
                        // SAFETY: F_GETFD reads flags for a descriptor number without dereferencing pointers.
                        let flags = unsafe { libc::fcntl(target, libc::F_GETFD) };
                        if flags < 0 {
                            let error = io::Error::last_os_error();
                            if error.raw_os_error() != Some(libc::EBADF) { return Err(error); }
                        } else if !rustix::io::FdFlags::from_bits_retain(flags as u32)
                            .contains(rustix::io::FdFlags::CLOEXEC)
                        {
                            // SAFETY: the actions are initialized and target is a descriptor number.
                            check(unsafe { posix_spawn_file_actions_addinherit_np(&mut actions.0, target) })?;
                        }
                    }
                }
                Some(ChildStdio::Null) => {
                    let access = if target == 0 { libc::O_RDONLY } else { libc::O_WRONLY };
                    // SAFETY: the actions were initialized and the path is a C string literal.
                    check(unsafe {
                        libc::posix_spawn_file_actions_addopen(
                            &mut actions.0,
                            target,
                            c"/dev/null".as_ptr(),
                            access,
                            0,
                        )
                    })?;
                }
                Some(ChildStdio::Piped) => {
                    let (read, write) = pipe()?;
                    let (child_end, parent_end) = if target == 0 { (read, write) } else { (write, read) };
                    // SAFETY: the actions were initialized and the descriptor outlives the spawn.
                    check(unsafe {
                        libc::posix_spawn_file_actions_adddup2(&mut actions.0, child_end.as_raw_fd(), target)
                    })?;
                    child_ends.push(child_end);
                    parent_ends[target as usize] = Some(parent_end);
                }
                Some(ChildStdio::Fd(fd)) => {
                    // SAFETY: the actions were initialized and the descriptor outlives the spawn.
                    check(unsafe {
                        libc::posix_spawn_file_actions_adddup2(&mut actions.0, fd.as_raw_fd(), target)
                    })?;
                    child_ends.push(fd);
                }
            }
        }
        if let Some(cwd) = &cwd {
            // SAFETY: the actions were initialized and the path outlives the spawn.
            check(unsafe { libc::posix_spawn_file_actions_addchdir_np(&mut actions.0, cwd.as_ptr()) })?;
        }

        let mut pid: libc::pid_t = 0;
        super::retry_busy_executable(|| {
            // SAFETY: every pointer refers to storage that lives until the call returns,
            // and the argument and environment arrays are null-terminated.
            let code = unsafe {
                libc::posix_spawn(
                    &mut pid,
                    program.as_ptr(),
                    &actions.0,
                    &attributes.0,
                    argv.as_ptr(),
                    envp.as_ptr(),
                )
            };
            check(code)
        })?;
        drop(child_ends);

        let [stdin, stdout, stderr] = parent_ends;
        Ok(Child {
            pid: pid as u32,
            stdin: stdin.map(ChildStdin::from),
            stdout: stdout.map(ChildStdout::from),
            stderr: stderr.map(ChildStderr::from),
            status: None,
        })
    }
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "musl"))))]
mod direct {
    use super::{Child, Command};
    use std::io;

    pub(super) const SUPPORTED: bool = false;

    pub(super) fn standard_descriptors_open() -> bool { false }

    pub(super) fn spawn(_command: Command) -> io::Result<Child> {
        unreachable!("direct spawning is not supported on this target")
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{ChildStdio, Command, SignalReset};
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn spawned_children_keep_stdio_without_inheriting_unselected_descriptors() {
        let file = std::fs::File::open("/dev/null").unwrap();
        let descriptor = rustix::io::fcntl_dupfd_cloexec(&file, 100).unwrap();
        rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::empty()).unwrap();
        let mut command = Command::new("/bin/sh");
        let script = format!("test ! -e /dev/fd/{} && printf retained", descriptor.as_raw_fd());
        command.args(["-c", &script]).stdout(ChildStdio::Piped);
        command.reset_signals(SignalReset { signals: &[], sigpipe_ignored: true });
        assert!(command.spawns_directly());
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "retained");
    }

    #[test]
    fn direct_spawn_requires_open_standard_descriptors() {
        // SAFETY: the child calls only close, fcntl, and _exit before terminating.
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0);
        if pid == 0 {
            // SAFETY: the child closes its own stdin and terminates without running destructors.
            unsafe {
                rustix::io::close(libc::STDIN_FILENO);
                libc::_exit(if super::direct::standard_descriptors_open() { 1 } else { 0 });
            }
        }
        let mut status = 0;
        // SAFETY: pid names the child just created and status is writable.
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
        assert!(libc::WIFEXITED(status));
        assert_eq!(libc::WEXITSTATUS(status), 0);
    }

    #[test]
    fn direct_spawn_clears_the_thread_signal_mask() {
        struct RestoreMask(libc::sigset_t);
        impl Drop for RestoreMask {
            fn drop(&mut self) {
                // SAFETY: the saved signal set was initialized by pthread_sigmask.
                unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &self.0, std::ptr::null_mut()); }
            }
        }

        // SAFETY: sigemptyset initializes the signal set.
        let mut mask: libc::sigset_t = unsafe { std::mem::zeroed() };
        // SAFETY: mask is valid writable storage.
        assert_eq!(unsafe { libc::sigemptyset(&mut mask) }, 0);
        // SAFETY: mask is an initialized signal set and SIGUSR1 is valid.
        assert_eq!(unsafe { libc::sigaddset(&mut mask, libc::SIGUSR1) }, 0);
        // SAFETY: pthread_sigmask initializes the previous set on success.
        let mut previous: libc::sigset_t = unsafe { std::mem::zeroed() };
        // SAFETY: both signal sets are valid and previous is writable.
        assert_eq!(unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &mask, &mut previous) }, 0);
        let _restore = RestoreMask(previous);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "kill -USR1 $$; printf retained"]).stdout(ChildStdio::Piped);
        command.reset_signals(SignalReset { signals: &[libc::SIGUSR1], sigpipe_ignored: true });
        assert!(command.spawns_directly());
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGUSR1));
        assert_eq!(output, "");
    }

    #[test]
    fn direct_spawn_respects_an_explicit_signal_mask() {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "kill -USR1 $$; printf blocked"])
            .stdout(ChildStdio::Piped);
        command.signal_mask(&[libc::SIGUSR1]);
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        let status = child.wait().unwrap();
        assert!(status.success());
        assert_eq!(output, "blocked");
    }

    #[test]
    fn duplicate_child_close_actions_spawn_once() {
        let redirections = [
            crate::runtime::process::ProcessRedirection::ChildClose {
                stream: crate::runtime::process::RedirectionStream::Stdin,
            },
            crate::runtime::process::ProcessRedirection::ChildClose {
                stream: crate::runtime::process::RedirectionStream::Stdin,
            },
        ];
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "if test -e /dev/fd/0; then printf open; else printf closed; fi"])
            .stdout(ChildStdio::Piped);
        crate::runtime::process::apply_redirections(&mut command, &redirections, &mut crate::runtime::process::DefaultCancellationPolicy).unwrap();
        let closes = command
            .plan
            .actions()
            .iter()
            .filter(|action| matches!(action, super::SpawnAction::Close(fd) if *fd == libc::STDIN_FILENO))
            .count();
        let mut child = command.spawn().expect("duplicate close must not fail posix_spawn");
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(closes, 1);
        assert_eq!(output, "closed");
    }

    #[test]
    fn startup_absent_stdin_with_explicit_child_close_spawns_once() {
        const PROBE: &str = "XSH_SPAWN_ABSENT_STDIN_PROBE";
        if std::env::var_os(PROBE).is_none() {
            let executable = std::env::current_exe().unwrap();
            let output = std::process::Command::new("/bin/sh")
                .args([
                    "-c",
                    "exec 0<&-; exec \"$@\"",
                    "sh",
                    executable.to_str().unwrap(),
                    "--exact",
                    "runtime::spawn::tests::startup_absent_stdin_with_explicit_child_close_spawns_once",
                    "--nocapture",
                ])
                .env(PROBE, "1")
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "probe status={:?}\nstdout={}\nstderr={}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(String::from_utf8_lossy(&output.stdout).contains("startup-absent-close-ok"));
            return;
        }
        let redirections = [crate::runtime::process::ProcessRedirection::ChildClose {
            stream: crate::runtime::process::RedirectionStream::Stdin,
        }];
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "if test -e /dev/fd/0; then printf open; else printf closed; fi"])
            .stdout(ChildStdio::Piped);
        crate::runtime::process::inherit_standard_streams(&mut command, 0b111, &redirections);
        crate::runtime::process::apply_redirections(&mut command, &redirections, &mut crate::runtime::process::DefaultCancellationPolicy).unwrap();
        let closes = command
            .plan
            .actions()
            .iter()
            .filter(|action| matches!(action, super::SpawnAction::Close(fd) if *fd == libc::STDIN_FILENO))
            .count();
        let mut child = command
            .spawn()
            .expect("startup-absent close plus explicit close must spawn");
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(closes, 1);
        assert_eq!(output, "closed");
        println!("startup-absent-close-ok");
    }

    #[test]
    fn hooked_children_do_not_inherit_unlisted_descriptors() {
        let descriptor = rustix::net::socket(
            rustix::net::AddressFamily::INET,
            rustix::net::SocketType::STREAM,
            Some(rustix::net::ipproto::TCP),
        )
        .unwrap();
        rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::empty()).unwrap();
        let raw = descriptor.as_raw_fd();
        let script = format!("test ! -e /dev/fd/{raw} && printf closed");
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &script]).stdout(ChildStdio::Piped);
        crate::runtime::process::apply_redirections(
            &mut command,
            &[crate::runtime::process::ProcessRedirection::ChildClose {
                stream: crate::runtime::process::RedirectionStream::Stderr,
            }],
            &mut crate::runtime::process::DefaultCancellationPolicy,
        )
        .unwrap();
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "closed");
    }

    #[test]
    fn planned_child_redirections_use_the_direct_route() {
        let mut command = Command::new("/bin/sh");
        crate::runtime::process::apply_redirections(
            &mut command,
            &[crate::runtime::process::ProcessRedirection::ChildClose {
                stream: crate::runtime::process::RedirectionStream::Stderr,
            }],
            &mut crate::runtime::process::DefaultCancellationPolicy,
        )
        .unwrap();
        assert!(command.spawns_directly());
    }

    #[test]
    fn helper_route_does_not_inherit_unlisted_descriptors() {
        let descriptor = rustix::net::socket(
            rustix::net::AddressFamily::INET,
            rustix::net::SocketType::STREAM,
            Some(rustix::net::ipproto::TCP),
        )
        .unwrap();
        rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::empty()).unwrap();
        let raw = descriptor.as_raw_fd();
        let script = format!("test ! -e /dev/fd/{raw} && printf closed");
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &script]).stdout(ChildStdio::Piped).ignore_hup();
        assert!(command.spawns_directly());
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "closed");
    }

    #[test]
    fn explicitly_inheritable_descriptors_survive_direct_and_helper_spawns() {
        struct Marked(i32);
        impl Drop for Marked {
            fn drop(&mut self) {
                crate::inherited_descriptors::forget(self.0);
            }
        }

        let file = std::fs::File::open("/dev/null").unwrap();
        let fd = file.as_raw_fd();
        assert!(fd > 2);
        rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::empty()).unwrap();
        crate::inherited_descriptors::mark(fd);
        let marked = Marked(fd);
        let visible = format!("test -e /dev/fd/{fd} && printf visible");
        for ignore_hup in [false, true] {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", &visible]).stdout(ChildStdio::Piped);
            if ignore_hup {
                command.ignore_hup();
            }
            let mut child = command.spawn().unwrap();
            let mut output = String::new();
            child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
            assert!(child.wait().unwrap().success());
            assert_eq!(output, "visible");
        }
        drop(marked);
        let hidden = format!("test ! -e /dev/fd/{fd} && printf closed");
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &hidden]).stdout(ChildStdio::Piped);
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "closed");
    }

    #[test]
    fn helper_route_reports_target_exec_failure() {
        let mut command = Command::new("/nonexistent/xsh-198-spawn-target");
        command.ignore_hup();
        let error = command.spawn().err().expect("spawn must fail");
        assert_eq!(error.raw_os_error(), Some(libc::ENOENT));
    }

    #[test]
    fn helper_route_retries_a_busy_target_executable() {
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("script");
        let marker = directory.path().join("busy");
        std::fs::write(
            &script,
            "#!/bin/sh\nif test -e \"$XSH_TEST_HELPER_EXEC_BUSY_MARKER\"; then exit 7; fi\nexit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(&marker, b"").unwrap();
        let writer = std::fs::OpenOptions::new().append(true).open(&script).unwrap();
        let release_marker = marker.clone();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(40));
            drop(writer);
            std::fs::remove_file(release_marker).unwrap();
        });
        let mut command = Command::new(&script);
        command
            .env("XSH_TEST_HELPER_EXEC_BUSY_MARKER", marker.as_os_str())
            .ignore_hup();
        let mut child = command.spawn().expect("helper exec waits for the writer to close");
        assert!(child.wait().unwrap().success());
        release.join().unwrap();
    }

    struct Registered(i32);

    impl Drop for Registered {
        fn drop(&mut self) {
            crate::inherited_descriptors::forget(self.0);
        }
    }

    fn register(owner: &impl AsRawFd) -> Registered {
        let raw = owner.as_raw_fd();
        // SAFETY: F_SETFD changes only the flags of the caller's open descriptor.
        assert_eq!(unsafe { libc::fcntl(raw, libc::F_SETFD, 0) }, 0);
        crate::inherited_descriptors::mark(raw);
        Registered(raw)
    }

    #[test]
    fn owner_drop_after_validation_cannot_redirect_inheritance() {
        use rustix::io::{FdFlags, fcntl_dupfd_cloexec, fcntl_setfd};
        use std::io::{Seek, SeekFrom};

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("same-inode");
        let other = directory.path().join("other-inode");
        std::fs::write(&path, b"unrelated-original").unwrap();
        std::fs::write(&other, b"unrelated").unwrap();
        for (helper, replacement, cloexec) in [
            (false, &path, false),
            (true, &path, false),
            (false, &other, true),
            (true, &other, true),
        ] {
            let mut original = std::fs::File::open(&path).unwrap();
            original.seek(SeekFrom::Start(10)).unwrap();
            let owner = std::fs::File::from(fcntl_dupfd_cloexec(&original, 160).unwrap());
            let registered = register(&owner);
            let raw = registered.0;
            let reopened = std::fs::File::open(replacement).unwrap();
            super::direct::BEFORE_SPAWN.set(Some(Box::new(move || {
                std::thread::spawn(move || {
                    drop(owner);
                    let replaced = fcntl_dupfd_cloexec(reopened, raw).unwrap();
                    assert_eq!(replaced.as_raw_fd(), raw);
                    if !cloexec {
                        fcntl_setfd(&replaced, FdFlags::empty()).unwrap();
                    }
                    replaced
                })
                .join()
                .unwrap()
            })));
            let mut command = Command::new("/bin/sh");
            command.args(["-c", &format!("cat <&{raw}")]).stdout(ChildStdio::Piped);
            command.env("PATH", "/bin:/usr/bin");
            if helper {
                command.ignore_hup();
            }
            let mut child = command.spawn().unwrap();
            let mut output = String::new();
            child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
            assert!(child.wait().unwrap().success());
            assert_eq!(output, "original", "helper={helper} cloexec={cloexec}");
        }
    }

    #[test]
    fn a_spawn_does_not_keep_a_registered_pipe_open_after_its_owner_drops() {
        let (mut reader, writer) = std::io::pipe().unwrap();
        let registered = register(&writer);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &format!("printf child >&{}", registered.0)]);
        assert!(command.spawn().unwrap().wait().unwrap().success());
        drop(writer);
        // Another test's child can inherit the registered descriptor and hold it until it exits.
        let (ended, end) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut received = String::new();
            reader.read_to_string(&mut received).unwrap();
            ended.send(received).unwrap();
        });
        let received = end.recv_timeout(std::time::Duration::from_secs(20)).expect("the reader never saw end of file");
        assert_eq!(received, "child");
    }

    #[test]
    fn stale_marked_descriptor_does_not_leak_a_reused_cloexec_descriptor() {
        struct Cleanup {
            raw: i32,
            _unrelated: rustix::fd::OwnedFd,
        }
        impl Drop for Cleanup {
            fn drop(&mut self) {
                crate::inherited_descriptors::forget(self.raw);
            }
        }

        let directory = tempfile::tempdir().unwrap();
        let marked_path = directory.path().join("marked");
        let unrelated_path = directory.path().join("unrelated");
        std::fs::write(&marked_path, b"").unwrap();
        std::fs::write(&unrelated_path, b"").unwrap();
        let marked_source = std::fs::File::open(&marked_path).unwrap();
        let unrelated_source = std::fs::File::open(&unrelated_path).unwrap();
        let mut min = 128;
        let cleanup = loop {
            let marked = rustix::io::fcntl_dupfd_cloexec(&marked_source, min).unwrap();
            let raw = marked.as_raw_fd();
            rustix::io::fcntl_setfd(&marked, rustix::io::FdFlags::empty()).unwrap();
            crate::inherited_descriptors::mark(raw);
            drop(marked);
            match rustix::io::fcntl_dupfd_cloexec(&unrelated_source, raw) {
                Ok(unrelated) if unrelated.as_raw_fd() == raw => {
                    break Cleanup { raw, _unrelated: unrelated };
                }
                Ok(unrelated) => {
                    crate::inherited_descriptors::forget(raw);
                    drop(unrelated);
                    min = raw + 1;
                }
                Err(_) => {
                    crate::inherited_descriptors::forget(raw);
                    min = raw + 1;
                }
            }
        };
        let script = format!("test ! -e /dev/fd/{} && printf closed", cleanup.raw);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &script]).stdout(ChildStdio::Piped);
        let mut child = command.spawn().unwrap();
        let mut output = String::new();
        child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "closed");
    }

}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod plan_tests {
    use super::{Child, ChildStdio, Command, PlannedFd, SpawnAction};
    use std::io::Read;
    use std::os::fd::AsRawFd;

    fn finish(mut child: Child) -> (std::process::ExitStatus, String) {
        let mut output = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            stdout.read_to_string(&mut output).unwrap();
        }
        let status = child.wait().unwrap();
        (status, output)
    }

    #[test]
    fn spawn_plan_keeps_child_actions_in_order() {
        let mut command = Command::new("/bin/sh");
        command
            .close_fd(0)
            .dup_fd(5, 1)
            .inherit_fd(6)
            .ignore_hup()
            .new_session();
        let actions = command.plan.actions();
        assert_eq!(actions.len(), 5);
        assert!(matches!(&actions[0], SpawnAction::Close(0)));
        match &actions[1] {
            SpawnAction::Dup2 { source: PlannedFd::Raw(5), target: 1 } => {}
            _ => panic!("expected raw dup2 second"),
        }
        match &actions[2] {
            SpawnAction::Inherit(PlannedFd::Raw(6)) => {}
            _ => panic!("expected inherit third"),
        }
        assert!(matches!(&actions[3], SpawnAction::IgnoreHup));
        assert!(matches!(&actions[4], SpawnAction::NewSession));
        #[cfg(all(target_os = "linux", target_env = "musl"))]
        assert!(!command.spawns_directly());
    }

    #[test]
    fn plan_actions_run_in_order_after_stdio() {
        let mut closed = Command::new("/bin/sh");
        closed
            .args(["-c", "test -e /dev/fd/1 && exit 0 || exit 7"])
            .stdout(ChildStdio::Piped)
            .close_fd(libc::STDOUT_FILENO);
        let (status, output) = finish(closed.spawn().unwrap());
        assert_eq!(status.code(), Some(7));
        assert_eq!(output, "");

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("stdout");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let mut duped = Command::new("/bin/sh");
        duped
            .args(["-c", "printf plan"])
            .stdout(ChildStdio::Piped)
            .dup_fd(file.as_raw_fd(), libc::STDOUT_FILENO);
        let mut child = duped.spawn().unwrap();
        let mut captured = String::new();
        child.stdout.take().unwrap().read_to_string(&mut captured).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(captured, "");
        assert_eq!(std::fs::read(&path).unwrap(), b"plan");
    }

    #[test]
    fn plan_inherit_preserves_an_explicit_descriptor() {
        let (_reader, writer) = std::io::pipe().unwrap();
        let fd = writer.as_raw_fd();
        let script = format!("test -e /dev/fd/{fd} && printf visible");
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", &script])
            .stdout(ChildStdio::Piped)
            .inherit_fd(fd);
        let (status, output) = finish(command.spawn().unwrap());
        assert!(status.success());
        assert_eq!(output, "visible");
    }

    #[test]
    fn plan_ignore_hup_survives_exec() {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "kill -HUP $$; printf survived"])
            .stdout(ChildStdio::Piped)
            .env("XSH_PLAN_ENV", "inherited")
            .ignore_hup();
        let (status, output) = finish(command.spawn().unwrap());
        assert!(status.success());
        assert_eq!(output, "survived");
        let mut env_command = Command::new("/bin/sh");
        env_command
            .args(["-c", "printf %s \"$XSH_PLAN_ENV\""])
            .stdout(ChildStdio::Piped)
            .env("XSH_PLAN_ENV", "inherited")
            .ignore_hup();
        let (status, output) = finish(env_command.spawn().unwrap());
        assert!(status.success());
        assert_eq!(output, "inherited");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod busy_executable_tests {
    use super::{Command, SignalReset};
    use std::os::unix::fs::PermissionsExt;

    fn spawn_while_written(direct: bool) {
        let directory = tempfile::tempdir().unwrap();
        let script = directory.path().join("script");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let writer = std::fs::OpenOptions::new().append(true).open(&script).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(40));
            drop(writer);
        });
        let mut command = Command::new(&script);
        if direct {
            command.reset_signals(SignalReset { signals: &[], sigpipe_ignored: true });
        }
        assert_eq!(command.spawns_directly(), direct);
        let mut child = command.spawn().expect("exec waits for the writer to close");
        assert!(child.wait().unwrap().success());
        release.join().unwrap();
    }

    #[cfg(target_env = "musl")]
    #[test]
    fn exec_of_a_file_still_open_for_writing_waits_for_the_writer_on_the_direct_route() {
        spawn_while_written(true);
    }

    #[test]
    fn exec_of_a_file_still_open_for_writing_waits_for_the_writer_on_the_standard_route() {
        spawn_while_written(false);
    }
}
