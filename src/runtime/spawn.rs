use crate::runtime::process::{ChildUsage, timeval_ns};
use std::ffi::{OsStr, OsString};
use rustix::process::{self as rprocess, Pid, Signal, WaitOptions};
use std::io;
use std::os::fd::OwnedFd;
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

pub(crate) struct Command {
    program: OsString,
    arg0: Option<OsString>,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    env: Vec<(OsString, OsString)>,
    stdio: [Option<ChildStdio>; 3],
    group: Option<libc::pid_t>,
    reset: Option<SignalReset>,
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

    /// Runs `hook` in the child before the exec, which makes the spawn fork.
    ///
    /// # Safety
    /// The hook runs between fork and exec of a multi-threaded process, so it
    /// may call only async-signal-safe functions and must not allocate.
    pub(crate) unsafe fn pre_exec(
        &mut self,
        hook: impl FnMut() -> io::Result<()> + Send + Sync + 'static,
    ) -> &mut Self {
        self.hooks.push(Box::new(hook));
        self
    }

    pub(crate) fn spawns_directly(&self) -> bool {
        direct::SUPPORTED
            && self.reset.is_some()
            && self.hooks.is_empty()
            && Path::new(&self.program).is_absolute()
            && direct::standard_descriptors_open()
    }

    pub(crate) fn spawn(self) -> io::Result<Child> {
        if self.spawns_directly() {
            return direct::spawn(self);
        }
        #[cfg(target_os = "macos")]
        let exec = {
            use std::os::unix::ffi::OsStrExt;
            let cstring = |bytes: &[u8]| std::ffi::CString::new(bytes)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nul byte in command"));
            let program = cstring(self.program.as_bytes())?;
            let args = std::iter::once(self.arg0.as_ref().unwrap_or(&self.program)).chain(&self.args)
                .map(|arg| cstring(arg.as_bytes())).collect::<io::Result<Vec<_>>>()?;
            let env = self.env.iter().map(|(name, value)| {
                let mut entry = name.as_bytes().to_vec();
                entry.push(b'=');
                entry.extend_from_slice(value.as_bytes());
                cstring(&entry)
            }).collect::<io::Result<Vec<_>>>()?;
            let argv = args.iter().map(|arg| arg.as_ptr() as usize).chain(std::iter::once(0)).collect::<Vec<_>>();
            let envp = env.iter().map(|arg| arg.as_ptr() as usize).chain(std::iter::once(0)).collect::<Vec<_>>();
            (program, args, env, argv, envp)
        };
        let mut command = std::process::Command::new(&self.program);
        if let Some(arg0) = &self.arg0 {
            command.arg0(arg0);
        }
        command.args(&self.args);
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        command.env_clear();
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        let [stdin, stdout, stderr] = self.stdio;
        if let Some(stdio) = stdin {
            command.stdin(Stdio::from(stdio));
        }
        if let Some(stdio) = stdout {
            command.stdout(Stdio::from(stdio));
        }
        if let Some(stdio) = stderr {
            command.stderr(Stdio::from(stdio));
        }
        if let Some(pgid) = self.group {
            command.process_group(pgid);
        }
        if let Some(reset) = self.reset {
            // SAFETY: signal is async-signal-safe and the closure allocates nothing.
            unsafe {
                command.pre_exec(move || {
                    reset_signal_dispositions(reset);
                    Ok(())
                });
            }
        }
        for hook in self.hooks {
            // SAFETY: `Command::pre_exec` requires the caller to uphold this.
            unsafe {
                command.pre_exec(hook);
            }
        }
        #[cfg(target_os = "macos")]
        {
            let (program, args, env, argv, envp) = exec;
            // SAFETY: execve only reads the retained C strings and null-terminated pointer arrays.
            unsafe {
                command.pre_exec(move || {
                    let _keep_alive = (&args, &env);
                    libc::execve(program.as_ptr(), argv.as_ptr().cast(), envp.as_ptr().cast());
                    Err(io::Error::last_os_error())
                });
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
        for hook in self.hooks {
            // SAFETY: `Command::pre_exec` requires the caller to uphold this.
            unsafe {
                target.pre_exec(hook);
            }
        }
    }
}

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

#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "musl")))]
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
        let Command { program, arg0, args, cwd, env, stdio, group, reset, hooks: _ } = command;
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
