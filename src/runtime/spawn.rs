use crate::runtime::process::{ChildUsage, timeval_ns};
use std::ffi::{OsStr, OsString};
use rustix::process::{self as rprocess, Pid, Signal, WaitOptions};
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

    unsafe fn borrowed(&self) -> std::os::fd::BorrowedFd<'_> {
        match self {
            Self::Raw(fd) => unsafe { std::os::fd::BorrowedFd::borrow_raw(*fd) },
            Self::Owned(fd) => fd.as_fd(),
        }
    }
}

pub(crate) enum SpawnAction {
    Close(i32),
    Dup2 { source: PlannedFd, target: i32 },
    Inherit(PlannedFd),
    IgnoreHup,
    NewSession,
}

impl SpawnAction {
    fn into_hook(self) -> ChildHook {
        match self {
            Self::Close(fd) => Box::new(move || {
                // SAFETY: close is async-signal-safe and addresses only the child's descriptor.
                unsafe {
                    rustix::io::close(fd);
                }
                Ok(())
            }),
            Self::Dup2 { source, target } => Box::new(move || {
                // SAFETY: the descriptor remains open for the child hook.
                let source = unsafe { source.borrowed() };
                duplicate_child_stdio(source, target)
            }),
            Self::Inherit(fd) => Box::new(move || {
                // SAFETY: the descriptor remains open for the child hook.
                let fd = unsafe { fd.borrowed() };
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
        }
    }
}

#[derive(Default)]
pub(crate) struct SpawnPlan {
    actions: Vec<SpawnAction>,
}

impl SpawnPlan {
    fn push(&mut self, action: SpawnAction) {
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
    fn referenced_fds(&self, fds: &mut std::collections::BTreeSet<i32>) {
        for action in &self.actions {
            match action {
                SpawnAction::Close(fd) => { fds.insert(*fd); }
                SpawnAction::Dup2 { source, target } => {
                    fds.insert(source.raw_fd());
                    fds.insert(*target);
                }
                SpawnAction::Inherit(fd) => { fds.insert(fd.raw_fd()); }
                SpawnAction::IgnoreHup | SpawnAction::NewSession => {}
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

    #[cfg(test)]
    pub(crate) fn inherit_fd(&mut self, fd: i32) -> &mut Self {
        self.plan.push(SpawnAction::Inherit(PlannedFd::Raw(fd)));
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
        let Command { program, arg0, args, cwd, env, stdio, group, reset, plan, hooks } = self;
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
    usage: Option<ChildUsage>,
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
            usage: None,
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
                    self.usage = Some(event.usage);
                    return Ok(Some(status));
                }
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// What the kernel charged to the child, once it has been reaped here.
    pub(crate) fn usage(&self) -> Option<ChildUsage> {
        self.usage
    }

    pub(crate) fn wait(&mut self) -> io::Result<ExitStatus> {
        drop(self.stdin.take());
        if let Some(status) = self.status {
            return Ok(status);
        }
        Ok(self.reap(WaitOptions::empty())?.expect("a blocking wait returns a status"))
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if let Some(status) = self.status {
            return Ok(Some(status));
        }
        self.reap(WaitOptions::NOHANG)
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
        retry_busy_executable, wait4,
    };
    use std::collections::BTreeSet;
    use std::ffi::{CStr, CString, OsStr};
    use std::io::{self, Read};
    use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::process::{ChildStderr, ChildStdin, ChildStdout};
    use rustix::process::WaitOptions;

    pub(super) const SUPPORTED: bool = true;

    pub(super) fn standard_descriptors_open() -> bool {
        (0..=libc::STDERR_FILENO).all(|fd| {
            // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
            unsafe { libc::fcntl(fd, libc::F_GETFD) >= 0 }
        })
    }

    const POSIX_SPAWN_SETSID: libc::c_int = 0x0400;
    const HELPER_MARKER_PREFIX: &[u8] = b"XSH-SPAWN-HELPER:1:";

    unsafe extern "C" {
        fn posix_spawn_file_actions_addinherit_np(
            actions: *mut libc::posix_spawn_file_actions_t,
            fd: libc::c_int,
        ) -> libc::c_int;
    }

    fn parse_helper_marker(arg0: &[u8]) -> Option<(bool, libc::c_int)> {
        let rest = arg0.strip_prefix(HELPER_MARKER_PREFIX)?;
        let mut parts = rest.split(|&byte| byte == b':');
        let flags = parts.next()?;
        let fd = parts.next()?;
        if parts.next().is_some() || flags.len() != 1 || fd.is_empty() {
            return None;
        }
        let ignore_hup = match flags[0] {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        let mut value: libc::c_int = 0;
        for &byte in fd {
            if !byte.is_ascii_digit() {
                return None;
            }
            value = value.checked_mul(10)?.checked_add(i32::from(byte - b'0'))?;
        }
        (value >= 3).then_some((ignore_hup, value))
    }

    extern "C" fn spawn_helper_init() {
        let parsed = unsafe {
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
            let Some((ignore_hup, error_fd)) = parse_helper_marker(arg0) else {
                return;
            };
            let program = *argv.add(1);
            if program.is_null() {
                return;
            }
            (
                ignore_hup,
                error_fd,
                program as *const libc::c_char,
                argv.add(2) as *const *const libc::c_char,
            )
        };
        unsafe {
            if parsed.0 {
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
            }
            let error_fd = BorrowedFd::borrow_raw(parsed.1);
            if let Ok(flags) = rustix::io::fcntl_getfd(error_fd) {
                let _ = rustix::io::fcntl_setfd(error_fd, flags | rustix::io::FdFlags::CLOEXEC);
            }
            let envp = *libc::_NSGetEnviron() as *const *const libc::c_char;
            libc::execve(parsed.2, parsed.3, envp);
            let error = *libc::__error();
            let bytes = error.to_ne_bytes();
            let _ = rustix::io::write(error_fd, &bytes);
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

    fn signal_set(signals: &[libc::c_int]) -> libc::sigset_t {
        // SAFETY: sigemptyset initializes the set before sigaddset reads it.
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            for &signal in signals {
                libc::sigaddset(&mut set, signal);
            }
            set
        }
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

    fn helper_pipe(
        stdio: &[Option<ChildStdio>; 3],
        plan: &SpawnPlan,
        inherited_fds: &[i32],
    ) -> io::Result<(OwnedFd, OwnedFd)> {
        let mut referenced = BTreeSet::from([0, 1, 2]);
        for slot in stdio {
            if let Some(ChildStdio::Fd(fd)) = slot {
                referenced.insert(fd.as_raw_fd());
            }
        }
        plan.referenced_fds(&mut referenced);
        referenced.extend(inherited_fds.iter().copied());
        let (read, write) = pipe()?;
        let read = ensure_high_cloexec(read, &referenced)?;
        let write = ensure_high_cloexec(write, &referenced)?;
        Ok((read, write))
    }

    fn append_inherited_fds(actions: &mut FileActions, inherited_fds: &[i32]) -> io::Result<()> {
        for &fd in inherited_fds {
            if fd <= 2 {
                continue;
            }
            // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
            if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(libc::EBADF) {
                    continue;
                }
                return Err(error);
            }
            // SAFETY: the actions are initialized and fd is a descriptor number.
            check(unsafe { posix_spawn_file_actions_addinherit_np(&mut actions.0, fd) })?;
        }
        Ok(())
    }

    fn append_plan_actions(
        actions: &mut FileActions,
        plan: &SpawnPlan,
        use_helper: bool,
    ) -> io::Result<()> {
        for action in plan.actions() {
            match action {
                SpawnAction::Close(fd) => {
                    // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
                    let flags = unsafe { libc::fcntl(*fd, libc::F_GETFD) };
                    if flags < 0 {
                        let error = io::Error::last_os_error();
                        if error.raw_os_error() != Some(libc::EBADF) {
                            return Err(error);
                        }
                    } else {
                        // SAFETY: the actions are initialized and fd is a descriptor number.
                        check(unsafe { libc::posix_spawn_file_actions_addclose(&mut actions.0, *fd) })?;
                    }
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
            }
        }
        Ok(())
    }

    fn spawn_modes(command: Command, use_helper: bool) -> io::Result<Child> {
        let Command { program, arg0, args, cwd, env, stdio, group, reset, plan, hooks } = command;
        if !hooks.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "closure child hooks have no direct route",
            ));
        }
        let inherited_fds = crate::inherited_descriptors::snapshot();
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
        let cwd = cwd.as_deref().map(|cwd| c_string(cwd.as_os_str())).transpose()?;
        let (launch_program, argv_storage, error_pipe) = if use_helper {
            let executable = std::env::current_exe()?;
            let launch_program = c_string(executable.as_os_str())?;
            let (error_read, error_write) = helper_pipe(&stdio, &plan, &inherited_fds)?;
            let marker = format!(
                "XSH-SPAWN-HELPER:1:{}:{}",
                u8::from(plan.has_ignore_hup()),
                error_write.as_raw_fd()
            );
            let mut argv_storage = Vec::with_capacity(target_argv_storage.len() + 2);
            argv_storage.push(c_string(OsStr::new(&marker))?);
            argv_storage.push(c_string(&program)?);
            argv_storage.extend(target_argv_storage);
            (launch_program, argv_storage, Some((error_read, error_write)))
        } else {
            (c_string(&program)?, target_argv_storage, None)
        };
        let (error_read, error_write) = match error_pipe {
            Some((read, write)) => (Some(read), Some(write)),
            None => (None, None),
        };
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
        let mut flags = libc::POSIX_SPAWN_SETSIGDEF | libc::POSIX_SPAWN_CLOEXEC_DEFAULT;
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
        if let Some(pgid) = group {
            flags |= libc::POSIX_SPAWN_SETPGROUP;
            // SAFETY: the attributes were initialized.
            check(unsafe { libc::posix_spawnattr_setpgroup(&mut attributes.0, pgid) })?;
        }
        // SAFETY: the attributes were initialized.
        check(unsafe { libc::posix_spawnattr_setflags(&mut attributes.0, flags as _) })?;

        append_inherited_fds(&mut actions, &inherited_fds)?;
        let mut child_ends: Vec<OwnedFd> = Vec::new();
        let mut parent_ends: [Option<OwnedFd>; 3] = [None, None, None];
        for (target, choice) in stdio.into_iter().enumerate() {
            let target = target as libc::c_int;
            match choice {
                None | Some(ChildStdio::Inherit) => {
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
        append_plan_actions(&mut actions, &plan, use_helper)?;
        if let Some(error_write) = &error_write {
            // SAFETY: the actions are initialized and error_write outlives the spawn.
            check(unsafe { posix_spawn_file_actions_addinherit_np(&mut actions.0, error_write.as_raw_fd()) })?;
        }
        if let Some(cwd) = &cwd {
            // SAFETY: the actions were initialized and the path outlives the spawn.
            check(unsafe { libc::posix_spawn_file_actions_addchdir_np(&mut actions.0, cwd.as_ptr()) })?;
        }

        let mut pid: libc::pid_t = 0;
        retry_busy_executable(|| {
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
            check(code)
        })?;
        drop(error_write);
        drop(child_ends);

        if let Some(error_read) = error_read {
            let mut error = Vec::new();
            std::fs::File::from(error_read).read_to_end(&mut error)?;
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

        let [stdin, stdout, stderr] = parent_ends;
        Ok(Child {
            pid: pid as u32,
            stdin: stdin.map(ChildStdin::from),
            stdout: stdout.map(ChildStdout::from),
            stderr: stderr.map(ChildStderr::from),
            status: None,
            usage: None,
        })
    }

    pub(super) fn spawn(command: Command) -> io::Result<Child> {
        if command.plan.has_ignore_hup() {
            spawn_modes(command, true)
        } else {
            spawn_modes(command, false)
        }
    }

    pub(super) fn spawn_residual(command: Command) -> io::Result<Child> {
        spawn_modes(command, true)
    }
}

#[cfg(all(target_os = "linux", target_env = "musl"))]
mod direct {
    use super::{Child, ChildStdio, Command, SignalReset};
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

    fn signal_set(signals: &[libc::c_int]) -> libc::sigset_t {
        // SAFETY: sigemptyset initializes the set before sigaddset reads it.
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut set);
            for &signal in signals {
                libc::sigaddset(&mut set, signal);
            }
            set
        }
    }

    pub(super) fn spawn(command: Command) -> io::Result<Child> {
        let Command { program, arg0, args, cwd, env, stdio, group, reset, plan: _, hooks: _ } = command;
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
        let mut flags = libc::POSIX_SPAWN_SETSIGDEF;
        #[cfg(target_os = "macos")]
        { flags |= libc::POSIX_SPAWN_CLOEXEC_DEFAULT; }
        #[cfg(not(target_os = "macos"))]
        { flags |= libc::POSIX_SPAWN_SETSIGMASK; }

        let mut default_signals = signals.to_vec();
        if !sigpipe_ignored {
            default_signals.push(libc::SIGPIPE);
        }
        let defaults = signal_set(&default_signals);
        // SAFETY: the attributes were initialized and the signal set is valid.
        check(unsafe { libc::posix_spawnattr_setsigdefault(&mut attributes.0, &defaults) })?;
        #[cfg(not(target_os = "macos"))]
        {
            let empty_mask = signal_set(&[]);
            // SAFETY: the attributes were initialized and the signal set is valid.
            check(unsafe { libc::posix_spawnattr_setsigmask(&mut attributes.0, &empty_mask) })?;
        }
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
            usage: None,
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
    fn direct_spawn_inherits_the_thread_signal_mask() {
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
        assert!(child.wait().unwrap().success());
        assert_eq!(output, "retained");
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
