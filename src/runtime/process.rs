use crate::runtime::cgroup::{self, CgroupError, CgroupScope};
use crate::runtime::spawn::{WaitEvent, wait4};
use crate::runtime::value::{ErrorContext, RunError, Value};
use rustc_hash::FxHashMap;
use rustix::{event as revent, fs as rfs, io as rio, process as rprocess, stdio, termios};
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io;
use std::num::NonZeroI32;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use crate::runtime::spawn::{Child, ChildStdio, Command, SignalReset};
use std::process::ChildStdout;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

pub const CAPTURE_LIMIT: usize = 16 * 1024 * 1024;
const CANCELLATION_GRACE: Duration = Duration::from_millis(150);
pub(crate) const WAIT_POLL: Duration = Duration::from_millis(10);
pub(crate) const IDLE_WAIT_POLL: Duration = Duration::from_millis(100);
static PRIMARY_SIGNAL: AtomicI32 = AtomicI32::new(0);
static ESCALATION_SIGNAL: AtomicI32 = AtomicI32::new(0);
static CHILD_STATUS_AUTHORITY: OnceLock<Mutex<ChildStatusAuthority>> = OnceLock::new();

/// Whether SIGPIPE is ignored as far as scripts and the processes they start
/// are concerned. The runtime itself always ignores SIGPIPE so that a closed
/// pipe surfaces as a write error, which makes the process's real disposition
/// useless for either purpose. This flag holds the disposition the process was
/// started with until a script sets another with `process.set_signal_action`.
static SIGPIPE_IGNORED: AtomicBool = AtomicBool::new(true);

// std sets SIGPIPE to SIG_IGN before `main`, so the disposition the process
// inherited can only be read from a constructor.
#[cfg(any(target_os = "linux", target_os = "macos"))]
extern "C" fn record_startup_sigpipe_disposition() {
    let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
    if unsafe { libc::sigaction(libc::SIGPIPE, std::ptr::null(), &mut current) } == 0 {
        SIGPIPE_IGNORED.store(current.sa_sigaction == libc::SIG_IGN, Ordering::Relaxed);
    }
}

#[cfg(target_os = "linux")]
#[used]
#[unsafe(link_section = ".init_array")]
static RECORD_STARTUP_SIGPIPE_DISPOSITION: extern "C" fn() = record_startup_sigpipe_disposition;

#[cfg(target_os = "macos")]
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static RECORD_STARTUP_SIGPIPE_DISPOSITION: extern "C" fn() = record_startup_sigpipe_disposition;

pub(crate) fn sigpipe_ignored() -> bool {
    SIGPIPE_IGNORED.load(Ordering::Relaxed)
}

pub(crate) fn set_sigpipe_ignored(ignored: bool) {
    SIGPIPE_IGNORED.store(ignored, Ordering::Relaxed);
}

/// Gives a child the SIGPIPE disposition scripts see. Async-signal-safe, so it
/// may run between fork and exec.
pub(crate) fn apply_sigpipe_disposition_to_child() {
    let disposition = if sigpipe_ignored() { libc::SIG_IGN } else { libc::SIG_DFL };
    unsafe {
        libc::signal(libc::SIGPIPE, disposition);
    }
}

/// Observe this process's current post-exec resident-set high-water mark, in bytes.
///
/// This is a Linux-only, best-effort snapshot of the fixed `/proc/self/status`
/// kernel record. It is not the final process peak or an observation of child
/// processes. Unavailable, malformed or oversized records return `None`.
pub(crate) fn own_post_exec_peak_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        read_vmhwm(std::fs::File::open("/proc/self/status").ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn read_vmhwm(reader: impl io::Read) -> Option<u64> {
    use std::io::Read;
    const MAX_STATUS_BYTES: usize = 64 * 1024;
    let mut status = String::new();
    reader.take((MAX_STATUS_BYTES + 1) as u64).read_to_string(&mut status).ok()?;
    if status.len() > MAX_STATUS_BYTES {
        return None;
    }
    parse_vmhwm(&status)
}

#[cfg(any(target_os = "linux", test))]
fn parse_vmhwm(status: &str) -> Option<u64> {
    let mut fields = status.lines().filter_map(|line| line.strip_prefix("VmHWM:"));
    let mut words = fields.next()?.split_ascii_whitespace();
    let digits = words.next()?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let kibibytes = digits.parse::<u64>().ok()?;
    if words.next()? != "kB" || words.next().is_some() || fields.next().is_some() {
        return None;
    }
    kibibytes.checked_mul(1024)
}

#[cfg(test)]
mod own_peak_rss_tests {
    use super::read_vmhwm;

    #[test]
    fn vmhwm_requires_an_exact_unique_field_and_checked_units() {
        assert_eq!(read_vmhwm("VmRSS: 24 kB\nVmHWM:\t32 kB\n".as_bytes()), Some(32768));
        for status in [
            "", "VmRSS: 32 kB\n", "NotVmHWM: 32 kB\n", "VmHWM: -1 kB\n", "VmHWM: +1 kB\n",
            "VmHWM: 32 MB\n", "VmHWM: 32 kB extra\n", "VmHWM: 32 kB\nVmHWM: 32 kB\n",
            "VmHWM: 18446744073709551615 kB\n",
        ] {
            assert_eq!(read_vmhwm(status.as_bytes()), None, "{status}");
        }
    }

    #[test]
    fn vmhwm_refuses_truncated_and_non_utf8_records() {
        let mut status = b"VmHWM: 32 kB\n".to_vec();
        status.resize(64 * 1024, b'x');
        assert_eq!(read_vmhwm(status.as_slice()), Some(32768));
        status.push(b'x');
        assert_eq!(read_vmhwm(status.as_slice()), None);
        assert_eq!(read_vmhwm(b"VmHWM: 32 kB\n\xff".as_slice()), None);
    }
}

pub fn install_cancellation_signal_handlers() -> io::Result<SignalHandlerGuard> {
    restore_default_sigchld()?;
    SignalHandlerGuard::install_many_preserving_ignored(&[libc::SIGINT, libc::SIGTERM])
}

/// An ignored SIGCHLD makes the kernel discard children's exit statuses, so
/// every wait fails with ECHILD and the runtime cannot observe the processes
/// it starts. A parent that ignores SIGCHLD (`trap '' CHLD`) is inherited
/// across exec, so the runtime takes back the default action, which also
/// keeps what its children inherit well defined.
fn restore_default_sigchld() -> io::Result<()> {
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = libc::SIG_DFL;
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
    }
    set_sigchld_action(&action)
}

pub(crate) fn set_sigchld_action(action: &libc::sigaction) -> io::Result<()> {
    change_process_signal_action(libc::SIGCHLD, action, None)
}

fn begin_child_launch() -> io::Result<MutexGuard<'static, ChildStatusAuthority>> {
    let mut authority = child_status_authority();
    authority.refresh_status_retention()?;
    Ok(authority)
}

fn begin_waitable_child_launch() -> io::Result<MutexGuard<'static, ChildStatusAuthority>> {
    let authority = begin_child_launch()?;
    if !authority.retains_status {
        return Err(io::Error::from_raw_os_error(libc::ECHILD));
    }
    Ok(authority)
}

pub(crate) struct ChildStatusRetention {
    _authority: MutexGuard<'static, ChildStatusAuthority>,
}

pub(crate) fn retain_child_status() -> io::Result<ChildStatusRetention> {
    begin_waitable_child_launch().map(|authority| ChildStatusRetention { _authority: authority })
}

fn signal_action_retains_child_status(action: &libc::sigaction) -> bool {
    action.sa_sigaction != libc::SIG_IGN && action.sa_flags & libc::SA_NOCLDWAIT == 0
}

fn child_status_authority() -> MutexGuard<'static, ChildStatusAuthority> {
    CHILD_STATUS_AUTHORITY
        .get_or_init(|| Mutex::new(ChildStatusAuthority::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn wait_any_child_nohang(
) -> io::Result<Option<(rprocess::Pid, rprocess::WaitStatus)>> {
    let mut authority = child_status_authority();
    authority.refresh_status_retention()?;
    let waited = rprocess::wait(rprocess::WaitOptions::NOHANG).map_err(io::Error::from)?;
    if let Some((pid, _)) = &waited {
        authority.invalidate_pid(pid.as_raw_pid() as u32);
    }
    Ok(waited)
}

/// Reaps every child that has ended, except those whose status a live handle
/// or capture still waits for. `children` lists the children of this process
/// and is asked only when one has ended.
pub(crate) fn reap_unowned_children(
    children: impl FnOnce() -> io::Result<Vec<i32>>,
) -> io::Result<Vec<(rprocess::Pid, rprocess::WaitStatus)>> {
    let mut authority = child_status_authority();
    authority.refresh_status_retention()?;
    let mut reaped = Vec::new();
    if a_child_has_ended()? {
        for pid in children()? {
            if !authority.owns(pid) {
                reaped.extend(reap_ended_child(pid)?);
            }
        }
    }
    Ok(reaped)
}

fn a_child_has_ended() -> io::Result<bool> {
    let options = rprocess::WaitIdOptions::EXITED | rprocess::WaitIdOptions::NOHANG | rprocess::WaitIdOptions::NOWAIT;
    match rprocess::waitid(rprocess::WaitId::All, options) {
        // There are no children.
        Err(rio::Errno::CHILD) => Ok(false),
        ended => Ok(ended?.is_some()),
    }
}

fn reap_ended_child(pid: i32) -> io::Result<Option<(rprocess::Pid, rprocess::WaitStatus)>> {
    // Without a pid, `waitpid` would take any child.
    let Some(pid) = rprocess::Pid::from_raw(pid) else {
        return Ok(None);
    };
    match rprocess::waitpid(Some(pid), rprocess::WaitOptions::NOHANG) {
        // It is no longer a child: something else waited for it.
        Err(rio::Errno::CHILD) => Ok(None),
        waited => waited.map_err(io::Error::from),
    }
}

struct ChildStatusAuthority {
    epoch: u64,
    retains_status: bool,
    identities: FxHashMap<u32, ChildIdentityRegistration>,
}

struct ChildIdentityRegistration {
    valid: Weak<AtomicBool>,
    stream: bool,
}

impl ChildStatusAuthority {
    fn new() -> Self {
        Self {
            epoch: 0,
            retains_status: true,
            identities: FxHashMap::default(),
        }
    }

    fn update_status_retention(&mut self, retains_status: bool) {
        if self.retains_status && !retains_status {
            self.epoch = self.epoch.wrapping_add(1);
            for identity in self.identities.values().filter_map(|entry| entry.valid.upgrade()) {
                identity.store(false, Ordering::Release);
            }
            self.identities.clear();
        }
        self.retains_status = retains_status;
    }

    fn check_signal_action(&self, action: &libc::sigaction) -> io::Result<()> {
        // Pending reaping keeps its clone of a stream or timed capture's identity,
        // so the guard outlives the caller if the child still needs collecting.
        if !signal_action_retains_child_status(action)
            && self.identities.values().any(|entry| entry.stream && entry.valid.strong_count() != 0)
        {
            return Err(io::Error::from_raw_os_error(libc::EBUSY));
        }
        Ok(())
    }

    fn register(&mut self, pid: u32, stream: bool) -> TimedChildIdentity {
        self.identities.retain(|_, entry| entry.valid.strong_count() != 0);
        self.invalidate_pid(pid);
        let valid = Arc::new(AtomicBool::new(self.retains_status));
        self.identities.insert(
            pid,
            ChildIdentityRegistration { valid: Arc::downgrade(&valid), stream },
        );
        TimedChildIdentity {
            pid,
            epoch: self.epoch,
            valid,
        }
    }

    fn is_valid(&self, identity: &TimedChildIdentity) -> bool {
        self.retains_status
            && self.epoch == identity.epoch
            && identity.valid.load(Ordering::Acquire)
    }

    fn refresh_status_retention(&mut self) -> io::Result<()> {
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        if unsafe { libc::sigaction(libc::SIGCHLD, std::ptr::null(), &mut action) } != 0 {
            return Err(io::Error::last_os_error());
        }
        self.update_status_retention(signal_action_retains_child_status(&action));
        Ok(())
    }

    fn owns(&self, pid: i32) -> bool {
        self.identities
            .get(&(pid as u32))
            .and_then(|entry| entry.valid.upgrade())
            .is_some_and(|valid| valid.load(Ordering::Acquire))
    }

    fn invalidate_pid(&mut self, pid: u32) {
        if let Some(identity) = self.identities.remove(&pid).and_then(|entry| entry.valid.upgrade()) {
            identity.store(false, Ordering::Release);
        }
    }

    fn invalidate_identity(&mut self, identity: &TimedChildIdentity) {
        let matches = self
            .identities
            .get(&identity.pid)
            .and_then(|entry| entry.valid.upgrade())
            .is_some_and(|active| Arc::ptr_eq(&active, &identity.valid));
        if matches {
            self.identities.remove(&identity.pid);
        }
        identity.valid.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub(crate) struct TimedChildIdentity {
    pid: u32,
    epoch: u64,
    valid: Arc<AtomicBool>,
}

impl TimedChildIdentity {
    fn signal_group_checked(&self, group: ProcessGroup, signal: i32) -> Result<bool, RunError> {
        let mut authority = child_status_authority();
        authority
            .refresh_status_retention()
            .map_err(map_wait_error)?;
        if !authority.is_valid(self) {
            return Ok(false);
        }
        signal_process_group_checked(group, signal)?;
        Ok(true)
    }

    fn signal_process_checked(&self, signal: i32) -> Result<bool, RunError> {
        let mut authority = child_status_authority();
        authority
            .refresh_status_retention()
            .map_err(map_wait_error)?;
        if !authority.is_valid(self) {
            return Ok(false);
        }
        signal_process_checked(self.pid, signal)?;
        Ok(true)
    }

    pub(crate) fn signal_group(&self, group: ProcessGroup, signal: i32) -> bool {
        self.signal_for_cancellation(group, signal)
    }

    fn is_valid(&self) -> bool {
        let mut authority = child_status_authority();
        authority.refresh_status_retention().is_ok() && authority.is_valid(self)
    }

    fn observe(&self) -> Result<ChildIdentityObservation, RunError> {
        let pid = rprocess::Pid::from_raw(self.pid as i32)
            .ok_or_else(|| RunError::new("io", "child pid is out of range"))?;
        let mut authority = child_status_authority();
        authority
            .refresh_status_retention()
            .map_err(map_wait_error)?;
        if !authority.is_valid(self) {
            return Ok(ChildIdentityObservation::Lost);
        }
        self.observe_waitable(pid, &mut authority)
    }

    fn observe_waitable(
        &self,
        pid: rprocess::Pid,
        authority: &mut ChildStatusAuthority,
    ) -> Result<ChildIdentityObservation, RunError> {
        loop {
            match rprocess::waitid(
                rprocess::WaitId::Pid(pid),
                rprocess::WaitIdOptions::NOHANG
                    | rprocess::WaitIdOptions::EXITED
                    | rprocess::WaitIdOptions::NOWAIT,
            ) {
                Ok(Some(status)) => {
                    return Ok(if status.exited() || status.killed() || status.dumped() {
                        ChildIdentityObservation::Exited
                    } else {
                        ChildIdentityObservation::Running
                    });
                }
                Ok(None) => return Ok(ChildIdentityObservation::Running),
                Err(rustix::io::Errno::INTR) => {}
                Err(rustix::io::Errno::CHILD) => {
                    authority.invalidate_identity(self);
                    return Ok(ChildIdentityObservation::Lost);
                }
                Err(error) => return Err(map_wait_error(io::Error::from(error))),
            }
        }
    }

    fn signal_for_cancellation(&self, group: ProcessGroup, signal: i32) -> bool {
        signal_owned_children(std::slice::from_ref(self), group, signal)
    }

    fn poll_exit(&self) -> Result<Option<ChildExit>, RunError> {
        match self.poll_managed_wait(rprocess::WaitOptions::NOHANG)? {
            ChildWait::Event(event) if wifexited(event.status) || wifsignaled(event.status) => {
                Ok(Some((std::process::ExitStatus::from_raw(event.status), Some(event.usage))))
            }
            ChildWait::Running | ChildWait::Event(_) => Ok(None),
            ChildWait::OwnershipLost => {
                Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)))
            }
        }
    }

    fn poll_wait(
        &self,
        flags: rprocess::WaitOptions,
    ) -> Result<ChildWait, RunError> {
        let pid = rprocess::Pid::from_raw(self.pid as i32)
            .ok_or_else(|| RunError::new("io", "child pid is out of range"))?;
        let mut authority = child_status_authority();
        authority
            .refresh_status_retention()
            .map_err(map_wait_error)?;
        if !authority.is_valid(self) {
            return Ok(ChildWait::OwnershipLost);
        }
        self.wait4_locked(pid, flags, &mut authority)
    }

    fn poll_managed_wait(&self, flags: rprocess::WaitOptions) -> Result<ChildWait, RunError> {
        let pid = rprocess::Pid::from_raw(self.pid as i32)
            .ok_or_else(|| RunError::new("io", "child pid is out of range"))?;
        let mut authority = child_status_authority();
        if authority.identities.get(&self.pid).is_some_and(|registered| {
            !std::ptr::eq(registered.valid.as_ptr(), Arc::as_ptr(&self.valid))
        }) {
            return Ok(ChildWait::OwnershipLost);
        }
        // Keep the legacy kernel wait for ordinary managed children even if
        // a temporary nonretaining SIGCHLD disposition revoked signal rights.
        // A missing registration is not proof of identity: this path grants
        // no signal authority and must not re-register or revalidate the pid.
        self.wait4_locked(pid, flags, &mut authority)
    }

    fn wait4_locked(
        &self,
        pid: rprocess::Pid,
        flags: rprocess::WaitOptions,
        authority: &mut ChildStatusAuthority,
    ) -> Result<ChildWait, RunError> {
        loop {
            match wait4(pid.as_raw_nonzero().get(), flags) {
                Ok(None) => return Ok(ChildWait::Running),
                Ok(Some(event)) if event.pid == pid => {
                    if wifexited(event.status) || wifsignaled(event.status) {
                        authority.invalidate_identity(self);
                    }
                    return Ok(ChildWait::Event(event));
                }
                Ok(Some(_)) => {}
                Err(rustix::io::Errno::INTR) => {}
                Err(rustix::io::Errno::CHILD) => {
                    authority.invalidate_identity(self);
                    return Ok(ChildWait::OwnershipLost);
                }
                Err(error) => return Err(map_wait_error(io::Error::from(error))),
            }
        }
    }
}

type ChildExit = (std::process::ExitStatus, Option<ChildUsage>);

/// Cancel an owned group and each of its direct children that has left it.
/// A child's destination group is never signalled. The group is signalled only
/// while its leader is a verified, unreaped member, because that status keeps
/// the leader's pid, and so the group id, from being recycled during delivery.
/// Returns whether any child was authenticated, not whether a signal was
/// accepted or a child exited.
fn signal_owned_children<M: Borrow<TimedChildIdentity>>(
    members: &[M],
    group: ProcessGroup,
    signal: i32,
) -> bool {
    let mut authority = child_status_authority();
    if authority.refresh_status_retention().is_err() {
        return false;
    }
    let mut verified = Vec::with_capacity(members.len());
    for identity in members.iter().map(Borrow::borrow) {
        let Some(pid) = rprocess::Pid::from_raw(identity.pid as i32) else { continue; };
        if !authority.is_valid(identity) {
            continue;
        }
        match identity.observe_waitable(pid, &mut authority) {
            Ok(ChildIdentityObservation::Running) => verified.push((pid, true)),
            Ok(ChildIdentityObservation::Exited) => verified.push((pid, false)),
            Ok(ChildIdentityObservation::Lost) | Err(_) => {}
        }
    }
    let owns_group = !group.pid_only
        && verified.iter().any(|(pid, _)| pid.as_raw_pid() == group.pgid);

    // Membership and group delivery are not atomic. Require both checks
    // before sending an ordinary signal directly to avoid duplicates for
    // stable membership and the observed move back into the group. Always
    // send SIGKILL directly as well; it is idempotent and closes the race.
    let needs_direct = |pid: rprocess::Pid| {
        !owns_group
            || signal == libc::SIGKILL
            || process_group_of(pid.as_raw_pid()).is_ok_and(|pgid| pgid != group.pgid)
    };
    let authenticated = !verified.is_empty();
    verified.retain(|&(pid, running)| running && needs_direct(pid));
    if owns_group {
        group.signal(signal);
    }
    for (pid, _) in verified {
        if needs_direct(pid) {
            let _ = signal_process_checked(pid.as_raw_pid() as u32, signal);
        }
    }
    authenticated
}

pub fn install_interactive_signal_handlers() -> io::Result<SignalHandlerGuard> {
    SignalHandlerGuard::ignore_many(&[
        libc::SIGTSTP,
        libc::SIGTTIN,
        libc::SIGTTOU,
        libc::SIGQUIT,
        libc::SIGPIPE,
        libc::SIGINT,
    ])
}

pub fn initialize_interactive_process_group() -> io::Result<Option<InteractiveProcessGroupGuard>> {
    let fd = libc::STDIN_FILENO;
    if !termios::isatty(stdio::stdin()) {
        return Ok(None);
    }
    let previous = match termios::tcgetpgrp(stdio::stdin()) {
        Ok(pid) => pid.as_raw_pid(),
        Err(error) => {
            let error = io::Error::from(error);
            if matches!(error.raw_os_error(), Some(libc::ENOTTY)) {
                return Ok(None);
            }
            return Err(error);
        }
    };

    let pid = rprocess::getpid();
    let current = rprocess::getpgrp();
    if current != pid
        && let Err(error) = rprocess::setpgid(None, None)
    {
        let error = io::Error::from(error);
        if !is_benign_setpgid_race(&error) {
            return Err(error);
        }
    }
    let shell_pgid = rprocess::getpgrp().as_raw_pid();
    tcsetpgrp_ignoring_ttou(fd, shell_pgid)?;
    Ok(Some(InteractiveProcessGroupGuard {
        fd,
        previous,
        shell_pgid,
    }))
}

/// Clears prior signal state before the owner starts an independent cancellation epoch.
/// Call this before installing handlers or preparing a new run, never after a
/// handler may have recorded a signal for the active run.
pub fn clear_cancellation_request() {
    PRIMARY_SIGNAL.store(0, Ordering::SeqCst);
    ESCALATION_SIGNAL.store(0, Ordering::SeqCst);
}

#[cfg(feature = "native-lex")]
/// Whether a cancellation signal has been recorded for the active run.
#[inline(always)]
pub(crate) fn primary_signal_recorded() -> bool {
    PRIMARY_SIGNAL.load(Ordering::SeqCst) != 0
}

pub fn cancellation_requested_signal() -> Option<i32> {
    signal_snapshot().primary
}

pub fn cancellation_escalated_signal() -> Option<i32> {
    signal_snapshot().escalation
}

#[inline]
pub(crate) fn signal_snapshot() -> SignalSnapshot {
    SignalSnapshot {
        primary: match PRIMARY_SIGNAL.load(Ordering::SeqCst) {
            0 => None,
            signal => Some(signal),
        },
        escalation: match ESCALATION_SIGNAL.load(Ordering::SeqCst) {
            0 => None,
            signal => Some(signal),
        },
    }
}

pub(crate) fn install_hook_signal_handler(signal: i32) -> io::Result<Option<SignalHandlerGuard>> {
    let guard = SignalHandlerGuard::install_many_preserving_ignored(&[signal])?;
    Ok((!guard.previous.is_empty()).then_some(guard))
}

/// Whether `signal` still reaches the hook handler. A script can replace that
/// handler with `process.set_signal_action` while its hook stays registered.
pub(crate) fn hook_signal_handler_is_installed(signal: i32) -> bool {
    let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: a null new action only queries the current one into `current`.
    unsafe { libc::sigaction(signal, std::ptr::null(), &mut current) == 0
        && current.sa_sigaction == handle_cancellation_signal as *const () as usize }
}

extern "C" fn handle_cancellation_signal(signal: i32) {
    record_signal(signal);
}

pub(crate) fn record_signal(signal: i32) {
    if PRIMARY_SIGNAL
        .compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        let _ = ESCALATION_SIGNAL.compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst);
    }
    ring_signal_wake();
}

/// Whether a pending signal belongs to the whole process or to the thread
/// that blocked it. On a Linux kernel a process-directed signal that every
/// thread blocks waits in the shared pending set, and the first thread to
/// unblock it receives it before its `sigprocmask` call returns. XNU attaches
/// such a signal to the thread that blocked it (the joining thread) and leaves
/// it there when another thread unblocks the signal, so the joining thread has
/// to consume and re-raise it for a blocking worker to see it. A `sigwait` on
/// the joining thread is only safe on XNU: on a shared-pending kernel the
/// worker can take the signal between `sigpending` and `sigwait`, and the
/// joining thread blocks forever. That includes an apple-darwin binary run on
/// a Linux kernel (Darling), whose `sigpending` emulation also hides shared
/// pending signals from every thread but the main one, so asking a spawned
/// thread's `sigpending` cannot tell the kernels apart. This probe decides
/// once per process, before the script's worker starts, by observing whether
/// a thread that unblocks a pending signal receives it.
#[cfg(target_os = "macos")]
pub(crate) fn pending_signals_are_shared() -> bool {
    static SHARED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SHARED.get_or_init(probe_pending_signals_shared)
}

#[cfg(target_os = "macos")]
fn probe_pending_signals_shared() -> bool {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    // The thread the probe's handler ran on.
    static RECEIVED: AtomicUsize = AtomicUsize::new(0);

    extern "C" fn record(_: libc::c_int) {
        // SAFETY: pthread_self is async-signal-safe and takes no arguments.
        RECEIVED.store(unsafe { libc::pthread_self() } as usize, Ordering::SeqCst);
    }

    // SIGURG has no hook and its default action ignores the signal; no script
    // code has run yet.
    let signal = libc::SIGURG;
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = record as *const () as usize;
    // SAFETY: action is initialized storage and the mask is emptied before use.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    let mut previous_action: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: action and previous_action are live and signal is a valid
    // catchable signal.
    if unsafe { libc::sigaction(signal, &action, &mut previous_action) } != 0 {
        return false;
    }
    let mut selected: libc::sigset_t = unsafe { std::mem::zeroed() };
    let mut previous_mask: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: selected and previous_mask are initialized and writable.
    let blocked = unsafe {
        libc::sigemptyset(&mut selected);
        libc::sigaddset(&mut selected, signal);
        libc::pthread_sigmask(libc::SIG_BLOCK, &selected, &mut previous_mask) == 0
    };
    if !blocked {
        // SAFETY: previous_action came from sigaction for this signal.
        unsafe { libc::sigaction(signal, &previous_action, std::ptr::null_mut()) };
        return false;
    }
    let shared = std::thread::scope(|scope| {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel::<()>();
        let probe = scope.spawn(move || {
            let _ = ready_tx.send(());
            if go_rx.recv().is_err() {
                return false;
            }
            // SAFETY: selected is initialized and the call applies to this
            // thread, which inherited the blocked set.
            unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &selected, std::ptr::null_mut()) };
            // A shared-pending kernel delivers the pending signal to this
            // thread before `pthread_sigmask` returns; a thread-private one
            // leaves it on the thread that blocked it.
            // SAFETY: pthread_self is async-signal-safe and takes no arguments.
            RECEIVED.load(Ordering::SeqCst) == unsafe { libc::pthread_self() } as usize
        });
        let _ = ready_rx.recv();
        // SAFETY: signal is a valid signal number and the target is this process.
        unsafe {
            let _ = rustix::process::kill_process(
                rustix::process::getpid(),
                rustix::process::Signal::from_raw_unchecked(signal),
            );
        }
        let _ = go_tx.send(());
        probe.join().unwrap_or(false)
    });
    // Drain the signal if the kernel left it pending on this thread, then
    // restore this thread's mask and the signal's disposition.
    // SAFETY: selected and previous_mask are initialized, previous_action came
    // from sigaction, and both calls apply to this thread.
    unsafe {
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &selected, std::ptr::null_mut());
        libc::pthread_sigmask(libc::SIG_SETMASK, &previous_mask, std::ptr::null_mut());
        libc::sigaction(signal, &previous_action, std::ptr::null_mut());
    }
    shared
}

/// Blocks every signal on a thread that only waits for a worker, so the
/// kernel delivers each process-directed signal to the worker: a signal the
/// worker sends to its own process is then recorded before `kill` returns.
pub(crate) struct SignalsRoutedToWorker(libc::sigset_t);

impl SignalsRoutedToWorker {
    pub(crate) fn on_this_thread() -> Self {
        // SAFETY: both sets are initialized before use and the mask only
        // changes for the calling thread.
        unsafe {
            let mut blocked: libc::sigset_t = std::mem::zeroed();
            let mut previous: libc::sigset_t = std::mem::zeroed();
            libc::sigfillset(&mut blocked);
            libc::pthread_sigmask(libc::SIG_BLOCK, &blocked, &mut previous);
            Self(previous)
        }
    }

    pub(crate) fn join<R: Send>(
        &self,
        worker: std::thread::ScopedJoinHandle<'_, R>,
        progress: &WorkerProgress,
    ) -> std::thread::Result<R> {
        #[cfg(all(target_os = "linux", any(feature = "allocator-bun", feature = "crabc-idle")))]
        release_free_memory(progress);
        #[cfg(not(all(target_os = "linux", any(feature = "allocator-bun", feature = "crabc-idle"))))]
        let _ = progress;
        #[cfg(target_os = "macos")]
        while !worker.is_finished() {
            self.relay_pending_signals();
            std::thread::sleep(Duration::from_millis(1));
        }
        worker.join()
    }

    /// Consumes each pending signal on this thread and re-raises it to the
    /// process, so a kernel that keeps a pending signal attached to the thread
    /// that blocked it delivers the signal again once the worker unblocks it.
    /// This relay is only correct where pending signals are thread-private
    /// (XNU): where they are shared by the process (a Linux kernel), the kernel
    /// itself delivers a pending signal to the worker when it unblocks, and a
    /// `sigwait` here can lose the race with that delivery and block forever.
    /// `relay_pending_signals` asks `pending_signals_are_shared` first.
    #[cfg(target_os = "macos")]
    fn relay_thread_pending_signals(&self) {
        // SAFETY: sigpending initializes the set before sigismember reads it,
        // sigwait consumes only a signal sigismember reported pending on this
        // thread and returns that valid signal number, and kill targets this
        // process.
        unsafe {
            let mut pending: libc::sigset_t = std::mem::zeroed();
            if libc::sigpending(&mut pending) != 0 {
                return;
            }
            // Darwin defines NSIG as 32, counting the unused signal 0.
            for signal in 1..32 {
                if libc::sigismember(&pending, signal) != 1 {
                    continue;
                }
                let mut selected: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut selected);
                libc::sigaddset(&mut selected, signal);
                let mut received = 0;
                if libc::sigwait(&selected, &mut received) == 0 && received == signal {
                    let _ = rustix::process::kill_process(
                        rustix::process::getpid(),
                        rustix::process::Signal::from_raw_unchecked(received),
                    );
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn relay_pending_signals(&self) {
        self.relay_pending_signals_with(pending_signals_are_shared());
    }

    /// What the relay does once the kernel's pending-signal sharing is known.
    #[cfg(target_os = "macos")]
    fn relay_pending_signals_with(&self, shared: bool) {
        if !shared {
            self.relay_thread_pending_signals();
        }
    }
}

/// Gives the system the free memory of a thread that only waits from now on.
///
/// Preparing a script leaves this thread with many partly used pages, and
/// nothing else returns them while the script runs. The allocator keeps larger
/// blocks that were just used until its second pass, one interval of 100 ms
/// later.
#[cfg(all(target_os = "linux", any(feature = "allocator-bun", feature = "crabc-idle")))]
fn release_free_memory(progress: &WorkerProgress) {
    for limit in [Duration::from_millis(100), Duration::from_millis(200)] {
        if progress.ends_within(limit) {
            return;
        }
        #[cfg(feature = "allocator-bun")]
        xsh_allocator::mi_on_thread_idle();
        #[cfg(not(feature = "allocator-bun"))]
        release_crabc_memory();
    }
}

#[cfg(all(target_os = "linux", feature = "crabc-idle", not(feature = "allocator-bun")))]
pub(super) fn release_crabc_memory() {
    unsafe extern "C" {
        safe fn __crabc_malloc_idle();
    }
    __crabc_malloc_idle();
}

pub(crate) struct WorkerEnding<'a>(&'a WorkerProgress);

impl Drop for WorkerEnding<'_> {
    fn drop(&mut self) {
        self.0.has_ended.store(true, Ordering::Release);
        self.0.waiter.unpark();
    }
}

/// Lets the thread that started a worker wait for it with a time limit.
pub(crate) struct WorkerProgress {
    has_ended: AtomicBool,
    waiter: std::thread::Thread,
}

impl WorkerProgress {
    pub(crate) fn for_this_thread() -> Self {
        Self { has_ended: AtomicBool::new(false), waiter: std::thread::current() }
    }

    /// The worker holds the result until it ends, by a panic too.
    pub(crate) fn worker(&self) -> WorkerEnding<'_> {
        WorkerEnding(self)
    }

    #[cfg(all(target_os = "linux", any(feature = "allocator-bun", feature = "crabc-idle")))]
    fn ends_within(&self, limit: Duration) -> bool {
        let start = Instant::now();
        while !self.has_ended.load(Ordering::Acquire) {
            let left = limit.saturating_sub(start.elapsed());
            if left.is_zero() {
                return false;
            }
            std::thread::park_timeout(left);
        }
        true
    }
}

impl Drop for SignalsRoutedToWorker {
    fn drop(&mut self) {
        // SAFETY: restores the mask saved by `on_this_thread` on the same thread.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &self.0, std::ptr::null_mut());
        }
    }
}

static PREPARING: AtomicBool = AtomicBool::new(false);

/// Marks the process as preparing a script until it drops: a recorded `SIGINT`
/// or `SIGTERM` then ends the process at the next preparation checkpoint,
/// because no hook can be armed before the first statement runs.
#[must_use]
pub(crate) struct Preparation(());

impl Preparation {
    pub(crate) fn begin() -> Self {
        PREPARING.store(true, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for Preparation {
    fn drop(&mut self) {
        PREPARING.store(false, Ordering::SeqCst);
    }
}

/// A polling callback for bulk work only while the CLI owns preparation.
pub(crate) fn active_preparation_checkpoint() -> Option<fn()> {
    PREPARING.load(Ordering::Relaxed).then_some(preparation_checkpoint)
}

#[inline]
pub(crate) fn preparation_checkpoint() {
    if PRIMARY_SIGNAL.load(Ordering::Relaxed) != 0 {
        end_canceled_preparation();
    }
}

#[cold]
#[inline(never)]
fn end_canceled_preparation() {
    if PREPARING.load(Ordering::SeqCst) {
        crate::prepared_cache::receipt::write_canceled();
        std::process::exit(3);
    }
}

static SIGNAL_WAKE_WRITER: AtomicI32 = AtomicI32::new(-1);
static SIGNAL_WAKE: OnceLock<Result<SignalWake, i32>> = OnceLock::new();

struct SignalWake {
    reader: OwnedFd,
    _writer: OwnedFd,
}

/// Ends a wait on `signal_wake_reader`. Safe to call from a signal handler.
pub(crate) fn ring_signal_wake() {
    let writer = SIGNAL_WAKE_WRITER.load(Ordering::SeqCst);
    if writer >= 0 {
        // A failed write stores errno on macOS; rustix calls the Linux kernel directly.
        #[cfg(target_os = "macos")]
        // SAFETY: __error returns this thread's errno location.
        let interrupted = unsafe { *libc::__error() };
        // SAFETY: the descriptor is stored only after it is open and stays open
        // for the life of the process.
        let writer = unsafe { BorrowedFd::borrow_raw(writer) };
        let _ = rio::write(writer, &[1]);
        #[cfg(target_os = "macos")]
        // SAFETY: __error returns this thread's errno location.
        unsafe { *libc::__error() = interrupted };
    }
}

fn open_signal_wake() -> Result<SignalWake, i32> {
    let (reader, writer) = rustix::pipe::pipe().map_err(|error| error.raw_os_error())?;
    for end in [&reader, &writer] {
        rio::fcntl_setfd(end, rio::FdFlags::CLOEXEC).map_err(|error| error.raw_os_error())?;
        let flags = rfs::fcntl_getfl(end).map_err(|error| error.raw_os_error())?;
        rfs::fcntl_setfl(end, flags | rfs::OFlags::NONBLOCK).map_err(|error| error.raw_os_error())?;
    }
    SIGNAL_WAKE_WRITER.store(writer.as_raw_fd(), Ordering::SeqCst);
    Ok(SignalWake { reader, _writer: writer })
}

pub(crate) fn signal_wake_reader() -> io::Result<BorrowedFd<'static>> {
    match SIGNAL_WAKE.get_or_init(open_signal_wake) {
        Ok(wake) => Ok(wake.reader.as_fd()),
        Err(errno) => Err(io::Error::from_raw_os_error(*errno)),
    }
}

/// The signal wake reader when its pipe is already open. The pipe is created on
/// demand by the waits that need it; a process wait polls it only when it
/// exists so a script that never opened it keeps its descriptor count (the
/// cancellation handlers fall back to the periodic checkpoint when no wake
/// pipe is open).
pub(crate) fn open_signal_wake_reader() -> Option<BorrowedFd<'static>> {
    match SIGNAL_WAKE.get() {
        Some(Ok(wake)) => Some(wake.reader.as_fd()),
        _ => None,
    }
}

pub(crate) fn drain_signal_wake() {
    if let Some(Ok(wake)) = SIGNAL_WAKE.get() {
        let mut sink = [0u8; 64];
        while matches!(rio::read(&wake.reader, &mut sink), Ok(count) if count > 0) {}
    }
}

/// Native-test seam: pauses a signal hook after its handler is installed so a
/// test can record a signal inside the arming window and observe the pending
/// decision without a wall-clock race. The test names a directory; arming
/// writes `ready`, then waits for the test to write `release`.
#[cfg(feature = "native-tests")]
pub(crate) fn native_test_pause_signal_hook_arming() -> io::Result<()> {
    const ENV: &str = "XSH_INTERNAL_TEST_SIGNAL_HOOK_ARMING";
    let Some(root) = std::env::var_os(ENV) else {
        return Ok(());
    };
    let root = std::path::PathBuf::from(root);
    std::fs::write(root.join("ready"), b"")?;
    let release = root.join("release");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !release.exists() {
        if std::time::Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("{ENV} release marker did not appear"),
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SignalSnapshot {
    pub primary: Option<i32>,
    pub escalation: Option<i32>,
}

pub struct SignalHandlerGuard {
    previous: Vec<(i32, libc::sigaction)>,
}

impl SignalHandlerGuard {
    // Exec preserves ignored dispositions, so the CLI must not replace one
    // while installing handlers for cancellation signals.
    fn install_many_preserving_ignored(signals: &[i32]) -> io::Result<Self> {
        let mut previous = Vec::new();
        for signal in signals {
            let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
            let result = unsafe { libc::sigaction(*signal, std::ptr::null(), &mut current) };
            if result != 0 {
                for (installed, old) in previous.into_iter().rev() {
                    restore_signal_handler(installed, &old);
                }
                return Err(io::Error::last_os_error());
            }
            if current.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            match install_signal_handler(*signal, handle_cancellation_signal as *const () as usize) {
                Ok(old) => previous.push((*signal, old)),
                Err(error) => {
                    for (installed, old) in previous.into_iter().rev() {
                        restore_signal_handler(installed, &old);
                    }
                    return Err(error);
                }
            }
        }
        Ok(Self { previous })
    }

    fn ignore_many(signals: &[i32]) -> io::Result<Self> {
        Self::install_many_with(signals, libc::SIG_IGN)
    }

    fn install_many_with(signals: &[i32], handler: usize) -> io::Result<Self> {
        let mut previous = Vec::new();
        for signal in signals {
            match install_signal_handler(*signal, handler) {
                Ok(old) => previous.push((*signal, old)),
                Err(error) => {
                    for (installed, old) in previous.into_iter().rev() {
                        restore_signal_handler(installed, &old);
                    }
                    return Err(error);
                }
            }
        }
        Ok(Self { previous })
    }
}

impl Drop for SignalHandlerGuard {
    fn drop(&mut self) {
        for (signal, old) in self.previous.iter().rev() {
            restore_signal_handler(*signal, old);
        }
    }
}

pub struct InteractiveProcessGroupGuard {
    fd: RawFd,
    previous: libc::pid_t,
    shell_pgid: libc::pid_t,
}

impl Drop for InteractiveProcessGroupGuard {
    fn drop(&mut self) {
        if self.previous > 0 && self.previous != self.shell_pgid {
            let _ = tcsetpgrp_ignoring_ttou(self.fd, self.previous);
        }
    }
}

pub enum CancellationDecision {
    Continue,
    Forward(i32),
    Escalate(i32),
}

pub trait CancellationPolicy {
    fn check_process_group(&mut self, group: ProcessGroup) -> CancellationDecision;

    fn process_group_finished(&mut self, _group: ProcessGroup) {}

    /// Runs before a child that shares this process's stdout or stderr starts
    /// or is waited on, so output the caller buffered appears first.
    fn before_shared_stdio(&mut self) {}

    /// Whether a byte pipeline goes on starting its later stages; a signal
    /// that ends this caller's waits stops it.
    fn starts_next_stage(&mut self) -> bool {
        signal_snapshot().primary.is_none()
    }

    /// The signal that ends a launch still waiting for the other end of a
    /// FIFO it redirects to or from.
    fn launch_canceled(&mut self) -> Option<i32> {
        signal_snapshot().primary
    }
}

pub(crate) struct DefaultCancellationPolicy;

impl CancellationPolicy for DefaultCancellationPolicy {
    fn check_process_group(&mut self, _group: ProcessGroup) -> CancellationDecision {
        let snapshot = signal_snapshot();
        if let Some(escalation) = snapshot.escalation {
            return CancellationDecision::Escalate(snapshot.primary.unwrap_or(escalation));
        }
        snapshot.primary.map_or(
            CancellationDecision::Continue,
            CancellationDecision::Forward,
        )
    }
}

/// What the kernel charged to a reaped child, including the descendants that
/// child waited for. CPU times have microsecond resolution and
/// `max_rss_bytes` is the largest resident set of any one of those processes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChildUsage {
    pub user_ns: i64,
    pub system_ns: i64,
    pub max_rss_bytes: i64,
}

impl ChildUsage {
    fn combined(self, other: Self) -> Self {
        Self {
            user_ns: self.user_ns.saturating_add(other.user_ns),
            system_ns: self.system_ns.saturating_add(other.system_ns),
            max_rss_bytes: self.max_rss_bytes.max(other.max_rss_bytes),
        }
    }
}

pub(crate) fn timeval_ns(time: libc::timeval) -> i64 {
    #[cfg(target_os = "linux")]
    let usec = time.tv_usec;
    #[cfg(not(target_os = "linux"))]
    let usec = i64::from(time.tv_usec);
    time.tv_sec
        .saturating_mul(1_000_000_000)
        .saturating_add(usec.saturating_mul(1_000))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessStatus {
    pub success: bool,
    pub kind: ProcessStatusKind,
    pub code: Option<i32>,
    pub segments: Vec<ProcessSegmentStatus>,
}

impl ProcessStatus {
    pub fn exited(code: i32) -> Self {
        Self {
            success: code == 0,
            kind: ProcessStatusKind::Exit,
            code: Some(code),
            segments: vec![ProcessSegmentStatus {
                index: 0,
                target: Vec::new(),
                pid: None,
                success: code == 0,
                kind: ProcessSegmentStatusKind::Exit,
                code: Some(code),
                error_kind: None,
                error_message: None,
                errno: None,
                usage: None,
            }],
        }
    }

    pub fn signaled(signal: i32) -> Self {
        Self {
            success: false,
            kind: ProcessStatusKind::Signal,
            code: Some(signal),
            segments: vec![ProcessSegmentStatus {
                index: 0,
                target: Vec::new(),
                pid: None,
                success: false,
                kind: ProcessSegmentStatusKind::Signal,
                code: Some(signal),
                error_kind: None,
                error_message: None,
                errno: None,
                usage: None,
            }],
        }
    }

    /// The usage of every segment a child was reaped for, or `None` when no
    /// segment was.
    pub fn usage(&self) -> Option<ChildUsage> {
        self.segments.iter().filter_map(|segment| segment.usage).reduce(ChildUsage::combined)
    }

    /// Records `usage` against a status that describes one child.
    pub(crate) fn charged(mut self, usage: ChildUsage) -> Self {
        for segment in &mut self.segments {
            segment.usage = Some(usage);
        }
        self
    }

    pub fn from_segments(segments: Vec<ProcessSegmentStatus>) -> Self {
        let success = !segments.is_empty() && segments.iter().all(|segment| segment.success);
        let summary =
            first_rejected(&segments, |segment| !segment.success).or_else(|| segments.last());
        let (kind, code) = summary.map_or((ProcessStatusKind::Exec, None), |segment| {
            (segment.kind.into(), segment.code)
        });
        Self {
            success,
            kind,
            code,
            segments,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessStatusKind {
    Exit,
    Signal,
    Exec,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessSegmentStatus {
    pub index: usize,
    pub target: Vec<u8>,
    pub pid: Option<u32>,
    pub success: bool,
    pub kind: ProcessSegmentStatusKind,
    pub code: Option<i32>,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    /// The OS error number, when the kernel refused the launch.
    pub errno: Option<i32>,
    pub usage: Option<ChildUsage>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessSegmentStatusKind {
    Exit,
    Signal,
    Exec,
}

impl From<ProcessSegmentStatusKind> for ProcessStatusKind {
    fn from(kind: ProcessSegmentStatusKind) -> Self {
        match kind {
            ProcessSegmentStatusKind::Exit => Self::Exit,
            ProcessSegmentStatusKind::Signal => Self::Signal,
            ProcessSegmentStatusKind::Exec => Self::Exec,
        }
    }
}

/// Validated ordinary process exit codes. Signals and execution failures never
/// enter this set, even when their shell-style status number would match.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AcceptedExitCodes([u64; 4]);

impl AcceptedExitCodes {
    pub fn new(codes: &[i64]) -> Result<Self, RunError> {
        if codes.is_empty() {
            return Err(RunError::new(
                "accept-policy",
                "accepted exit codes must be a nonempty List[Int]",
            ));
        }
        let mut bits = [0u64; 4];
        for code in codes {
            let code = u8::try_from(*code).map_err(|_| {
                RunError::new("accept-policy", "accepted exit codes must be in 0..255")
            })?;
            let slot = &mut bits[usize::from(code / 64)];
            let mask = 1u64 << (code % 64);
            if *slot & mask != 0 {
                return Err(RunError::new(
                    "accept-policy",
                    "accepted exit codes must not contain duplicates",
                ));
            }
            *slot |= mask;
        }
        Ok(Self(bits))
    }

    fn accepts(self, segment: &ProcessSegmentStatus) -> bool {
        segment.kind == ProcessSegmentStatusKind::Exit
            && segment
                .code
                .and_then(|code| u8::try_from(code).ok())
                .is_some_and(|code| self.0[usize::from(code / 64)] & (1u64 << (code % 64)) != 0)
    }
}

impl ProcessSegmentStatus {
    pub(crate) fn is_sigpipe(&self) -> bool {
        self.kind == ProcessSegmentStatusKind::Signal && self.code == Some(libc::SIGPIPE)
    }
}

/// Pipefail with the `cmd | head` exception: an upstream segment killed by
/// `SIGPIPE` is not a failure when some later segment exited and was accepted
/// (code 0, or a code in its own `--accept` list), because that later segment
/// chose to stop reading.
fn tolerate_upstream_sigpipe(
    segments: &mut [ProcessSegmentStatus],
    accepted: &[Option<AcceptedExitCodes>],
) {
    let downstream_accepted = |segment: &ProcessSegmentStatus| {
        segment.kind == ProcessSegmentStatusKind::Exit
            && accepted
                .get(segment.index)
                .copied()
                .flatten()
                .map_or(segment.code == Some(0), |policy| policy.accepts(segment))
    };
    for position in 0..segments.len() {
        if segments[position].is_sigpipe()
            && segments[position + 1..].iter().any(downstream_accepted)
        {
            segments[position].success = true;
        }
    }
}

/// The segment a pipeline failure names: the first rejected segment that was
/// not merely killed by `SIGPIPE`, else the first rejected segment.
fn first_rejected(
    segments: &[ProcessSegmentStatus],
    rejected: impl Fn(&ProcessSegmentStatus) -> bool,
) -> Option<&ProcessSegmentStatus> {
    segments
        .iter()
        .find(|segment| rejected(segment) && !segment.is_sigpipe())
        .or_else(|| segments.iter().find(|segment| rejected(segment)))
}

pub(crate) fn failed_segment(status: &ProcessStatus) -> Option<&ProcessSegmentStatus> {
    first_rejected(&status.segments, |segment| !segment.success)
}

pub(crate) fn rejected_segment<'a>(
    status: &'a ProcessStatus,
    policies: &[Option<AcceptedExitCodes>],
    require_zero: bool,
) -> Option<&'a ProcessSegmentStatus> {
    let require_zero = require_zero || policies.len() > 1 && policies.iter().any(Option::is_some);
    first_rejected(&status.segments, |segment| {
        if segment.success && segment.is_sigpipe() {
            return false;
        }
        policies
            .get(segment.index)
            .copied()
            .flatten()
            .map_or(require_zero && !segment.success, |policy| {
                !policy.accepts(segment)
            })
    })
}

pub(crate) fn completion_error(
    status: &ProcessStatus,
    policies: &[Option<AcceptedExitCodes>],
    require_zero: bool,
) -> Option<RunError> {
    let segment = rejected_segment(status, policies, require_zero)?;
    if policies.iter().all(Option::is_none) {
        return Some(RunError::from_status(status.clone()));
    }
    if segment.kind == ProcessSegmentStatusKind::Exit
        && policies.get(segment.index).is_some_and(Option::is_some)
    {
        return Some(
            RunError::new(
                if status.segments.len() > 1 {
                    "pipeline-failure"
                } else {
                    "unexpected-exit"
                },
                format!(
                    "{} exited with unaccepted status {}",
                    crate::runtime::value::run_error_segment_label(
                        segment,
                        status.segments.len() > 1
                    ),
                    segment.code.unwrap_or_default()
                ),
            )
            .with_status(status.clone()),
        );
    }
    let (kind, message) =
        crate::runtime::value::run_error_segment_summary(segment, status.segments.len() > 1);
    Some(RunError::new(kind, message).with_status(status.clone()))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessInvocation {
    /// The program to execute, by name or path.
    pub target: Vec<u8>,
    /// The child's `argv[0]`, which need not name `target`.
    pub argv0: Vec<u8>,
    /// The child's arguments after `argv[0]`.
    pub argv: Vec<Vec<u8>>,
    pub cwd: PathBuf,
    pub env: BTreeMap<Vec<u8>, Vec<u8>>,
    pub env_overlay: BTreeMap<Vec<u8>, Vec<u8>>,
    pub redirections: Vec<ProcessRedirection>,
    pub timeout: Option<Duration>,
    pub cpu_max: Option<i64>,
    /// Optional creation mask installed only in the new child.
    pub child_umask: Option<u16>,
    /// Optional `RLIMIT_AS` in bytes, installed only in the new child.
    pub address_space: Option<u64>,
    /// Optional identity the child takes before it executes the command.
    /// The cgroup the child joins before it does anything else.
    pub cgroup: Option<PathBuf>,
    pub credentials: Option<crate::runtime::credentials::Credentials>,
    pub accepted_exit_codes: Option<AcceptedExitCodes>,
    /// Namespace changes the child makes before it executes the command.
    pub namespaces: Option<crate::runtime::namespace::NamespaceEntry>,
    pub confinement: Option<crate::runtime::confinement::Confinement>,
    pub rooted_executable: Option<RootedExecutable>,
}

#[derive(Clone, Debug)]
pub struct RootedExecutable(Arc<OwnedFd>);

impl RootedExecutable {
    #[cfg(target_os = "linux")]
    pub(crate) fn new(file: OwnedFd) -> Self {
        Self(Arc::new(file))
    }
}

impl PartialEq for RootedExecutable {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for RootedExecutable {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProcessRedirection {
    Input {
        bytes: Arc<[u8]>,
    },
    File {
        stream: RedirectionStream,
        mode: FileRedirectionMode,
        path: PathBuf,
    },
    Dup {
        stream: RedirectionStream,
        fd: i32,
    },
    /// Makes `stream` a copy of the child's own descriptor `fd` (the shell's
    /// `2>&1`), resolved in the child at this point of the list: redirections
    /// before it have taken effect, those after it have not. The list up to
    /// the first `ChildDup` is applied by the parent as usual; from there on it
    /// is applied in the child, in order. `Dup` instead copies the descriptor
    /// as the parent process holds it.
    ChildDup {
        stream: RedirectionStream,
        fd: i32,
    },
    /// Closes the child's descriptor at this position in the redirection list.
    ChildClose {
        stream: RedirectionStream,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RedirectionStream {
    Stdin,
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileRedirectionMode {
    Read,
    Write,
    Append,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessEnd {
    pub pid: Option<u32>,
    pub status: Option<ProcessStatus>,
    pub error: Option<RunError>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessOutput {
    pub end: ProcessEnd,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SpawnOptions {
    pub detach: bool,
    pub new_session: bool,
    pub ignore_hup: bool,
    /// Keep the child in the caller's process group instead of giving it its
    /// own, so a terminal's foreground group still reaches it. Signals then
    /// address the child's pid alone: the group also holds the caller.
    pub same_group: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpawnedProcess {
    pub pid: u32,
    pub target: Vec<u8>,
    pub argv0: Vec<u8>,
    pub argv: Vec<Vec<u8>>,
    pub options: SpawnOptions,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManagedStdio {
    Inherit,
    Null,
    Piped,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitMode {
    Script,
    InteractiveForeground,
    Nonblocking,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ChildWaitOutcome {
    Exited(ProcessStatus),
    Signaled(ProcessStatus),
    Stopped { signal: i32 },
    StillRunning,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpawnManagedOptions {
    pub stdin: ManagedStdio,
    pub stdout: ManagedStdio,
    pub stderr: ManagedStdio,
    pub group: ProcessGroupConfig,
    pub reset_signals: bool,
    pub spawn: SpawnOptions,
}

impl SpawnManagedOptions {
    pub fn inherited_process_group() -> Self {
        Self {
            stdin: ManagedStdio::Inherit,
            stdout: ManagedStdio::Inherit,
            stderr: ManagedStdio::Inherit,
            group: ProcessGroupConfig::NewRoot,
            reset_signals: true,
            spawn: SpawnOptions::default(),
        }
    }

    pub fn detached_command(options: SpawnOptions) -> Self {
        Self {
            stdin: ManagedStdio::Null,
            stdout: ManagedStdio::Null,
            stderr: ManagedStdio::Null,
            group: ProcessGroupConfig::Inherit,
            reset_signals: true,
            spawn: options,
        }
    }
}

// The process owner retains one immutable payload and advances a bounded write
// at polling checkpoints, so capture reads and cancellation continue to run.
struct InputDelivery {
    writer: Option<std::process::ChildStdin>,
    bytes: Arc<[u8]>,
    offset: usize,
}

impl InputDelivery {
    fn start(
        child: &mut Child,
        invocation: &ProcessInvocation,
    ) -> Result<Option<Self>, RunError> {
        let Some(bytes) = invocation.redirections.iter().find_map(|item| match item {
            ProcessRedirection::Input { bytes } => Some(bytes.clone()),
            _ => None,
        }) else {
            return Ok(None);
        };
        let Some(writer) = child.stdin.take() else {
            return Err(RunError::new("io", "missing Bytes input pipe"));
        };
        set_nonblocking(writer.as_fd())?;
        Ok(Some(Self {
            writer: Some(writer),
            bytes,
            offset: 0,
        }))
    }

    fn pump(&mut self) -> Result<(), RunError> {
        let Some(writer) = self.writer.as_ref() else {
            return Ok(());
        };
        if self.offset == self.bytes.len() {
            self.writer = None;
            return Ok(());
        }
        let end = self.offset.saturating_add(65536).min(self.bytes.len());
        match rio::write(writer, &self.bytes[self.offset..end]) {
            Ok(0) => return Err(RunError::new("io", "stdin write made no progress")),
            Ok(count) => {
                self.offset += count;
                if self.offset == self.bytes.len() {
                    self.writer = None;
                }
            }
            Err(rustix::io::Errno::PIPE) => self.writer = None,
            Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INTR) => {}
            Err(error) => return Err(RunError::host("io", &error)),
        }
        Ok(())
    }
}

fn feed_input(input: &mut Option<InputDelivery>) -> Result<(), RunError> {
    if let Some(delivery) = input.as_mut() {
        delivery.pump()?;
        if delivery.writer.is_none() {
            *input = None;
        }
    }
    Ok(())
}

#[allow(dead_code)]
pub struct ManagedChild {
    child: Child,
    identity: TimedChildIdentity,
    pub pid: u32,
    group: ProcessGroup,
    pub target: Vec<u8>,
    pub argv0: Vec<u8>,
    pub argv: Vec<Vec<u8>>,
    pub cwd: PathBuf,
    pub env_overlay: BTreeMap<Vec<u8>, Vec<u8>>,
    pub deadline: Option<Instant>,
    pub detached: bool,
    pub consumed: bool,
    cgroup: CgroupScope,
    input: Option<InputDelivery>,
    input_error: Option<RunError>,
    duplex: bool,
    duplex_exit_fd: Option<OwnedFd>,
    duplex_exit_seen: bool,
    stdout_readahead: StdoutReadahead,
    accepted_exit_codes: Option<AcceptedExitCodes>,
}

impl ManagedChild {
    pub(crate) fn completion_error(&self, status: &ProcessStatus) -> Option<RunError> {
        completion_error(status, &[self.accepted_exit_codes], false)
    }

    pub fn process_group(&self) -> ProcessGroup {
        self.group
    }

    /// The id of the process group this child leads. A child that shares the
    /// caller's group, or was placed in another one, leads none.
    pub fn group_id(&self) -> Option<u32> {
        let leads = !self.group.pid_only && u32::try_from(self.group.pgid) == Ok(self.pid);
        leads.then_some(self.pid)
    }
}

pub fn run_inherit(invocation: &ProcessInvocation) -> Result<ProcessEnd, RunError> {
    let mut policy = DefaultCancellationPolicy;
    run_inherit_with_policy(invocation, &mut policy)
}

pub fn run_inherit_with_policy(
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessEnd, RunError> {
    run_managed_with_policy(
        invocation,
        policy,
        SpawnManagedOptions::inherited_process_group(),
    )
}

/// Like `run_inherit_with_policy`, but stdout/stderr that the command does not
/// redirect are discarded (sent to `/dev/null`). Used by `time.measure(.., quiet: true)` so benchmarking
/// a command does not flood the terminal with its output.
pub fn run_quiet_with_policy(
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessEnd, RunError> {
    let mut options = SpawnManagedOptions::inherited_process_group();
    options.stdout = ManagedStdio::Null;
    options.stderr = ManagedStdio::Null;
    run_managed_with_policy(invocation, policy, options)
}

fn run_managed_with_policy(
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
    options: SpawnManagedOptions,
) -> Result<ProcessEnd, RunError> {
    policy.before_shared_stdio();
    let mut child = match spawn_managed_with_policy(invocation, options, policy) {
        Ok(child) => child,
        Err(error) if setup_error_is_hard(&error) => return Err(error),
        Err(error) => return Ok(process_end_from_exec_failure(0, &invocation.target, error)),
    };
    let pid = Some(child.pid);
    let group = child.process_group();
    let _foreground = ForegroundTerminal::take_for_started(group);
    let (outcome, cancellation) = wait_managed(&mut child, WaitMode::Script, policy)?;
    let status = match outcome {
        ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => status,
        ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning => {
            ProcessStatus::signaled(libc::SIGTERM)
        }
    };
    if let Some(cancellation) = cancellation {
        return Err(cancellation.error(Some(status)));
    }
    Ok(ProcessEnd {
        pid,
        status: Some(status),
        error: None,
    })
}

pub fn run_pipeline_inherit(invocations: &[ProcessInvocation]) -> Result<ProcessEnd, RunError> {
    let mut policy = DefaultCancellationPolicy;
    run_pipeline_inherit_with_policy(invocations, &mut policy)
}

pub fn run_pipeline_inherit_with_policy(
    invocations: &[ProcessInvocation],
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessEnd, RunError> {
    if invocations.len() == 1 {
        return run_inherit_with_policy(&invocations[0], policy);
    }
    policy.before_shared_stdio();
    let mut started = start_pipeline(invocations, false, None, StageFailure::Halt, policy)?;
    let cancellation = if let Some(group) = started.group {
        let _foreground = ForegroundTerminal::take_for_started(group);
        wait_children(
            &mut started.children,
            group,
            &mut started.segment_statuses,
            pipeline_deadline(invocations),
            policy,
        )
        .map_err(|error| abort_scope(&mut started.cgroup, error))?
    } else {
        None
    };
    let status = started.status(invocations);
    if let Some(cancellation) = cancellation {
        return Err(abort_scope(&mut started.cgroup, cancellation.error(Some(status))));
    }
    started.cgroup.keep_survivors();
    Ok(ProcessEnd {
        pid: None,
        status: Some(status),
        error: None,
    })
}

struct StartedPipeline {
    children: Vec<StartedChild>,
    segment_statuses: Vec<Option<ProcessSegmentStatus>>,
    group: Option<ProcessGroup>,
    /// The last segment's stdout when the pipeline captures it.
    stdout: Option<ChildStdout>,
    cgroup: CgroupScope,
}

impl StartedPipeline {
    fn status(&self, invocations: &[ProcessInvocation]) -> ProcessStatus {
        let mut segments: Vec<_> = self.segment_statuses.iter().flatten().cloned().collect();
        tolerate_upstream_sigpipe(&mut segments, &invocation_accept_policies(invocations));
        ProcessStatus::from_segments(segments)
    }
}

fn invocation_accept_policies(
    invocations: &[ProcessInvocation],
) -> Vec<Option<AcceptedExitCodes>> {
    invocations
        .iter()
        .map(|invocation| invocation.accepted_exit_codes)
        .collect()
}

fn pipeline_deadline(invocations: &[ProcessInvocation]) -> Option<Instant> {
    invocations
        .iter()
        .filter_map(|invocation| invocation.timeout)
        .min()
        .map(|timeout| Instant::now() + timeout)
}

/// What `start_pipeline` does when a stage cannot be resolved or spawned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StageFailure {
    /// Stop starting stages; the caller reports the recorded refusal.
    Halt,
    /// Record the refusal in that stage's place and keep starting later
    /// stages, as the reference shell does when only one member of a
    /// foreground pipeline cannot start.
    Skip,
}

#[cfg(test)]
thread_local! {
    static PIPELINE_CLONE_FAILURE: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static LOSE_AFTER_GROUP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DIRECT_SIGNAL: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static EXPIRE_STREAM_CANCEL_DEADLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAIL_CAPTURE_REAPER_ADMISSION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FAIL_STREAM_REAPER_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
static STREAM_REAPER_TEST_LOCK: Mutex<()> = Mutex::new(());

struct StartingPipeline {
    children: Vec<StartedChild>,
    group: Option<ProcessGroup>,
    cgroup: CgroupScope,
}

impl StartingPipeline {
    fn stop(&mut self) -> Option<RunError> {
        let group = self.group.take()?;
        let segments = self.children.last().map_or(0, |started| started.index + 1);
        stop_pipeline(&mut self.children, group, &mut vec![None; segments])
    }
}

impl Drop for StartingPipeline {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Spawns every segment into one process group, stopping at the first setup
/// failure (recorded as that segment's status). `stderr` is a shared pipe
/// every segment writes to, or `None` to inherit.
fn start_pipeline(
    invocations: &[ProcessInvocation],
    capture_stdout: bool,
    stderr: Option<&io::PipeWriter>,
    stage_failure: StageFailure,
    policy: &mut dyn CancellationPolicy,
) -> Result<StartedPipeline, RunError> {
    if invocations.iter().skip(1).any(|invocation| {
        invocation
            .redirections
            .iter()
            .any(|item| matches!(item, ProcessRedirection::Input { .. }))
    }) {
        return Err(RunError::new(
            "redirection",
            "Bytes input is only valid on the first byte pipeline segment",
        ));
    }
    let cgroup = cpu_scope(invocations, cgroup::PIPELINE_PREFIX)?;
    let mut starting = StartingPipeline { children: Vec::new(), group: None, cgroup };
    start_stages(&mut starting, invocations, capture_stdout, stderr, stage_failure, policy).map_err(|error| {
        let error = with_optional_cleanup(error, starting.stop());
        abort_scope(&mut starting.cgroup, error)
    })
}

fn start_stages(
    starting: &mut StartingPipeline,
    invocations: &[ProcessInvocation],
    capture_stdout: bool,
    stderr: Option<&io::PipeWriter>,
    stage_failure: StageFailure,
    policy: &mut dyn CancellationPolicy,
) -> Result<StartedPipeline, RunError> {
    let mut previous_stdout: Option<ChildStdout> = None;
    let mut last_stdout = None;
    let mut segment_statuses: Vec<Option<ProcessSegmentStatus>> = vec![None; invocations.len()];
    let mut process_group = None;

    for (index, invocation) in invocations.iter().enumerate() {
        let last = index + 1 == invocations.len();
        let executable = match invocation_program(invocation) {
            Ok(executable) => executable,
            Err(error) => {
                segment_statuses[index] =
                    Some(exec_failure_segment(index, &invocation.target, error));
                previous_stdout = None;
                if stage_failure == StageFailure::Skip {
                    continue;
                }
                break;
            }
        };

        let stdin = if index == 0 {
            ChildStdio::Inherit
        } else if let Some(stdout) = previous_stdout.take() {
            ChildStdio::from(stdout)
        } else {
            ChildStdio::Null
        };
        let stdout = if last && !capture_stdout {
            ChildStdio::Inherit
        } else {
            ChildStdio::Piped
        };
        #[cfg(test)]
        if index == 1 && stderr.is_some() && PIPELINE_CLONE_FAILURE.with(|hook| hook.get().is_some()) {
            PIPELINE_CLONE_FAILURE.with(|hook| hook.set(Some(starting.children[0].child.id())));
            return Err(map_spawn_error(io::Error::from_raw_os_error(libc::EMFILE)));
        }
        let stderr_stdio = match stderr {
            Some(writer) => ChildStdio::from(writer.try_clone().map_err(map_spawn_error)?),
            None => ChildStdio::Inherit,
        };

        let group_config = process_group
            .map(|group: ProcessGroup| ProcessGroupConfig::Join(group.pgid))
            .unwrap_or(ProcessGroupConfig::NewRoot);
        let command = match command_with_stdio(
            invocation,
            executable,
            stdin,
            stdout,
            stderr_stdio,
            group_config,
            (if index == 0 { 1 } else { 0 })
                | (if last && !capture_stdout { 2 } else { 0 })
                | (if stderr.is_none() { 4 } else { 0 }),
            &starting.cgroup,
            policy,
        ) {
            Ok(command) => command,
            Err(error) => {
                if stage_failure == StageFailure::Skip && !setup_error_is_hard(&error) {
                    segment_statuses[index] =
                        Some(exec_failure_segment(index, &invocation.target, error));
                    previous_stdout = None;
                    continue;
                }
                return Err(error);
            }
        };
        let mut launch_authority = begin_child_launch().map_err(map_wait_error)?;
        let spawned = command.spawn().map(|child| {
            let identity = launch_authority.register(child.id(), false);
            (child, identity)
        });
        drop(launch_authority);
        match spawned {
            Ok((child, identity)) => {
                let group = process_group.unwrap_or_else(|| {
                    let group = ProcessGroup::from_child(&child);
                    process_group = Some(group);
                    starting.group = Some(group);
                    group
                });
                assign_child_to_process_group(&child, group);
                starting.children.push(StartedChild {
                    input: None,
                    index,
                    target: invocation.target.clone(),
                    pid: Some(child.id()),
                    child,
                    identity,
                });
                let started = starting.children.last_mut().expect("the stage was just recorded");
                if last {
                    last_stdout = started.child.stdout.take();
                } else {
                    previous_stdout = started.child.stdout.take();
                }
                started.input = InputDelivery::start(&mut started.child, invocation)?;
                if !policy.starts_next_stage() {
                    break;
                }
            }
            Err(error) => {
                segment_statuses[index] = Some(exec_failure_segment(
                    index,
                    &invocation.target,
                    map_exec_error(error, &invocation.target),
                ));
                previous_stdout = None;
                if stage_failure == StageFailure::Skip {
                    continue;
                }
                break;
            }
        }
    }

    drop(previous_stdout);
    starting.group = None;
    Ok(StartedPipeline {
        children: std::mem::take(&mut starting.children),
        segment_statuses,
        group: process_group,
        stdout: last_stdout,
        cgroup: std::mem::replace(&mut starting.cgroup, CgroupScope::none()),
    })
}

/// Runs a byte pipeline capturing the last segment's stdout and, when
/// `capture_stderr` is set, every segment's stderr into one buffer. Each
/// buffer has the single-command capture limit.
pub fn run_pipeline_capture_with_policy(
    invocations: &[ProcessInvocation],
    capture_stderr: bool,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    policy.before_shared_stdio();
    let (stderr_reader, stderr_writer) = if capture_stderr {
        let (reader, writer) = io::pipe().map_err(map_spawn_error)?;
        (Some(reader), Some(writer))
    } else {
        (None, None)
    };
    let mut started = start_pipeline(invocations, true, stderr_writer.as_ref(), StageFailure::Halt, policy)?;
    drop(stderr_writer);
    capture_pipeline(invocations, &mut started, stderr_reader, policy)
        .map_err(|error| close_scope(&mut started.cgroup, error))
}

fn capture_pipeline(
    invocations: &[ProcessInvocation],
    started: &mut StartedPipeline,
    stderr_reader: Option<io::PipeReader>,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    let stdout = started.stdout.take();
    let stdout_fd = stdout.as_ref().map(AsRawFd::as_raw_fd);
    let stderr_fd = stderr_reader.as_ref().map(AsRawFd::as_raw_fd);
    if let Some(stdout) = stdout.as_ref() {
        set_nonblocking(stdout.as_fd())?;
    }
    if let Some(stderr) = stderr_reader.as_ref() {
        set_nonblocking(stderr.as_fd())?;
    }
    let mut captured_stdout = Vec::new();
    let mut captured_stderr = Vec::new();
    let mut cancellation = None;
    let mut capture_limit_hit = false;
    let mut buf = [0u8; 8192];
    if let Some(group) = started.group {
        let _foreground = ForegroundTerminal::take_for_started(group);
        let deadline = pipeline_deadline(invocations);
        loop {
            let remaining = match advance_pipeline(
                &mut started.children, group, &mut started.segment_statuses, true,
            ) {
                Ok(remaining) => remaining,
                Err(error) => {
                    let cleanup = stop_pipeline(
                        &mut started.children, group, &mut started.segment_statuses,
                    );
                    return Err(with_optional_cleanup(error, cleanup));
                }
            };
            if let Some(fd) = stdout_fd {
                drain_capture_fd(
                    fd,
                    &mut captured_stdout,
                    CAPTURE_LIMIT,
                    &mut capture_limit_hit,
                    group,
                    &started.children,
                    &mut buf,
                );
            }
            if let Some(fd) = stderr_fd {
                drain_capture_fd(
                    fd,
                    &mut captured_stderr,
                    CAPTURE_LIMIT,
                    &mut capture_limit_hit,
                    group,
                    &started.children,
                    &mut buf,
                );
            }
            if remaining == 0 {
                break;
            }
            if timeout_elapsed(deadline) {
                let error = pipeline_timeout(
                    &mut started.children, group, &mut started.segment_statuses,
                );
                return Err(if error.status.is_some() {
                    error.with_status(started.status(invocations))
                } else {
                    error
                });
            }
            if !capture_limit_hit {
                check_cancellation(group, &started.children, &mut cancellation, policy);
            }
            if let Some(canceled) = cancellation.filter(Cancellation::reap_overdue) {
                let cleanup = stop_pipeline(
                    &mut started.children, group, &mut started.segment_statuses,
                );
                policy.process_group_finished(group);
                return Err(with_optional_cleanup(canceled.error(None), cleanup));
            }
            let mut pollfds = Vec::new();
            for fd in [stdout_fd, stderr_fd].into_iter().flatten().filter(|_| !capture_limit_hit) {
                let fd = unsafe { BorrowedFd::borrow_raw(fd) };
                pollfds.push(revent::PollFd::from_borrowed_fd(fd, revent::PollFlags::IN));
            }
            let timeout = revent::Timespec::try_from(WAIT_POLL).expect("WAIT_POLL fits Timespec");
            let _ = revent::poll(&mut pollfds, Some(&timeout));
        }
        policy.process_group_finished(group);
    }
    let status = started.status(invocations);
    if capture_limit_hit && cancellation.is_none() {
        return Err(RunError::new(
            "capture-limit",
            "captured pipeline output exceeded the capture limit",
        )
        .with_status(status));
    }
    if let Some(cancellation) = cancellation {
        return Err(cancellation.error(Some(status)));
    }
    started.cgroup.keep_survivors();
    let policies = invocations
        .iter()
        .map(|invocation| invocation.accepted_exit_codes)
        .collect::<Vec<_>>();
    if let Some(error) = completion_error(&status, &policies, false) {
        return Err(error);
    }
    Ok(ProcessOutput {
        end: ProcessEnd {
            pid: None,
            status: Some(status),
            error: None,
        },
        stdout: captured_stdout,
        stderr: captured_stderr,
    })
}

pub fn run_capture(invocation: &ProcessInvocation) -> Result<ProcessOutput, RunError> {
    let mut policy = DefaultCancellationPolicy;
    run_capture_stdio(invocation, false, CAPTURE_LIMIT, &mut policy)
}

pub fn run_capture_with_stderr(invocation: &ProcessInvocation) -> Result<ProcessOutput, RunError> {
    let mut policy = DefaultCancellationPolicy;
    run_capture_stdio(invocation, true, CAPTURE_LIMIT, &mut policy)
}

pub fn run_capture_with_policy(
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    run_capture_stdio(invocation, false, CAPTURE_LIMIT, policy)
}

pub fn run_capture_with_stderr_policy(
    invocation: &ProcessInvocation,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    run_capture_stdio(invocation, true, CAPTURE_LIMIT, policy)
}

pub(crate) fn run_capture_with_limit(
    invocation: &ProcessInvocation,
    limit: usize,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    run_capture_stdio(invocation, true, limit, policy)
}

fn run_capture_stdio(
    invocation: &ProcessInvocation,
    capture_stderr: bool,
    limit: usize,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    let executable = invocation_program(invocation)?;
    let mut cgroup = cpu_scope(std::slice::from_ref(invocation), cgroup::RUN_PREFIX)?;
    capture_in_scope(invocation, executable, &mut cgroup, capture_stderr, limit, policy)
        .map_err(|error| close_scope(&mut cgroup, error))
}

fn capture_in_scope(
    invocation: &ProcessInvocation,
    executable: PathBuf,
    cgroup: &mut CgroupScope,
    capture_stderr: bool,
    limit: usize,
    policy: &mut dyn CancellationPolicy,
) -> Result<ProcessOutput, RunError> {
    policy.before_shared_stdio();
    let stderr = if capture_stderr {
        ChildStdio::Piped
    } else {
        ChildStdio::Inherit
    };
    let command = command_with_stdio(
        invocation,
        executable,
        ChildStdio::Inherit,
        ChildStdio::Piped,
        stderr,
        ProcessGroupConfig::NewRoot,
        1 | if capture_stderr { 0 } else { 4 },
        cgroup,
        policy,
    )?;
    let _reservation = invocation.timeout.map(|_| CaptureReaperReservation::acquire()).transpose()?;
    let timed = invocation.timeout.is_some();
    let mut launch_authority = if timed {
        begin_waitable_child_launch()
    } else {
        begin_child_launch()
    }
    .map_err(map_wait_error)?;
    let mut child = command.spawn()
        .map_err(|error| map_exec_error(error, &invocation.target))?;
    let identity = launch_authority.register(child.id(), timed);
    drop(launch_authority);
    let pid = Some(child.id());
    let group = ProcessGroup::from_child(&child);
    assign_child_to_process_group(&child, group);
    let abandon = |error| cleanup_stream_spawn_failure(error, group, &identity, &mut None);
    let _foreground = ForegroundTerminal::take_for_started(group);
    let mut input = InputDelivery::start(&mut child, invocation).map_err(abandon)?;
    let stdout = child.stdout.take();
    let stderr = if capture_stderr {
        child.stderr.take()
    } else {
        None
    };
    let stdout_fd = stdout.as_ref().map(|stdout| stdout.as_raw_fd());
    let stderr_fd = stderr.as_ref().map(|stderr| stderr.as_raw_fd());
    if let Some(stdout) = stdout.as_ref() {
        set_nonblocking(stdout.as_fd())?;
    }
    if let Some(stderr) = stderr.as_ref() {
        set_nonblocking(stderr.as_fd())?;
    }
    let deadline = invocation.timeout.map(|timeout| Instant::now() + timeout);
    let mut captured_stdout = Vec::new();
    let mut captured_stderr = Vec::new();
    let mut cancellation: Option<Cancellation> = None;
    let mut capture_limit_hit = false;
    let mut buf = [0u8; 8192];

    let status = loop {
        feed_input(&mut input).map_err(abandon)?;
        // Look before draining, so the drain gets all that an exited child
        // wrote, and without reaping, so an overflow can still kill its group.
        let exited = !matches!(identity.observe(), Ok(ChildIdentityObservation::Running));
        if let Some(stdout_fd) = stdout_fd {
            drain_capture_fd(
                stdout_fd,
                &mut captured_stdout,
                limit,
                &mut capture_limit_hit,
                group,
                std::slice::from_ref(&identity),
                &mut buf,
            );
        }
        if let Some(stderr_fd) = stderr_fd {
            drain_capture_fd(
                stderr_fd,
                &mut captured_stderr,
                limit,
                &mut capture_limit_hit,
                group,
                std::slice::from_ref(&identity),
                &mut buf,
            );
        }

        // Keep the group leader unreaped until cancellation has escalated.
        // Otherwise a leader that exits on the first signal can leave a
        // descendant alive, and its group ID is no longer safe to signal.
        if exited
            && (capture_limit_hit || cancellation.as_ref().is_none_or(|state| state.killed_at.is_some()))
            && let Some((status, usage)) = identity.poll_exit()?
        {
            break process_status(status, 0, &invocation.target, pid, usage);
        }

        if timeout_elapsed(deadline) {
            let mut error = RunError::new("timeout", "process timed out");
            let mut consumed = false;
            match terminate_stream_child(group, &identity, &mut consumed, false) {
                Ok(Some((status, usage))) => {
                    error = error.with_status(process_status(status, 0, &invocation.target, pid, usage));
                }
                Ok(None) => {}
                Err(cleanup) => error = with_cleanup_error(error, cleanup),
            }
            if !consumed && let Err(cleanup) = finish_stream_reap(&identity) {
                error = with_cleanup_error(error, cleanup);
            }
            return Err(error);
        }

        if !capture_limit_hit {
            check_cancellation(
                group, std::slice::from_ref(&identity), &mut cancellation, policy,
            );
        }
        if let Some(canceled) = cancellation.filter(Cancellation::reap_overdue) {
            policy.process_group_finished(group);
            return Err(abandon(canceled.error(None)));
        }

        let mut pollfds = Vec::new();
        if let Some(writer) = input.as_ref().and_then(|input| input.writer.as_ref()) {
            pollfds.push(revent::PollFd::new(writer, revent::PollFlags::OUT));
        }
        if let Some(stdout_fd) = stdout_fd.filter(|_| !capture_limit_hit) {
            let stdout = unsafe { BorrowedFd::borrow_raw(stdout_fd) };
            pollfds.push(revent::PollFd::from_borrowed_fd(
                stdout,
                revent::PollFlags::IN,
            ));
        }
        if let Some(stderr_fd) = stderr_fd.filter(|_| !capture_limit_hit) {
            let stderr = unsafe { BorrowedFd::borrow_raw(stderr_fd) };
            pollfds.push(revent::PollFd::from_borrowed_fd(
                stderr,
                revent::PollFlags::IN,
            ));
        }
        let timeout = revent::Timespec::try_from(WAIT_POLL).expect("WAIT_POLL fits Timespec");
        if pollfds.is_empty() {
            std::thread::sleep(WAIT_POLL);
        } else {
            let _ = revent::poll(&mut pollfds, Some(&timeout));
        }
    };

    policy.process_group_finished(group);
    if capture_limit_hit && cancellation.is_none() {
        return Err(RunError::new(
            "capture-limit",
            format!("captured output exceeded the capture limit of {limit} bytes"),
        ));
    }
    if let Some(cancellation) = cancellation {
        return Err(cancellation.error(Some(status)));
    }
    cgroup.keep_survivors();
    if let Some(error) = completion_error(&status, &[invocation.accepted_exit_codes], false) {
        return Err(error);
    }
    Ok(ProcessOutput {
        end: ProcessEnd {
            pid,
            status: Some(status),
            error: None,
        },
        stdout: captured_stdout,
        stderr: captured_stderr,
    })
}

fn drain_capture_fd<M: Borrow<TimedChildIdentity>>(
    fd: RawFd,
    captured: &mut Vec<u8>,
    limit: usize,
    capture_limit_hit: &mut bool,
    group: ProcessGroup,
    members: &[M],
    buf: &mut [u8],
) {
    while !*capture_limit_hit {
        let fd = unsafe { BorrowedFd::borrow_raw(fd) };
        let Ok(n) = rio::read(fd, &mut *buf) else {
            break;
        };
        if n == 0 {
            break;
        }
        if captured.len() + n > limit {
            *capture_limit_hit = true;
            signal_owned_children(members, group, libc::SIGKILL);
        } else {
            captured.extend_from_slice(&buf[..n]);
        }
    }
}

pub fn spawn_command(
    invocation: &ProcessInvocation,
    options: SpawnOptions,
) -> Result<SpawnedProcess, RunError> {
    spawn_command_with_policy(invocation, options, &mut DefaultCancellationPolicy)
}

pub(crate) fn spawn_command_with_policy(
    invocation: &ProcessInvocation,
    options: SpawnOptions,
    policy: &mut dyn CancellationPolicy,
) -> Result<SpawnedProcess, RunError> {
    let managed = spawn_managed_with_policy(invocation, SpawnManagedOptions::detached_command(options), policy)?;
    let pid = managed.pid;
    release_to_reaper(managed);
    Ok(SpawnedProcess {
        pid,
        target: invocation.target.clone(),
        argv0: invocation.argv0.clone(),
        argv: invocation.argv.clone(),
        options,
    })
}

pub fn spawn_managed(
    invocation: &ProcessInvocation,
    options: SpawnManagedOptions,
) -> Result<ManagedChild, RunError> {
    spawn_managed_with_policy(invocation, options, &mut DefaultCancellationPolicy)
}

pub fn spawn_managed_with_policy(
    invocation: &ProcessInvocation,
    options: SpawnManagedOptions,
    policy: &mut dyn CancellationPolicy,
) -> Result<ManagedChild, RunError> {
    spawn_managed_inner(invocation, options, false, policy).map(|(child, _, _)| child)
}

pub(crate) const DUPLEX_CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy)]
pub(crate) enum DuplexOutput { Stdout, Stderr }

#[derive(Clone, Copy)]
pub(crate) enum DuplexWait { Read(DuplexOutput), Write }

pub(crate) enum PipeStep { Progress(usize), Pending, Eof }

pub(crate) enum LineStep { Line(Vec<u8>), More, Pending, Eof }

/// Stdout bytes a line read took from the pipe and no read has returned yet.
#[derive(Default)]
struct StdoutReadahead {
    bytes: Vec<u8>,
    /// The leading bytes known to hold no line end.
    scanned: usize,
}

pub(crate) fn spawn_duplex_child(
    invocation: &ProcessInvocation,
    lifetime: Duration,
) -> Result<ManagedChild, RunError> {
    let deadline = Instant::now().checked_add(lifetime)
        .filter(|_| !lifetime.is_zero())
        .ok_or_else(|| RunError::new("spawn-options", "duplex lifetime must be positive and representable"))?;
    if !invocation.redirections.is_empty() || invocation.timeout.is_some() {
        return Err(RunError::new("spawn-options", "duplex stdin and outputs cannot be redirected; use the duplex lifetime"));
    }
    let mut options = SpawnManagedOptions::inherited_process_group();
    options.stdin = ManagedStdio::Piped;
    options.stdout = ManagedStdio::Piped;
    options.stderr = ManagedStdio::Piped;
    let mut child = spawn_managed(invocation, options)?;
    let configured = (|| {
        let stdin = child.child.stdin.as_ref().ok_or_else(|| RunError::new("io", "missing duplex stdin pipe"))?;
        let stdout = child.child.stdout.as_ref().ok_or_else(|| RunError::new("io", "missing duplex stdout pipe"))?;
        let stderr = child.child.stderr.as_ref().ok_or_else(|| RunError::new("io", "missing duplex stderr pipe"))?;
        set_nonblocking(stdin.as_fd())?;
        set_nonblocking(stdout.as_fd())?;
        set_nonblocking(stderr.as_fd())
    })();
    if let Err(error) = configured {
        return Err(match cancel_managed(child, libc::SIGKILL, Duration::ZERO) {
            Ok(_) => error,
            Err(cleanup) => with_cleanup_error(error, cleanup),
        });
    }
    child.duplex = true;
    child.deadline = Some(deadline);
    child.duplex_exit_fd = open_child_exit_fd(child.pid);
    Ok(child)
}

impl ManagedChild {
    pub(crate) fn is_duplex(&self) -> bool { self.duplex }

    pub(crate) fn close_duplex_stdin(&mut self) {
        debug_assert!(self.duplex);
        self.child.stdin = None;
    }

    /// Blocks until the duplex pipe can make progress, the child exits, a
    /// signal wakes a wait or `limit` passes. A wait with no pipe to watch
    /// returns at once so the next step reports its own error or end.
    pub(crate) fn wait_duplex_ready(&mut self, wait: DuplexWait, limit: Duration) -> Result<(), RunError> {
        debug_assert!(self.duplex);
        if limit.is_zero() {
            return Ok(());
        }
        let (fd, events) = match wait {
            DuplexWait::Read(DuplexOutput::Stdout) =>
                (self.child.stdout.as_ref().map(AsFd::as_fd), revent::PollFlags::IN),
            DuplexWait::Read(DuplexOutput::Stderr) =>
                (self.child.stderr.as_ref().map(AsFd::as_fd), revent::PollFlags::IN),
            DuplexWait::Write =>
                (self.child.stdin.as_ref().map(AsFd::as_fd), revent::PollFlags::OUT),
        };
        let Some(fd) = fd else { return Ok(()) };
        let wake = open_signal_wake_reader();
        let (exit_ready, woken) = {
            let mut pollfds = Vec::with_capacity(3);
            pollfds.push(revent::PollFd::from_borrowed_fd(fd, events));
            let exit_index = if self.duplex_exit_seen {
                None
            } else {
                self.duplex_exit_fd.as_ref().map(|exit| {
                    let index = pollfds.len();
                    pollfds.push(revent::PollFd::from_borrowed_fd(exit.as_fd(), revent::PollFlags::IN));
                    index
                })
            };
            let wake_index = wake.map(|wake| {
                let index = pollfds.len();
                pollfds.push(revent::PollFd::from_borrowed_fd(wake, revent::PollFlags::IN));
                index
            });
            let timeout = revent::Timespec::try_from(limit).expect("a duplex wait fits Timespec");
            match revent::poll(&mut pollfds, Some(&timeout)) {
                Ok(_) => {
                    let exit_ready = exit_index.is_some_and(|index| !pollfds[index].revents().is_empty());
                    let woken = wake_index.is_some_and(|index| !pollfds[index].revents().is_empty());
                    (exit_ready, woken)
                }
                Err(rio::Errno::INTR) => (false, false),
                Err(error) => return Err(RunError::host("io", &error)),
            }
        };
        if woken {
            drain_signal_wake();
        }
        if exit_ready {
            self.duplex_exit_seen = true;
        }
        Ok(())
    }

    pub(crate) fn step_duplex_write(&mut self, bytes: &[u8]) -> Result<PipeStep, RunError> {
        debug_assert!(self.duplex);
        let writer = self.child.stdin.as_ref().ok_or_else(|| RunError::new("io", "duplex stdin is closed"))?;
        if bytes.is_empty() {
            return Ok(PipeStep::Progress(0));
        }
        match rio::write(writer, &bytes[..bytes.len().min(DUPLEX_CHUNK)]) {
            Ok(0) => Err(RunError::new("io", "duplex stdin write made no progress")),
            Ok(count) => Ok(PipeStep::Progress(count)),
            Err(rio::Errno::AGAIN | rio::Errno::INTR) => Ok(PipeStep::Pending),
            Err(rio::Errno::PIPE) => {
                self.close_duplex_stdin();
                Err(RunError::new("io", "duplex stdin broken pipe"))
            }
            Err(error) => Err(RunError::host("io", &error)),
        }
    }

    pub(crate) fn step_duplex_read(&mut self, channel: DuplexOutput, out: &mut [u8]) -> Result<PipeStep, RunError> {
        debug_assert!(self.duplex);
        debug_assert!(!out.is_empty() && out.len() <= DUPLEX_CHUNK);
        if matches!(channel, DuplexOutput::Stdout) && !self.stdout_readahead.bytes.is_empty() {
            let readahead = &mut self.stdout_readahead;
            let count = out.len().min(readahead.bytes.len());
            out[..count].copy_from_slice(&readahead.bytes[..count]);
            readahead.bytes.drain(..count);
            readahead.scanned = readahead.scanned.saturating_sub(count);
            return Ok(PipeStep::Progress(count));
        }
        self.step_duplex_pipe_read(channel, out)
    }

    /// Takes the next stdout line without its LF, reading the pipe at most once.
    /// A failure leaves every byte for a later read.
    pub(crate) fn step_duplex_read_line(&mut self, max: usize) -> Result<LineStep, RunError> {
        let readahead = &mut self.stdout_readahead;
        let end = memchr::memchr(b'\n', &readahead.bytes[readahead.scanned..]).map(|at| readahead.scanned + at);
        if end.unwrap_or(readahead.bytes.len()) > max {
            return Err(RunError::new("capture-limit", format!("the stdout line exceeds {max} bytes")));
        }
        if let Some(end) = end {
            let mut line: Vec<u8> = readahead.bytes.drain(..=end).collect();
            line.pop();
            readahead.scanned = 0;
            return Ok(LineStep::Line(line));
        }
        readahead.scanned = readahead.bytes.len();
        let mut chunk = [0; 16384];
        match self.step_duplex_pipe_read(DuplexOutput::Stdout, &mut chunk)? {
            PipeStep::Progress(count) => {
                self.stdout_readahead.bytes.extend_from_slice(&chunk[..count]);
                Ok(LineStep::More)
            }
            PipeStep::Pending => Ok(LineStep::Pending),
            PipeStep::Eof if self.stdout_readahead.bytes.is_empty() => Ok(LineStep::Eof),
            PipeStep::Eof => Err(RunError::new("io", "stdout ended inside a line")),
        }
    }

    fn step_duplex_pipe_read(&mut self, channel: DuplexOutput, out: &mut [u8]) -> Result<PipeStep, RunError> {
        let reader = match channel {
            DuplexOutput::Stdout => self.child.stdout.as_ref().map(AsFd::as_fd),
            DuplexOutput::Stderr => self.child.stderr.as_ref().map(AsFd::as_fd),
        };
        let Some(reader) = reader else { return Ok(PipeStep::Eof) };
        match rio::read(reader, out) {
            Ok(0) => {
                self.close_duplex_output(channel);
                Ok(PipeStep::Eof)
            }
            Ok(count) => Ok(PipeStep::Progress(count)),
            Err(rio::Errno::AGAIN | rio::Errno::INTR) => Ok(PipeStep::Pending),
            Err(error) => Err(RunError::host("io", &error)),
        }
    }

    fn close_duplex_output(&mut self, channel: DuplexOutput) {
        match channel {
            DuplexOutput::Stdout => self.child.stdout = None,
            DuplexOutput::Stderr => self.child.stderr = None,
        }
    }

    fn discard_duplex_output(&mut self) -> bool {
        let mut scratch = [0; 16384];
        let mut advanced = false;
        for channel in [DuplexOutput::Stdout, DuplexOutput::Stderr] {
            match self.step_duplex_read(channel, &mut scratch) {
                Ok(PipeStep::Progress(_)) => advanced = true,
                Ok(PipeStep::Pending | PipeStep::Eof) => {}
                Err(_) => self.close_duplex_output(channel),
            }
        }
        advanced
    }
}

fn spawn_stream_managed(
    invocation: &ProcessInvocation,
    options: SpawnManagedOptions,
    policy: &mut dyn CancellationPolicy,
) -> Result<(
    ManagedChild,
    Option<ProcessTimeoutWatch>,
    TimedChildIdentity,
), RunError> {
    spawn_managed_inner(invocation, options, true, policy)
}

fn spawn_managed_inner(
    invocation: &ProcessInvocation,
    options: SpawnManagedOptions,
    stream: bool,
    policy: &mut dyn CancellationPolicy,
) -> Result<(
    ManagedChild,
    Option<ProcessTimeoutWatch>,
    TimedChildIdentity,
), RunError> {
    if options.spawn.same_group && (options.spawn.detach || options.spawn.new_session) {
        return Err(RunError::new(
            "spawn-options",
            "same_group conflicts with detach and new_session, which leave the caller's group",
        ));
    }
    let executable = invocation_program(invocation)?;
    let mut cgroup = cpu_scope(std::slice::from_ref(invocation), cgroup::SPAWN_PREFIX)?;
    let command = command_with_managed_stdio(invocation, executable, options, &cgroup, policy)?;
    let mut launch_authority = if stream {
        begin_waitable_child_launch().map_err(map_wait_error)?
    } else {
        begin_child_launch().map_err(map_wait_error)?
    };
    let spawn_deadline = if stream {
        invocation.timeout.map(|timeout| Instant::now() + timeout)
    } else {
        None
    };
    let mut child = command
        .spawn()
        .map_err(|error| map_exec_error(error, &invocation.target))?;
    let pid = child.id();
    let identity = launch_authority.register(pid, stream);
    drop(launch_authority);
    let group = match options.group {
        ProcessGroupConfig::Join(pgid) => ProcessGroup::from_pgid(pgid),
        ProcessGroupConfig::NewRoot => ProcessGroup::from_child(&child),
        ProcessGroupConfig::Inherit => ProcessGroup::from_child(&child).signaling_pid_only(),
    };
    if options.group.parent_sets_group() {
        assign_child_to_process_group(&child, group);
    }
    let mut timeout_watch = None;
    if let Some(deadline) = spawn_deadline {
        let stdout = child.stdout.as_ref().map(AsFd::as_fd);
        match ProcessTimeoutWatch::start(group, stdout, deadline, identity.clone()) {
            Ok(watch) => timeout_watch = Some(watch),
            Err(error) => {
                let error = cleanup_stream_spawn_failure(
                    error,
                    group,
                    &identity,
                    &mut timeout_watch,
                );
                return Err(abort_scope(&mut cgroup, error));
            }
        }
    }
    let input = match InputDelivery::start(&mut child, invocation) {
        Ok(input) => input,
        Err(error) => {
            let error = cleanup_stream_spawn_failure(
                error,
                group,
                &identity,
                &mut timeout_watch,
            );
            return Err(abort_scope(&mut cgroup, error));
        }
    };
    cgroup.keep_survivors();
    let mut managed = ManagedChild {
        child,
        identity: identity.clone(),
        pid,
        group,
        target: invocation.target.clone(),
        argv0: invocation.argv0.clone(),
        argv: invocation.argv.clone(),
        cwd: invocation.cwd.clone(),
        env_overlay: invocation.env_overlay.clone(),
        deadline: if stream {
            spawn_deadline
        } else {
            invocation.timeout.map(|timeout| Instant::now() + timeout)
        },
        detached: options.spawn.detach,
        consumed: false,
        cgroup,
        input,
        input_error: None,
        duplex: false,
        duplex_exit_fd: None,
        duplex_exit_seen: false,
        stdout_readahead: StdoutReadahead::default(),
        accepted_exit_codes: invocation.accepted_exit_codes,
    };
    if stream {
        feed_input(&mut managed.input).map_err(|error| {
            let error = cleanup_stream_spawn_failure(error, group, &identity, &mut timeout_watch);
            abort_scope(&mut managed.cgroup, error)
        })?;
    } else {
        drive_managed_input(&mut managed)?;
    }
    Ok((managed, timeout_watch, identity))
}

pub(crate) fn drive_managed_input(child: &mut ManagedChild) -> Result<(), RunError> {
    if let Some(error) = &child.input_error {
        return Err(error.clone());
    }
    if let Err(error) = feed_input(&mut child.input) {
        child.input = None;
        if child.identity.signal_for_cancellation(child.process_group(), libc::SIGKILL) {
            while matches!(
                wait_managed_status(child, WaitMode::InteractiveForeground),
                Ok(ChildWaitOutcome::Stopped { .. }),
            ) {}
        }
        child.consumed = true;
        let error = abort_scope(&mut child.cgroup, error);
        child.input_error = Some(error.clone());
        return Err(error);
    }
    Ok(())
}

fn timeout_outcome_error(outcome: &ProcessTimeoutOutcome) -> Option<RunError> {
    match outcome {
        ProcessTimeoutOutcome::TimedOut {
            signal_error: Some(error),
            ..
        } => Some(error.clone()),
        ProcessTimeoutOutcome::Failed(failure) => Some(failure.error.clone()),
        ProcessTimeoutOutcome::Completed
        | ProcessTimeoutOutcome::TimedOut {
            signal_error: None,
            ..
        }
        | ProcessTimeoutOutcome::Stopped => None,
    }
}

fn timeout_outcome_identity_lost(outcome: &ProcessTimeoutOutcome) -> bool {
    matches!(
        outcome,
        ProcessTimeoutOutcome::Failed(ProcessTimeoutFailure {
            child_identity_lost: true,
            ..
        }) | ProcessTimeoutOutcome::TimedOut {
            child_identity_lost: true,
            ..
        }
    )
}

fn cleanup_stream_spawn_failure(
    mut primary: RunError,
    group: ProcessGroup,
    identity: &TimedChildIdentity,
    timeout_watch: &mut Option<ProcessTimeoutWatch>,
) -> RunError {
    let outcome = stop_timeout_watch(timeout_watch);
    if let Some(outcome) = &outcome
        && let Some(cleanup) = timeout_outcome_error(outcome)
    {
        primary = with_cleanup_error(primary, cleanup);
    }
    let mut consumed = false;
    let identity_lost = outcome
        .as_ref()
        .is_some_and(timeout_outcome_identity_lost);
    if let Err(cleanup) =
        terminate_stream_child(
            group,
            identity,
            &mut consumed,
            identity_lost,
        )
    {
        primary = with_cleanup_error(primary, cleanup);
    }
    if !consumed && let Err(cleanup) = finish_stream_reap(identity) {
        primary = with_cleanup_error(primary, cleanup);
    }
    primary
}

pub(crate) fn with_cleanup_error(mut primary: RunError, cleanup: RunError) -> RunError {
    primary.contexts.push(ErrorContext {
        kind: cleanup.kind.clone(),
        message: Some(cleanup.message.clone()),
        span: cleanup.span,
    });
    let previous_cause = primary.cause.take();
    let cleanup = Value::RunError(Box::new(cleanup));
    let cause = previous_cause.map_or(cleanup.clone(), |previous| {
        append_error_cause(previous.as_value().clone(), cleanup)
    });
    let Value::RunError(primary) = Value::RunError(Box::new(primary))
        .with_error_cause(cause)
        .expect("process cleanup errors can be attached as causes")
    else {
        unreachable!("attaching a process cleanup cause preserves the outer error")
    };
    *primary
}

pub(crate) fn append_error_cause(mut value: Value, suffix: Value) -> Value {
    let mut chain = Vec::new();
    loop {
        let cause = match &mut value {
            Value::Error(error) => error.cause.take(),
            Value::RunError(error) => error.cause.take(),
            _ => None,
        };
        chain.push(value);
        let Some(cause) = cause else {
            break;
        };
        value = cause.as_value().clone();
    }
    let tail = chain.pop().expect("a process error has a cause chain");
    chain.push(
        tail.with_error_cause(suffix)
            .expect("error causes contain only errors"),
    );
    let mut rebuilt = None;
    for value in chain.into_iter().rev() {
        rebuilt = Some(match rebuilt {
            Some(cause) => value
                .with_error_cause(cause)
                .expect("error causes contain only errors"),
            None => value,
        });
    }
    rebuilt.expect("a cleanup error has a cause chain")
}

fn with_optional_cleanup(primary: RunError, cleanup: Option<RunError>) -> RunError {
    match cleanup {
        Some(cleanup) => with_cleanup_error(primary, cleanup),
        None => primary,
    }
}

fn stop_timeout_watch(watch: &mut Option<ProcessTimeoutWatch>) -> Option<ProcessTimeoutOutcome> {
    watch.take().map(|mut watch| watch.stop_and_join())
}

#[derive(Clone, Copy)]
enum ProcessTimeoutControl {
    Monitoring,
    StopRequested,
    Finished,
}

enum ProcessTimeoutOutcome {
    Completed,
    TimedOut {
        signal_error: Option<RunError>,
        child_identity_lost: bool,
    },
    Failed(ProcessTimeoutFailure),
    Stopped,
}

enum ProcessStreamTimeout {
    Watching(ProcessTimeoutWatch),
    TimedOut(Option<RunError>),
}

struct ProcessTimeoutFailure {
    error: RunError,
    child_identity_lost: bool,
}

enum ChildIdentityObservation {
    Running,
    Exited,
    Lost,
}

enum ChildWait {
    Running,
    Event(WaitEvent),
    OwnershipLost,
}

struct ProcessTimeoutWatch {
    control: Arc<Mutex<ProcessTimeoutControl>>,
    worker: Option<std::thread::JoinHandle<ProcessTimeoutOutcome>>,
    identity: TimedChildIdentity,
    group: ProcessGroup,
}

impl ProcessTimeoutWatch {
    fn start(
        group: ProcessGroup,
        stdout: Option<BorrowedFd<'_>>,
        deadline: Instant,
        identity: TimedChildIdentity,
    ) -> Result<Self, RunError> {
        let stdout = stdout
            .map(|stdout| rio::fcntl_dupfd_cloexec(stdout, 0))
            .transpose()
            .map_err(|error| RunError::host("io", &error))?;
        let control = Arc::new(Mutex::new(ProcessTimeoutControl::Monitoring));
        let worker_control = Arc::clone(&control);
        let watch_identity = identity.clone();
        let worker = std::thread::Builder::new()
            .name("xsh-process-timeout".to_string())
            .spawn(move || {
                match catch_unwind(AssertUnwindSafe(|| {
                    process_timeout_watch_loop(
                        group,
                        stdout,
                        deadline,
                        identity.clone(),
                        Arc::clone(&worker_control),
                    )
                })) {
                    Ok(outcome) => outcome,
                    Err(_) => fail_process_timeout_watch(
                        &identity,
                        group,
                        &worker_control,
                        RunError::new("io", "process timeout monitor panicked"),
                    ),
                }
            })
            .map_err(map_wait_error)?;
        Ok(Self {
            control,
            worker: Some(worker),
            identity: watch_identity,
            group,
        })
    }

    fn is_finished(&self) -> bool {
        self.worker.as_ref().is_some_and(std::thread::JoinHandle::is_finished)
    }

    fn request_stop(&self) {
        let mut control = self
            .control
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(*control, ProcessTimeoutControl::Monitoring) {
            *control = ProcessTimeoutControl::StopRequested;
        }
    }

    fn finish(&mut self) -> ProcessTimeoutOutcome {
        let Some(worker) = self.worker.take() else {
            return ProcessTimeoutOutcome::Failed(ProcessTimeoutFailure {
                error: RunError::new("io", "process timeout monitor was already joined"),
                child_identity_lost: false,
            });
        };
        match worker.join() {
            Ok(outcome) => outcome,
            Err(_) => fail_process_timeout_watch(
                &self.identity,
                self.group,
                &self.control,
                RunError::new("io", "process timeout monitor panicked"),
            ),
        }
    }

    fn try_finish(&mut self) -> Option<ProcessTimeoutOutcome> {
        if !self.is_finished() {
            return None;
        }
        Some(self.finish())
    }

    fn stop_and_join(&mut self) -> ProcessTimeoutOutcome {
        self.request_stop();
        self.finish()
    }
}

impl Drop for ProcessTimeoutWatch {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.stop_and_join();
        }
    }
}

fn process_timeout_watch_loop(
    group: ProcessGroup,
    stdout: Option<OwnedFd>,
    deadline: Instant,
    identity: TimedChildIdentity,
    control: Arc<Mutex<ProcessTimeoutControl>>,
) -> ProcessTimeoutOutcome {
    let mut stdout_closed = stdout.is_none();
    loop {
        if process_timeout_stop_requested(&control) {
            return ProcessTimeoutOutcome::Stopped;
        }
        let child_exited = match identity.observe() {
            Ok(ChildIdentityObservation::Exited) => true,
            Ok(ChildIdentityObservation::Running) => false,
            Ok(ChildIdentityObservation::Lost) => {
                return finish_process_timeout_watch(
                    &control,
                    ProcessTimeoutOutcome::Failed(ProcessTimeoutFailure {
                        error: RunError::new("io", "child process identity was lost"),
                        child_identity_lost: true,
                    }),
                );
            }
            Err(error) => {
                return fail_process_timeout_watch(&identity, group, &control, error);
            }
        };
        if child_exited && stdout_closed && Instant::now() < deadline {
            return finish_process_timeout_watch(&control, ProcessTimeoutOutcome::Completed);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            if !claim_process_timeout_watch(&control) {
                return ProcessTimeoutOutcome::Stopped;
            }
            // A missing launch group is not proof that its direct child has
            // exited: the child may have joined another group. Check its
            // retained identity again before sending the direct signal.
            let group_signal = identity.signal_group_checked(group, libc::SIGKILL);
            let direct_signal = if matches!(group_signal, Ok(false)) {
                Ok(false)
            } else {
                identity.signal_process_checked(libc::SIGKILL)
            };
            let mut signal_error = None;
            let mut child_identity_lost = false;
            for signal in [group_signal, direct_signal] {
                match signal {
                    Ok(true) => {}
                    Ok(false) if !child_identity_lost => {
                        child_identity_lost = true;
                        record_stream_failure(&mut signal_error, RunError::new("io", "child process identity was lost"));
                    }
                    Ok(false) => {}
                    Err(error) => record_stream_failure(&mut signal_error, error),
                }
            }
            return ProcessTimeoutOutcome::TimedOut {
                signal_error,
                child_identity_lost,
            };
        }
        let poll_for = remaining.min(WAIT_POLL);
        if !stdout_closed {
            let Some(stdout) = stdout.as_ref() else {
                stdout_closed = true;
                continue;
            };
            let timeout =
                revent::Timespec::try_from(poll_for).expect("WAIT_POLL fits Timespec");
            let mut pollfds = [revent::PollFd::new(stdout, revent::PollFlags::HUP)];
            match revent::poll(&mut pollfds, Some(&timeout)) {
                Ok(_) => {
                    let events = pollfds[0].revents();
                    if events.contains(revent::PollFlags::NVAL) {
                        return fail_process_timeout_watch(
                            &identity,
                            group,
                            &control,
                            RunError::new(
                                "io",
                                "process stdout monitor received an invalid descriptor",
                            ),
                        );
                    }
                    if events.contains(revent::PollFlags::ERR) {
                        return fail_process_timeout_watch(
                            &identity,
                            group,
                            &control,
                            RunError::new(
                                "io",
                                "process stdout monitor received a poll error",
                            ),
                        );
                    }
                    stdout_closed = events.contains(revent::PollFlags::HUP);
                }
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => {
                    return fail_process_timeout_watch(
                        &identity,
                        group,
                        &control,
                        map_wait_error(io::Error::from(error)),
                    );
                }
            }
        } else {
            std::thread::sleep(poll_for);
        }
    }
}

fn fail_process_timeout_watch(
    identity: &TimedChildIdentity,
    group: ProcessGroup,
    control: &Mutex<ProcessTimeoutControl>,
    mut error: RunError,
) -> ProcessTimeoutOutcome {
    let mut child_identity_lost = false;
    match identity.signal_group_checked(group, libc::SIGKILL) {
        Ok(true) => {}
        Ok(false) => {
            child_identity_lost = true;
            error = with_cleanup_error(
                error,
                RunError::new("io", "child process identity was lost"),
            );
        }
        Err(group_error) => match identity.signal_process_checked(libc::SIGKILL) {
            Ok(true) => error = with_cleanup_error(error, group_error),
            Ok(false) => {
                child_identity_lost = true;
                error = with_cleanup_error(
                    with_cleanup_error(
                        error,
                        group_error,
                    ),
                    RunError::new("io", "child process identity was lost"),
                );
            }
            Err(child_error) => {
                error = with_cleanup_error(
                    with_cleanup_error(error, group_error),
                    child_error,
                );
            }
        },
    }
    finish_process_timeout_watch(
        control,
        ProcessTimeoutOutcome::Failed(ProcessTimeoutFailure {
            error,
            child_identity_lost,
        }),
    )
}

fn process_timeout_stop_requested(control: &Mutex<ProcessTimeoutControl>) -> bool {
    let mut control = control
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if matches!(*control, ProcessTimeoutControl::StopRequested) {
        *control = ProcessTimeoutControl::Finished;
        true
    } else {
        false
    }
}

fn claim_process_timeout_watch(control: &Mutex<ProcessTimeoutControl>) -> bool {
    let mut control = control
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match *control {
        ProcessTimeoutControl::Monitoring => {
            *control = ProcessTimeoutControl::Finished;
            true
        }
        ProcessTimeoutControl::StopRequested => {
            *control = ProcessTimeoutControl::Finished;
            false
        }
        ProcessTimeoutControl::Finished => false,
    }
}

fn finish_process_timeout_watch(
    control: &Mutex<ProcessTimeoutControl>,
    outcome: ProcessTimeoutOutcome,
) -> ProcessTimeoutOutcome {
    if matches!(&outcome, ProcessTimeoutOutcome::Failed(_)) {
        let mut control = control
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *control = ProcessTimeoutControl::Finished;
        return outcome;
    }
    if claim_process_timeout_watch(control) {
        outcome
    } else {
        ProcessTimeoutOutcome::Stopped
    }
}

fn signal_process_group_checked(group: ProcessGroup, signal: i32) -> Result<(), RunError> {
    let pgid = rprocess::Pid::from_raw(group.pgid)
        .ok_or_else(|| RunError::new("io", "process group id is invalid"))?;
    let signal = signal_from_i32(signal)
        .ok_or_else(|| RunError::new("io", "process signal is invalid"))?;
    let result = if group.pid_only {
        rprocess::kill_process(pgid, signal)
    } else {
        rprocess::kill_process_group(pgid, signal)
    };
    if let Err(error) = result {
        let error = io::Error::from(error);
        if !matches!(error.raw_os_error(), Some(libc::ESRCH)) {
            return Err(map_wait_error(error));
        }
    }
    Ok(())
}

fn signal_process_checked(pid: u32, signal: i32) -> Result<(), RunError> {
    #[cfg(test)]
    DIRECT_SIGNAL.with(|hook| hook.set(Some(pid)));
    let pid = rprocess::Pid::from_raw(pid as i32)
        .ok_or_else(|| RunError::new("io", "process id is invalid"))?;
    let signal = signal_from_i32(signal)
        .ok_or_else(|| RunError::new("io", "process signal is invalid"))?;
    if let Err(error) = rprocess::kill_process(pid, signal) {
        let error = io::Error::from(error);
        if !matches!(error.raw_os_error(), Some(libc::ESRCH)) {
            return Err(map_wait_error(error));
        }
    }
    Ok(())
}

fn terminate_stream_child(
    group: ProcessGroup,
    identity: &TimedChildIdentity,
    consumed: &mut bool,
    identity_lost: bool,
) -> Result<Option<(std::process::ExitStatus, Option<ChildUsage>)>, RunError> {
    if identity_lost {
        *consumed = true;
        return Ok(None);
    }
    let mut failure = None;
    if !*consumed {
        match identity.observe() {
            Ok(ChildIdentityObservation::Running | ChildIdentityObservation::Exited) => {}
            Ok(ChildIdentityObservation::Lost) => {
                *consumed = true;
                return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
            }
            Err(error) => {
                failure = Some(error);
            }
        }
    }
    let group_signal = identity.signal_group_checked(group, libc::SIGKILL);
    #[cfg(test)]
    if LOSE_AFTER_GROUP.with(|hook| hook.replace(false)) {
        child_status_authority().invalidate_pid(identity.pid);
    }
    let direct_signal = if *consumed || matches!(group_signal, Ok(false)) {
        Ok(true)
    } else {
        identity.signal_process_checked(libc::SIGKILL)
    };
    #[cfg(target_os = "macos")]
    let only_group_failure = failure.is_none() && group_signal.is_err() && matches!(direct_signal, Ok(true));
    for signal in [group_signal, direct_signal] {
        match signal {
            Ok(true) => {}
            Ok(false) => {
                *consumed = true;
                let error = map_wait_error(io::Error::from_raw_os_error(libc::ECHILD));
                return Err(failure.map_or(error.clone(), |primary| {
                    with_cleanup_error(primary, error)
                }));
            }
            Err(error) => {
                failure = Some(match failure.take() {
                    Some(primary) => with_cleanup_error(primary, error),
                    None => error,
                });
            }
        }
    }
    let status = if *consumed {
        None
    } else {
        match reap_canceled_stream(identity) {
            Ok(StreamWaitOutcome::Reaped(status)) => {
                *consumed = true;
                Some(status)
            }
            Ok(StreamWaitOutcome::HandedToReaper) => {
                *consumed = true;
                let error = RunError::new(
                    "io",
                    "could not reap canceled process stream after SIGKILL",
                );
                record_stream_failure(&mut failure, error);
                None
            }
            Ok(StreamWaitOutcome::OwnershipLost) => {
                *consumed = true;
                let error = map_wait_error(io::Error::from_raw_os_error(libc::ECHILD));
                record_stream_failure(&mut failure, error);
                None
            }
            Err(error) => {
                record_stream_failure(&mut failure, error);
                None
            }
        }
    };
    #[cfg(target_os = "macos")]
    // Darwin can return EPERM for a group whose last member is exiting.
    if only_group_failure && status.is_some()
        && let Some(pgid) = rprocess::Pid::from_raw(group.pgid)
        && rprocess::test_kill_process_group(pgid) == Err(rio::Errno::SRCH)
    {
        return Ok(status);
    }
    if let Some(error) = failure {
        Err(error)
    } else {
        Ok(status)
    }
}

fn record_stream_failure(failure: &mut Option<RunError>, error: RunError) {
    *failure = Some(match failure.take() {
        Some(primary) => with_cleanup_error(primary, error),
        None => error,
    });
}

enum StreamWaitOutcome {
    Reaped((std::process::ExitStatus, Option<ChildUsage>)),
    HandedToReaper,
    OwnershipLost,
}

fn reap_canceled_stream(
    identity: &TimedChildIdentity,
) -> Result<StreamWaitOutcome, RunError> {
    wait_stream_exit(identity, Some(canceled_reap_deadline()))
}

fn canceled_reap_deadline() -> Instant {
    #[cfg(test)]
    if EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.replace(false)) {
        return Instant::now();
    }
    Instant::now() + CANCELLATION_GRACE
}

fn wait_stream_exit(
    identity: &TimedChildIdentity,
    deadline: Option<Instant>,
) -> Result<StreamWaitOutcome, RunError> {
    let mut exit_fd = None;
    loop {
        let remaining = deadline.map_or(WAIT_POLL, |end| end.saturating_duration_since(Instant::now()));
        let overdue = deadline.is_some() && remaining.is_zero();
        if overdue && release_stream_to_reaper(identity)? {
            return Ok(StreamWaitOutcome::HandedToReaper);
        }
        match identity.poll_wait(rprocess::WaitOptions::NOHANG)? {
            ChildWait::Event(event)
                if wifexited(event.status) || wifsignaled(event.status) =>
            {
                return Ok(StreamWaitOutcome::Reaped((
                    std::process::ExitStatus::from_raw(event.status),
                    Some(event.usage),
                )));
            }
            ChildWait::OwnershipLost => return Ok(StreamWaitOutcome::OwnershipLost),
            ChildWait::Running | ChildWait::Event(_) => {}
        }
        let fd = exit_fd.get_or_insert_with(|| open_child_exit_fd(identity.pid));
        await_child_exit(fd.iter(), if overdue { WAIT_POLL } else { remaining.min(WAIT_POLL) });
    }
}

pub(crate) struct ProcessStream {
    child: ManagedChild,
    identity: TimedChildIdentity,
    stdout: Option<ChildStdout>,
    timeout: Option<ProcessStreamTimeout>,
    status: Option<ProcessStatus>,
    cancellation: Option<Cancellation>,
    captured: usize,
    _foreground: Option<ForegroundTerminal>,
    // Keep a late-reaping worker admitted until the timed stream ends.
    _timeout_reaper: Option<CaptureReaperReservation>,
}

impl ProcessStream {
    pub(crate) fn start(
        invocation: &ProcessInvocation,
        policy: &mut dyn CancellationPolicy,
    ) -> Result<Self, RunError> {
        let timeout_reaper = invocation.timeout.map(|_| CaptureReaperReservation::acquire()).transpose()?;
        let mut options = SpawnManagedOptions::inherited_process_group();
        options.stdout = ManagedStdio::Piped;
        let (mut child, mut timeout_watch, identity) = spawn_stream_managed(invocation, options, policy)?;
        let stdout = child.child.stdout.take();
        if let Some(stdout) = &stdout
            && let Err(error) = set_nonblocking(stdout.as_fd())
        {
            return Err(cleanup_stream_spawn_failure(
                error,
                child.process_group(),
                &identity,
                &mut timeout_watch,
            ));
        }
        let foreground = ForegroundTerminal::take_for_started(child.process_group());
        Ok(Self {
            child,
            identity,
            stdout,
            timeout: timeout_watch.map(ProcessStreamTimeout::Watching),
            status: None,
            cancellation: None,
            captured: 0,
            _foreground: foreground,
            _timeout_reaper: timeout_reaper,
        })
    }

    pub(crate) fn next(
        &mut self,
        policy: &mut dyn CancellationPolicy,
        wait_ns: Option<&mut u64>,
    ) -> Result<Option<Vec<u8>>, RunError> {
        let mut wait_ns = wait_ns;
        loop {
            self.update_timeout_watch()?;
            if let Some(error) = &self.child.input_error {
                return Err(error.clone());
            }
            if let Err(error) = feed_input(&mut self.child.input) {
                self.child.input = None;
                self.child.input_error = Some(error.clone());
                return Err(error);
            }
            if let Some(stdout) = &self.stdout {
                let mut bytes = vec![0; 8192];
                match rio::read(stdout.as_fd(), &mut bytes) {
                    Ok(0) => self.stdout = None,
                    Ok(count) => {
                        self.captured += count;
                        if self.captured > CAPTURE_LIMIT {
                            return Err(RunError::new(
                                "capture-limit",
                                "streamed stdout exceeded the capture limit",
                            ));
                        }
                        bytes.truncate(count);
                        return Ok(Some(bytes));
                    }
                    Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INTR) => {}
                    Err(error) => return Err(RunError::host("io", &error)),
                }
            }
            if self.status.is_none()
                && !matches!(self.timeout.as_ref(), Some(ProcessStreamTimeout::Watching(_)))
            {
                if self.child.deadline.is_none() && self.stdout.is_some() {
                    // An untimed stream can still receive output from another
                    // member after its leader exits. Keep the leader waitable
                    // while ordinary stream cleanup may still need the group.
                    match self.identity.observe()? {
                        ChildIdentityObservation::Running => {}
                        ChildIdentityObservation::Exited => self.child.input = None,
                        ChildIdentityObservation::Lost => {
                            return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
                        }
                    }
                } else {
                    match poll_stream_child(&mut self.child, &self.identity)? {
                        ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => {
                            self.child.consumed = true;
                            self.status = Some(status);
                            policy.process_group_finished(self.child.process_group());
                        }
                        _ => {}
                    }
                }
            }
            if let Some(status) = &self.status
                && self.stdout.is_none()
            {
                if self.is_timed_out() {
                    let error = self.timeout_error(Some(status.clone()));
                    return Err(abort_scope(&mut self.child.cgroup, error));
                }
                if let Some(cancellation) = &self.cancellation {
                    let error = cancellation.error(Some(status.clone()));
                    return Err(abort_scope(&mut self.child.cgroup, error));
                }
                if let Some(error) =
                    completion_error(status, &[self.child.accepted_exit_codes], true)
                {
                    return Err(error);
                }
                return Ok(None);
            }
            if self.is_timed_out() {
                self.stdout = None;
                let error = if self.identity.is_valid() {
                    self.finish_timed_out_pull()
                } else {
                    self.child.consumed = true;
                    self.timeout_error(None)
                };
                return Err(abort_scope(&mut self.child.cgroup, error));
            }
            check_cancellation(
                self.child.process_group(),
                std::slice::from_ref(&self.identity),
                &mut self.cancellation,
                policy,
            );
            // The stream's owner stops and reaps the child after an error.
            if let Some(canceled) = self.cancellation.filter(Cancellation::reap_overdue) {
                return Err(canceled.error(None));
            }
            let started = wait_ns.as_ref().map(|_| std::time::Instant::now());
            std::thread::sleep(WAIT_POLL);
            if let (Some(total), Some(started)) = (wait_ns.as_deref_mut(), started) {
                *total = total.saturating_add(started.elapsed().as_nanos().try_into().unwrap_or(u64::MAX));
            }
        }
    }

    fn update_timeout_watch(&mut self) -> Result<(), RunError> {
        let outcome = match self.timeout.as_mut() {
            Some(ProcessStreamTimeout::Watching(watch)) => watch.try_finish(),
            Some(ProcessStreamTimeout::TimedOut(_)) | None => None,
        };
        let Some(outcome) = outcome else {
            return Ok(());
        };
        match outcome {
            ProcessTimeoutOutcome::Completed => {
                self.timeout = None;
                Ok(())
            }
            ProcessTimeoutOutcome::TimedOut { signal_error, .. } => {
                self.timeout = Some(ProcessStreamTimeout::TimedOut(signal_error));
                Ok(())
            }
            ProcessTimeoutOutcome::Failed(failure) => {
                self.timeout = None;
                let error = self.cleanup_after_timeout_watch_failure(
                    failure.error,
                    failure.child_identity_lost,
                );
                Err(abort_scope(&mut self.child.cgroup, error))
            }
            ProcessTimeoutOutcome::Stopped => {
                self.timeout = None;
                let error = self.cleanup_after_timeout_watch_failure(RunError::new(
                    "io",
                    "process timeout monitor stopped before the stream ended",
                ), false);
                Err(abort_scope(&mut self.child.cgroup, error))
            }
        }
    }

    fn cleanup_after_timeout_watch_failure(
        &mut self,
        mut error: RunError,
        identity_lost: bool,
    ) -> RunError {
        self.stdout = None;
        let group = self.child.process_group();
        match terminate_stream_child(
            group,
            &self.identity,
            &mut self.child.consumed,
            identity_lost,
        ) {
            Ok(Some((status, usage))) => {
                let status = process_status(status, 0, &self.child.target, Some(self.child.pid), usage);
                self.status = Some(status.clone());
                error = error.with_status(status);
            }
            Ok(None) => {}
            Err(cleanup_error) => error = with_cleanup_error(error, cleanup_error),
        }
        self.child.input = None;
        error
    }

    fn finish_timed_out_pull(&mut self) -> RunError {
        if self.child.consumed || self.status.is_some() {
            return self.timeout_error(self.status.clone());
        }
        let status = match reap_canceled_stream(&self.identity) {
            Ok(StreamWaitOutcome::Reaped((status, usage))) => {
                self.child.consumed = true;
                let status = process_status(status, 0, &self.child.target, Some(self.child.pid), usage);
                self.status = Some(status.clone());
                Some(status)
            }
            Ok(StreamWaitOutcome::HandedToReaper) => {
                // A successful handoff is not a cleanup failure. Only the
                // background reaper can observe the child's eventual status.
                self.child.consumed = true;
                None
            }
            Ok(StreamWaitOutcome::OwnershipLost) => {
                self.child.consumed = true;
                let cleanup = map_wait_error(io::Error::from_raw_os_error(libc::ECHILD));
                return with_cleanup_error(self.timeout_error(None), cleanup);
            }
            Err(cleanup) => return with_cleanup_error(self.timeout_error(None), cleanup),
        };
        self.timeout_error(status)
    }

    fn timeout_error(&self, status: Option<ProcessStatus>) -> RunError {
        let error = status.map_or_else(
            || RunError::new("timeout", "process timed out"),
            |status| RunError::new("timeout", "process timed out").with_status(status),
        );
        self.timeout_signal_error()
            .map_or(error.clone(), |cleanup| with_cleanup_error(error, cleanup.clone()))
    }

    fn timeout_signal_error(&self) -> Option<&RunError> {
        match self.timeout.as_ref() {
            Some(ProcessStreamTimeout::TimedOut(error)) => error.as_ref(),
            Some(ProcessStreamTimeout::Watching(_)) | None => None,
        }
    }

    fn is_timed_out(&self) -> bool {
        matches!(self.timeout.as_ref(), Some(ProcessStreamTimeout::TimedOut(_)))
    }

    pub(crate) fn process_group(&self) -> ProcessGroup {
        self.child.process_group()
    }

    pub(crate) fn timed_child_identity(&self) -> Option<TimedChildIdentity> {
        Some(self.identity.clone())
    }

    pub(crate) fn end(&self, error: Option<RunError>) -> ProcessEnd {
        ProcessEnd {
            pid: Some(self.child.pid),
            status: self.status.clone().or_else(|| {
                error
                    .as_ref()
                    .and_then(|error| error.status.as_deref().cloned())
            }),
            error,
        }
    }

    pub(crate) fn cancel(
        &mut self,
        reported_error: Option<&RunError>,
    ) -> Result<(), RunError> {
        let mut failure = None;
        let mut identity_lost = false;
        if let Some(timeout) = self.timeout.take() {
            match timeout {
                ProcessStreamTimeout::Watching(mut timeout_watch) => {
                    match timeout_watch.stop_and_join() {
                        ProcessTimeoutOutcome::TimedOut { signal_error, .. } => {
                            self.timeout = Some(ProcessStreamTimeout::TimedOut(signal_error));
                        }
                        ProcessTimeoutOutcome::Failed(watch_failure) => {
                            identity_lost = watch_failure.child_identity_lost;
                            failure = Some(watch_failure.error);
                        }
                        ProcessTimeoutOutcome::Completed | ProcessTimeoutOutcome::Stopped => {}
                    }
                }
                ProcessStreamTimeout::TimedOut(signal_error) => {
                    self.timeout = Some(ProcessStreamTimeout::TimedOut(signal_error));
                }
            }
        }
        self.child.input = None;
        let had_stdout = self.stdout.take().is_some();
        let unfinished = had_stdout || !self.child.consumed;
        if had_stdout && self.child.consumed && self.child.deadline.is_none() {
            failure = signal_process_group_checked(self.child.process_group(), libc::SIGKILL).err();
        } else if had_stdout || !self.child.consumed {
            let group = self.child.process_group();
            match terminate_stream_child(
                group,
                &self.identity,
                &mut self.child.consumed,
                identity_lost,
            ) {
                Ok(Some((status, usage))) => {
                    self.status = Some(process_status(
                        status,
                        0,
                        &self.child.target,
                        Some(self.child.pid),
                        usage,
                    ));
                }
                Ok(None) => {}
                Err(error) => {
                    failure = Some(match failure.take() {
                        Some(primary) => with_cleanup_error(primary, error),
                        None => error,
                    });
                }
            }
        }
        if unfinished && let Err(error) = self.child.cgroup.abort() {
            record_stream_failure(&mut failure, map_cgroup_error(error));
        }
        if self.is_timed_out()
            && !reported_error.is_some_and(|error| error.kind == "timeout")
        {
            let timeout = self.timeout_error(self.status.clone());
            failure = Some(match failure.take() {
                Some(cleanup) => with_cleanup_error(timeout, cleanup),
                None => timeout,
            });
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

fn finish_stream_reap(identity: &TimedChildIdentity) -> Result<(), RunError> {
    if let Err(error) = wait_stream_exit(identity, Some(Instant::now())) {
        return Err(match wait_stream_exit(identity, None) {
            Ok(_) => error,
            Err(cleanup) => with_cleanup_error(error, cleanup),
        });
    }
    Ok(())
}

impl Drop for ProcessStream {
    fn drop(&mut self) {
        let _ = self.cancel(None);
        if !self.child.consumed {
            let _ = finish_stream_reap(&self.identity);
        }
    }
}

#[allow(dead_code)]
pub fn poll_managed(child: &mut ManagedChild) -> Result<ChildWaitOutcome, RunError> {
    waitpid_managed(child, WaitMode::Nonblocking)
}

fn poll_stream_child(
    child: &mut ManagedChild,
    identity: &TimedChildIdentity,
) -> Result<ChildWaitOutcome, RunError> {
    if child.consumed {
        return Ok(ChildWaitOutcome::StillRunning);
    }
    let flags = rprocess::WaitOptions::NOHANG | rprocess::WaitOptions::UNTRACED;
    match identity.poll_wait(flags)? {
        ChildWait::Running => Ok(ChildWaitOutcome::StillRunning),
        ChildWait::OwnershipLost => {
            Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)))
        }
        ChildWait::Event(event) => {
            let outcome = child_wait_outcome_from_raw(
                event.status,
                0,
                &child.target,
                Some(child.pid),
            )
            .charged(event.usage);
            if matches!(
                outcome,
                ChildWaitOutcome::Exited(_) | ChildWaitOutcome::Signaled(_)
            ) {
                child.consumed = true;
                child.input = None;
            }
            Ok(outcome)
        }
    }
}

pub fn wait_managed(
    child: &mut ManagedChild,
    mode: WaitMode,
    policy: &mut dyn CancellationPolicy,
) -> Result<(ChildWaitOutcome, Option<Cancellation>), RunError> {
    policy.before_shared_stdio();
    if child.duplex {
        child.close_duplex_stdin();
    }
    let mut cancellation = None;
    let mut exit_fd: Option<Option<OwnedFd>> = None;
    loop {
        let ending = child.group_id().is_some()
            && !child.consumed
            && cancelled_group_is_ending(cancellation.as_ref(), child.process_group());
        let outcome = if ending {
            drive_managed_input(child)?;
            ChildWaitOutcome::StillRunning
        } else {
            waitpid_managed(child, mode)?
        };
        match outcome {
            ChildWaitOutcome::StillRunning => {}
            ChildWaitOutcome::Stopped { .. } if mode == WaitMode::Script => {}
            ChildWaitOutcome::Stopped { signal }
                if ForegroundTerminal::stopped_before_handover(child.process_group(), signal) =>
            {
                child.process_group().signal(libc::SIGCONT);
            }
            outcome => {
                if matches!(
                    outcome,
                    ChildWaitOutcome::Exited(_) | ChildWaitOutcome::Signaled(_)
                ) {
                    policy.process_group_finished(child.process_group());
                    child.consumed = true;
                }
                if let Some(canceled) = cancellation
                    && let ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) = &outcome
                    && let Err(cleanup) = child.cgroup.abort()
                {
                    return Err(with_cleanup_error(canceled.error(Some(status.clone())), map_cgroup_error(cleanup)));
                }
                if cancellation.is_none()
                    && let ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) =
                        &outcome
                    && let Some(error) = child.completion_error(status)
                {
                    return Err(error);
                }
                return Ok((outcome, cancellation));
            }
        }
        if timeout_elapsed(child.deadline) {
            return Err(expire_managed(child));
        }
        check_cancellation(
            child.process_group(), std::slice::from_ref(&child.identity),
            &mut cancellation, policy,
        );
        if child.duplex && child.discard_duplex_output() {
            continue;
        }
        if ending {
            std::thread::sleep(WAIT_POLL);
            continue;
        }
        let exit_fd = exit_fd.get_or_insert_with(|| open_child_exit_fd(child.pid));
        await_child_exit(exit_fd.iter(), WAIT_POLL);
    }
}

/// Polls like `poll_managed`, and ends a child that ran past its deadline.
pub(crate) fn poll_managed_with_deadline(child: &mut ManagedChild) -> Result<ChildWaitOutcome, RunError> {
    match poll_managed(child)? {
        ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning
            if !child.consumed && timeout_elapsed(child.deadline) => Err(expire_managed(child)),
        outcome => Ok(outcome),
    }
}

/// Ends a child at its deadline together with every process in its scope.
fn expire_managed(child: &mut ManagedChild) -> RunError {
    let error = finish_managed_timeout(child);
    abort_scope(&mut child.cgroup, error)
}

fn finish_managed_timeout(child: &mut ManagedChild) -> RunError {
    let timeout = RunError::new("timeout", "process timed out");
    if !child.identity.signal_for_cancellation(child.process_group(), libc::SIGKILL) {
        return with_cleanup_error(
            timeout, RunError::new("cancel", "child signal ownership was lost"),
        );
    }
    // Stop driving stdin while termination is in progress. The reaper owns
    // the wait if the kernel cannot report the verified child's exit promptly.
    child.input = None;
    match reap_canceled_stream(&child.identity) {
        Ok(StreamWaitOutcome::Reaped((status, usage))) => {
            child.consumed = true;
            timeout.with_status(process_status(status, 0, &child.target, Some(child.pid), usage))
        }
        Ok(StreamWaitOutcome::HandedToReaper) => {
            child.consumed = true;
            timeout
        }
        Ok(StreamWaitOutcome::OwnershipLost) => {
            child.consumed = true;
            with_cleanup_error(timeout, map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)))
        }
        Err(cleanup) => {
            // If the reaper cannot take ownership, preserve the original
            // blocking cleanup rather than dropping the still-owned wait.
            // This exceptional fallback has no independent time limit.
            let error = with_cleanup_error(timeout, cleanup);
            match waitpid_blocking_until_exit(child) {
                Ok(ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status)) => {
                    error.with_status(status)
                }
                Ok(ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning) => error,
                Err(wait_error) => with_cleanup_error(error, wait_error),
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn open_child_exit_fd(pid: u32) -> Option<OwnedFd> {
    let pid = rprocess::Pid::from_raw(i32::try_from(pid).ok()?)?;
    rprocess::pidfd_open(pid, rprocess::PidfdFlags::empty()).ok()
}

#[cfg(target_os = "macos")]
pub(crate) fn open_child_exit_fd(pid: u32) -> Option<OwnedFd> {
    use rustix::event::kqueue::{Event, EventFilter, EventFlags, ProcessEvents, kevent, kqueue};

    let queue = kqueue().ok()?;
    rio::fcntl_setfd(&queue, rio::FdFlags::CLOEXEC).ok()?;
    let pid = rprocess::Pid::from_raw(i32::try_from(pid).ok()?)?;
    let exit = Event::new(EventFilter::Proc { pid, flags: ProcessEvents::EXIT }, EventFlags::ADD | EventFlags::ONESHOT, std::ptr::null_mut());
    let mut received: Vec<Event> = Vec::new();
    // SAFETY: the change list names a process, not a descriptor, so no
    // descriptor must outlive the queue.
    match unsafe { kevent(&queue, &[exit], &mut received, Some(Duration::ZERO)) } {
        Ok(_) => Some(queue),
        Err(rio::Errno::SRCH) => {
            let (reader, writer) = io::pipe().ok()?;
            drop(writer);
            Some(reader.into())
        }
        Err(_) => None,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(crate) fn open_child_exit_fd(_pid: u32) -> Option<OwnedFd> {
    None
}

pub(crate) fn await_child_exit<'fd>(exit_fds: impl Iterator<Item = &'fd OwnedFd>, limit: Duration) {
    let wake = open_signal_wake_reader();
    let mut pollfds: Vec<revent::PollFd<'fd>> = exit_fds
        .map(|fd| revent::PollFd::from_borrowed_fd(fd.as_fd(), revent::PollFlags::IN))
        .collect();
    if pollfds.is_empty() {
        std::thread::sleep(limit);
        return;
    }
    let wake_index = wake.map(|wake| {
        let index = pollfds.len();
        pollfds.push(revent::PollFd::from_borrowed_fd(wake, revent::PollFlags::IN));
        index
    });
    let timeout = revent::Timespec::try_from(limit).expect("a wait poll fits Timespec");
    match revent::poll(&mut pollfds, Some(&timeout)) {
        Ok(_) => {
            if wake_index.is_some_and(|index| !pollfds[index].revents().is_empty()) {
                drain_signal_wake();
            }
        }
        Err(rustix::io::Errno::INTR) => {}
        Err(_) => std::thread::sleep(limit),
    }
}

/// How long a group is given to empty after SIGKILL before cancel reports it.
const GROUP_KILL_LIMIT: Duration = Duration::from_secs(5);

/// Cancels one child. A child that leads its own group ends the whole group:
/// see `cancel_group_leader`. Any other child is signalled alone.
#[allow(dead_code)]
pub fn cancel_managed(
    mut child: ManagedChild,
    signal: i32,
    kill_after: Duration,
) -> Result<Option<ProcessStatus>, RunError> {
    if child.consumed {
        return Ok(None);
    }
    let group = child.process_group();
    let started = Instant::now();
    let canceled = if !child.identity.signal_for_cancellation(group, signal) {
        Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)))
    } else if child.group_id().is_some() {
        cancel_group_leader(&mut child, group, started, kill_after)
    } else {
        cancel_child_only(&mut child, group, started, kill_after)
    };
    let status = canceled.map_err(|error| abort_scope(&mut child.cgroup, error))?;
    child.cgroup.abort().map_err(map_cgroup_error)?;
    Ok(status)
}

fn cancel_child_only(
    child: &mut ManagedChild,
    group: ProcessGroup,
    started: Instant,
    kill_after: Duration,
) -> Result<Option<ProcessStatus>, RunError> {
    let mut killed = false;
    loop {
        match poll_managed(child)? {
            ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => {
                child.consumed = true;
                return Ok(Some(status));
            }
            ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning => {}
        }
        if !killed && started.elapsed() >= kill_after {
            if !child.identity.signal_for_cancellation(group, libc::SIGKILL) {
                return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
            }
            killed = true;
        }
        std::thread::sleep(WAIT_POLL);
    }
}

enum LeaderState {
    Running,
    ExitedUnreaped,
    NotOurs,
}

/// Looks at the leader without reaping it, so its pid stays allocated.
fn peek_leader(child: &ManagedChild) -> Result<LeaderState, RunError> {
    let Some(pid) = i32::try_from(child.pid).ok().and_then(rprocess::Pid::from_raw) else {
        return Err(RunError::new("wait", "child pid is out of range"));
    };
    loop {
        match rprocess::waitid(
            rprocess::WaitId::Pid(pid),
            rprocess::WaitIdOptions::NOHANG
                | rprocess::WaitIdOptions::EXITED
                | rprocess::WaitIdOptions::NOWAIT,
        ) {
            Ok(Some(_)) => return Ok(LeaderState::ExitedUnreaped),
            Ok(None) => return Ok(LeaderState::Running),
            Err(rustix::io::Errno::INTR) => {}
            Err(rustix::io::Errno::CHILD) => return Ok(LeaderState::NotOurs),
            Err(error) => return Err(map_wait_error(io::Error::from(error))),
        }
    }
}

/// Ends the group the child leads. The leader stays an unreaped zombie until
/// the last group signal is sent: POSIX does not reuse a process id before the
/// process is reaped, nor, while a group with that id exists, before the group
/// ends. The id therefore still names this group for every signal below.
fn cancel_group_leader(
    child: &mut ManagedChild,
    group: ProcessGroup,
    started: Instant,
    kill_after: Duration,
) -> Result<Option<ProcessStatus>, RunError> {
    let mut killed_at: Option<Instant> = None;
    loop {
        let leader_exited = match peek_leader(child)? {
            LeaderState::Running => false,
            LeaderState::ExitedUnreaped => true,
            LeaderState::NotOurs => {
                return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
            }
        };
        if leader_exited && !group_has_live_member(group.id()) {
            break;
        }
        if (killed_at.is_none() && started.elapsed() >= kill_after)
            || (killed_at.is_some() && leader_exited)
        {
            if !child.identity.signal_for_cancellation(group, libc::SIGKILL) {
                return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
            }
            killed_at.get_or_insert_with(Instant::now);
        }
        if killed_at.is_some_and(|at| at.elapsed() >= GROUP_KILL_LIMIT) {
            return Err(RunError::new(
                "cancel",
                "process group still has live members after SIGKILL",
            ));
        }
        std::thread::sleep(WAIT_POLL);
    }
    match waitpid_blocking_until_exit(child)? {
        ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) => {
            child.consumed = true;
            Ok(Some(status))
        }
        ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning => Ok(None),
    }
}

/// Whether any process other than a zombie is still in the group. A zombie
/// leader keeps the group id, and `kill(-pgid, 0)` succeeds for it, so the
/// members are read from the process table. An unreadable table counts as
/// alive, which waits for `kill_after` and then sends SIGKILL.
#[cfg(target_os = "linux")]
fn group_has_live_member(pgid: libc::pid_t) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return true;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.as_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let Ok(stat) = std::fs::read(Path::new("/proc").join(&name).join("stat")) else {
            continue;
        };
        let Some(close) = stat.iter().rposition(|&byte| byte == b')') else {
            return true;
        };
        let mut fields = stat[close + 1..]
            .split(u8::is_ascii_whitespace)
            .filter(|field| !field.is_empty());
        let state = fields.next();
        let _parent = fields.next();
        let member = fields
            .next()
            .and_then(|field| std::str::from_utf8(field).ok())
            .and_then(|field| field.parse::<libc::pid_t>().ok());
        if member == Some(pgid) && !matches!(state, Some(b"Z" | b"X")) {
            return true;
        }
    }
    false
}

/// Lists the processes that `kind` and `argument` select in `proc_listpids`.
#[cfg(target_os = "macos")]
pub(crate) fn macos_list_pids(kind: u32, argument: u32) -> io::Result<Vec<libc::pid_t>> {
    // SAFETY: a null buffer of size zero asks proc_listpids only for the byte count.
    let needed = unsafe { libc::proc_listpids(kind, argument, std::ptr::null_mut(), 0) };
    let needed = usize::try_from(needed).map_err(|_| io::Error::last_os_error())?;
    let mut pids = vec![0i32; needed / size_of::<i32>() + 64];
    let capacity = i32::try_from(pids.len() * size_of::<i32>()).unwrap_or(i32::MAX);
    // SAFETY: `pids` owns at least `capacity` writable bytes.
    let returned = unsafe {
        libc::proc_listpids(kind, argument, pids.as_mut_ptr().cast::<std::ffi::c_void>(), capacity)
    };
    let returned = usize::try_from(returned).map_err(|_| io::Error::last_os_error())?;
    pids.truncate(returned / size_of::<i32>());
    pids.retain(|pid| *pid > 0);
    Ok(pids)
}

/// The process group of `pid`, where 0 names the caller. The group is 0 for a
/// kernel thread and for a group led from outside the caller's PID namespace;
/// `rustix::process::getpgid` cannot return that and asserts against it.
pub(crate) fn process_group_of(pid: libc::pid_t) -> Result<libc::pid_t, rio::Errno> {
    // SAFETY: getpgid only takes and returns integers.
    process_id_result(unsafe { libc::getpgid(pid) })
}

/// The session of `pid`, with the same zeros as [`process_group_of`].
pub(crate) fn session_of(pid: libc::pid_t) -> Result<libc::pid_t, rio::Errno> {
    // SAFETY: getsid only takes and returns integers.
    process_id_result(unsafe { libc::getsid(pid) })
}

fn process_id_result(id: libc::pid_t) -> Result<libc::pid_t, rio::Errno> {
    if id < 0 {
        return Err(rio::Errno::from_io_error(&io::Error::last_os_error()).unwrap_or(rio::Errno::INVAL));
    }
    Ok(id)
}

/// Lists the live processes in `session`, its leader included.
#[cfg(target_os = "macos")]
pub fn session_members(session: libc::pid_t) -> io::Result<Vec<libc::pid_t>> {
    const PROC_ALL_PIDS: u32 = 1;
    let mut pids = macos_list_pids(PROC_ALL_PIDS, 0)?;
    pids.retain(|pid| session_of(*pid).is_ok_and(|id| id == session));
    Ok(pids)
}

#[cfg(target_os = "macos")]
fn group_has_live_member(pgid: libc::pid_t) -> bool {
    use std::ffi::c_void;
    const PROC_PGRP_ONLY: u32 = 2;
    const SZOMB: u32 = 5;
    let Ok(group) = u32::try_from(pgid) else {
        return true;
    };
    let Ok(pids) = macos_list_pids(PROC_PGRP_ONLY, group) else {
        return true;
    };
    pids.into_iter().any(|pid| {
        // SAFETY: proc_bsdinfo is a plain C struct for which all-zero bytes are valid.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = size_of::<libc::proc_bsdinfo>() as i32;
        // SAFETY: `info` is a writable proc_bsdinfo of `size` bytes.
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&raw mut info).cast::<c_void>(),
                size,
            )
        };
        read == size && info.pbi_status != SZOMB && info.pbi_pgid == group
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn group_has_live_member(_pgid: libc::pid_t) -> bool {
    true
}

pub fn release_to_reaper(mut child: ManagedChild) {
    std::thread::spawn(move || {
        let _ = waitpid_blocking_until_exit(&mut child);
    });
}

/// How many children the reaper owns at once. A handoff past it is refused, so
/// the caller keeps the wait until its child exits or a place opens. That bounds
/// the reaper's memory and descriptors without dropping an owned child.
const REAPER_CAPACITY: usize = 64;

struct StreamReaper {
    /// Children handed over that the worker has not collected yet.
    arrivals: Vec<TimedChildIdentity>,
    /// Children the reaper owns: the arrivals and those the worker holds.
    owned: usize,
    running: bool,
    capture_reservations: usize,
}

static REAPER: Mutex<StreamReaper> = Mutex::new(StreamReaper {
    arrivals: Vec::new(),
    owned: 0,
    running: false,
    capture_reservations: 0,
});
static REAPER_WAKE: Condvar = Condvar::new();

impl StreamReaper {
    fn ensure_worker(&mut self) -> Result<(), RunError> {
        if self.running {
            return Ok(());
        }
        #[cfg(test)]
        if FAIL_STREAM_REAPER_START.with(|hook| hook.replace(false)) {
            return Err(map_wait_error(io::Error::other(
                "injected stream reaper worker start failure",
            )));
        }
        // Dropping the handle detaches the worker, so its exit frees everything
        // it held. `running` is the only record of it.
        std::thread::Builder::new().spawn(reaper_worker).map_err(map_wait_error)?;
        self.running = true;
        Ok(())
    }
}

fn reaper_worker() {
    let mut children: Vec<(TimedChildIdentity, Option<OwnedFd>)> = Vec::new();
    let mut retired = 0;
    loop {
        let arrivals = {
            let mut reaper = REAPER.lock().unwrap_or_else(|error| error.into_inner());
            reaper.owned -= retired;
            while children.is_empty() && reaper.arrivals.is_empty() {
                if reaper.capture_reservations == 0 {
                    reaper.running = false;
                    return;
                }
                reaper = REAPER_WAKE.wait(reaper).unwrap_or_else(|error| error.into_inner());
            }
            std::mem::take(&mut reaper.arrivals)
        };
        children.extend(arrivals.into_iter().map(|identity| {
            let exit_fd = open_child_exit_fd(identity.pid);
            (identity, exit_fd)
        }));
        // The limit bounds how long an arrival, or a child without an exit
        // descriptor, waits to be noticed.
        await_child_exit(children.iter().filter_map(|(_, fd)| fd.as_ref()), IDLE_WAIT_POLL);
        let held = children.len();
        children.retain(|(identity, _)| match identity.poll_managed_wait(rprocess::WaitOptions::NOHANG) {
            Ok(ChildWait::Running) | Err(_) => true,
            Ok(ChildWait::Event(event)) => !wifexited(event.status) && !wifsignaled(event.status),
            Ok(ChildWait::OwnershipLost) => false,
        });
        retired = held - children.len();
    }
}

struct CaptureReaperReservation;

impl CaptureReaperReservation {
    fn acquire() -> Result<Self, RunError> {
        #[cfg(test)]
        if FAIL_CAPTURE_REAPER_ADMISSION.with(|hook| hook.replace(false)) {
            return Err(map_wait_error(io::Error::other("injected capture reaper admission failure")));
        }
        let mut reaper = REAPER.lock().unwrap_or_else(|error| error.into_inner());
        reaper.ensure_worker()?;
        reaper.capture_reservations += 1;
        Ok(Self)
    }

}

impl Drop for CaptureReaperReservation {
    fn drop(&mut self) {
        let mut reaper = REAPER.lock().unwrap_or_else(|error| error.into_inner());
        reaper.capture_reservations -= 1;
        REAPER_WAKE.notify_one();
    }
}

/// Returns whether the reaper took the wait. At capacity it does not, and the
/// caller still owns the child.
fn release_stream_to_reaper(identity: &TimedChildIdentity) -> Result<bool, RunError> {
    let mut reaper = REAPER.lock().unwrap_or_else(|error| error.into_inner());
    if reaper.owned == REAPER_CAPACITY {
        return Ok(false);
    }
    reaper.ensure_worker()?;
    reaper.arrivals.push(identity.clone());
    reaper.owned += 1;
    REAPER_WAKE.notify_one();
    Ok(true)
}

struct StartedChild {
    input: Option<InputDelivery>,
    index: usize,
    target: Vec<u8>,
    pid: Option<u32>,
    child: Child,
    identity: TimedChildIdentity,
}

impl StartedChild {
    fn leads(&self, group: ProcessGroup) -> bool {
        self.child.id() as libc::pid_t == group.pgid
    }

    fn record_exit(&mut self, (status, usage): ChildExit) -> ProcessSegmentStatus {
        self.input = None;
        process_segment_status(status, self.index, &self.target, self.pid, usage)
    }
}

impl Borrow<TimedChildIdentity> for StartedChild {
    fn borrow(&self) -> &TimedChildIdentity {
        &self.identity
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProcessGroup {
    pgid: libc::pid_t,
    /// The member is not the group's leader and shares the caller's group, so
    /// `pgid` holds the member's pid and signals must not be sent to the group.
    pid_only: bool,
}

impl ProcessGroup {
    fn from_child(child: &Child) -> Self {
        Self {
            pgid: child.id() as libc::pid_t,
            pid_only: false,
        }
    }

    fn signaling_pid_only(self) -> Self {
        Self {
            pid_only: true,
            ..self
        }
    }

    pub fn from_pgid(pgid: libc::pid_t) -> Self {
        Self {
            pgid,
            pid_only: false,
        }
    }

    /// The group id signals are sent to.
    pub fn id(self) -> libc::pid_t {
        self.pgid
    }

    /// Starts every invocation as one foreground pipeline in a new process
    /// group and returns the job that owns each stage. A stage that cannot
    /// start keeps its refusal in its place while the other stages run.
    pub fn spawn_pipeline_job(
        invocations: &[ProcessInvocation],
    ) -> Result<PipelineJob, RunError> {
        Self::spawn_pipeline_job_with_policy(invocations, &mut DefaultCancellationPolicy)
    }

    /// Like `spawn_pipeline_job`, but `policy` can end a launch that waits for
    /// the other end of a FIFO.
    pub fn spawn_pipeline_job_with_policy(
        invocations: &[ProcessInvocation],
        policy: &mut dyn CancellationPolicy,
    ) -> Result<PipelineJob, RunError> {
        PipelineJob::spawn(invocations, policy)
    }

    pub fn signal(self, signal: i32) {
        signal_process_group(self, signal);
    }

    pub fn kill(self) {
        signal_process_group(self, libc::SIGKILL);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProcessGroupConfig {
    Inherit,
    NewRoot,
    Join(libc::pid_t),
}

impl ProcessGroupConfig {
    fn parent_sets_group(self) -> bool {
        matches!(self, Self::NewRoot | Self::Join(_))
    }
}

pub struct ForegroundTerminal {
    fd: RawFd,
    previous: libc::pid_t,
}

impl ForegroundTerminal {
    /// Hands the terminal to a group this process just started and whose
    /// stops its wait does not report. The kernel stops a member that used
    /// the terminal before this call, so the group is continued.
    fn take_for_started(group: ProcessGroup) -> Option<Self> {
        let terminal = Self::take(group)?;
        group.signal(libc::SIGCONT);
        Some(terminal)
    }

    /// Whether `signal` stopped a member of `group` for using the terminal
    /// before the group had it. The kernel never sends these signals to the
    /// group that holds the terminal.
    fn stopped_before_handover(group: ProcessGroup, signal: i32) -> bool {
        matches!(signal, libc::SIGTTIN | libc::SIGTTOU)
            && !group.pid_only
            && termios::tcgetpgrp(stdio::stdin()).is_ok_and(|holder| holder.as_raw_pid() == group.pgid)
    }

    pub fn take(group: ProcessGroup) -> Option<Self> {
        let fd = libc::STDIN_FILENO;
        if !termios::isatty(stdio::stdin()) {
            return None;
        }
        let previous = termios::tcgetpgrp(stdio::stdin()).ok()?.as_raw_pid();
        if group.pid_only || previous == group.pgid {
            return None;
        }
        if tcsetpgrp_ignoring_ttou(fd, group.pgid).is_ok() {
            Some(Self { fd, previous })
        } else {
            None
        }
    }
}

impl Drop for ForegroundTerminal {
    fn drop(&mut self) {
        let _ = tcsetpgrp_ignoring_ttou(self.fd, self.previous);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cancellation {
    signal: i32,
    started_at: Instant,
    killed_at: Option<Instant>,
}

impl Cancellation {
    fn new(signal: i32) -> Self {
        Self {
            signal,
            started_at: Instant::now(),
            killed_at: None,
        }
    }

    fn reap_overdue(&self) -> bool {
        self.killed_at.is_some_and(|at| at.elapsed() >= GROUP_KILL_LIMIT)
    }

    pub fn error(self, status: Option<ProcessStatus>) -> RunError {
        RunError::canceled(self.signal, status)
    }
}

/// A foreground pipeline whose stages share one process group.
///
/// The job owns every stage until its exit status has been collected. A wait
/// reports stopped stages as well as terminated ones, and `resume` continues
/// the whole job through its process group. A stage that stops on its own
/// stops the rest of the job, so the job reports the stop instead of waiting
/// for a peer that keeps running.
pub struct PipelineJob {
    stages: Vec<JobStage>,
    group: ProcessGroup,
    accepted: Vec<Option<AcceptedExitCodes>>,
    cgroup: CgroupScope,
}

struct JobStage {
    index: usize,
    target: Vec<u8>,
    pid: Option<u32>,
    child: Option<Child>,
    identity: Option<TimedChildIdentity>,
    input: Option<InputDelivery>,
    outcome: ChildWaitOutcome,
}

impl PipelineJob {
    fn spawn(
        invocations: &[ProcessInvocation],
        policy: &mut dyn CancellationPolicy,
    ) -> Result<Self, RunError> {
        if invocations.is_empty() {
            return Err(RunError::new(
                "spawn",
                "a pipeline job needs at least one stage",
            ));
        }
        let mut started = start_pipeline(invocations, false, None, StageFailure::Skip, policy)?;
        let group = match started.group {
            Some(group) => group,
            None => {
                return Err(RunError::new("spawn", "pipeline job did not start")
                    .with_status(started.status(invocations)));
            }
        };
        let refused = started
            .segment_statuses
            .iter()
            .filter(|status| status.is_some())
            .count();
        if started.children.len() + refused != invocations.len() {
            let status = started.status(invocations);
            let _ = stop_pipeline(&mut started.children, group, &mut started.segment_statuses);
            let error = RunError::new(
                "spawn",
                "pipeline job segment failed to start",
            )
            .with_status(status);
            return Err(abort_scope(&mut started.cgroup, error));
        }
        let mut children = started.children.into_iter();
        let mut stages = Vec::with_capacity(invocations.len());
        for (index, invocation) in invocations.iter().enumerate() {
            if let Some(segment) = started.segment_statuses[index].take() {
                stages.push(JobStage {
                    index,
                    target: invocation.target.clone(),
                    pid: None,
                    child: None,
                    identity: None,
                    input: None,
                    outcome: ChildWaitOutcome::Exited(ProcessStatus::from_segments(vec![segment])),
                });
                continue;
            }
            let started = children
                .next()
                .expect("a started pipeline stage exists for every resolved invocation");
            stages.push(JobStage {
                index,
                target: started.target,
                pid: Some(
                    started
                        .pid
                        .expect("a started pipeline stage records its pid"),
                ),
                child: Some(started.child),
                identity: Some(started.identity),
                input: started.input,
                outcome: ChildWaitOutcome::StillRunning,
            });
        }
        Ok(Self {
            stages,
            group,
            accepted: invocation_accept_policies(invocations),
            cgroup: started.cgroup,
        })
    }

    /// The stage pids in pipeline order. A stage that never started has none.
    pub fn pids(&self) -> Vec<u32> {
        self.stages.iter().filter_map(|stage| stage.pid).collect()
    }

    pub fn process_group(&self) -> ProcessGroup {
        self.group
    }

    /// Waits until every stage has either stopped or terminated, then returns
    /// one outcome per stage in pipeline order. The first stop this wait
    /// observes sends `SIGSTOP` to the job's process group, so a stage that
    /// stops on its own never leaves a peer running.
    pub fn wait(&mut self) -> Result<Vec<ChildWaitOutcome>, RunError> {
        let mut stopping = false;
        let mut observed_stop = false;
        loop {
            observed_stop |= self.collect_ready_events()?;
            if observed_stop && !stopping && self.stopped_before_handover() {
                self.resume();
                observed_stop = false;
            }
            if observed_stop && !stopping {
                signal_process_group_checked(self.group, libc::SIGSTOP)?;
                stopping = true;
            }
            if self
                .stages
                .iter()
                .all(|stage| !matches!(stage.outcome, ChildWaitOutcome::StillRunning))
            {
                return Ok(self
                    .stages
                    .iter()
                    .map(|stage| stage.outcome.clone())
                    .collect());
            }
            observed_stop |= self.wait_group_event()?;
        }
    }

    fn stopped_before_handover(&self) -> bool {
        let mut stops = self
            .stages
            .iter()
            .filter_map(|stage| match stage.outcome {
                ChildWaitOutcome::Stopped { signal } => Some(signal),
                _ => None,
            })
            .peekable();
        stops.peek().is_some()
            && stops.all(|signal| ForegroundTerminal::stopped_before_handover(self.group, signal))
    }

    /// Collects the stages that ended while the job was suspended, without
    /// waiting, and reports whether every stage has terminated.
    pub fn poll_terminated(&mut self) -> Result<bool, RunError> {
        self.collect_ready_events()?;
        Ok(self.stages.iter().all(|stage| job_stage_terminated(&stage.outcome)))
    }

    /// The setup failures of the stages that never started, in pipeline order.
    pub fn refusals(&self) -> impl Iterator<Item = &ProcessSegmentStatus> {
        self.stages
            .iter()
            .filter(|stage| stage.pid.is_none())
            .filter_map(|stage| match &stage.outcome {
                ChildWaitOutcome::Exited(status) => Some(status.segments.iter()),
                _ => None,
            })
            .flatten()
    }

    /// The job's status once every stage has stopped or terminated: one
    /// segment per stage in pipeline order, with an upstream stage killed by
    /// `SIGPIPE` tolerated when a later stage stopped reading.
    pub fn status(&self) -> ProcessStatus {
        let mut segments = Vec::new();
        for stage in &self.stages {
            if let ChildWaitOutcome::Exited(status) | ChildWaitOutcome::Signaled(status) =
                &stage.outcome
            {
                segments.extend(status.segments.iter().cloned());
            }
        }
        tolerate_upstream_sigpipe(&mut segments, &self.accepted);
        ProcessStatus::from_segments(segments)
    }

    /// Sends `SIGCONT` to the job's process group and marks every stopped
    /// stage running for the next wait.
    pub fn resume(&mut self) {
        for stage in &mut self.stages {
            if matches!(stage.outcome, ChildWaitOutcome::Stopped { .. }) {
                stage.outcome = ChildWaitOutcome::StillRunning;
            }
        }
        self.group.signal(libc::SIGCONT);
    }

    /// Signals the job's process group. `SIGCONT` resumes the job and
    /// `SIGKILL` terminates it, so both keep the per-stage state consistent
    /// with the next wait.
    pub fn signal(&mut self, signal: i32) {
        match signal {
            libc::SIGCONT => self.resume(),
            libc::SIGKILL => self.kill(),
            _ => self.group.signal(signal),
        }
    }

    /// Sends `SIGKILL` to the job's process group. Stopped stages are marked
    /// running so the next wait reaps them instead of reporting the old stop.
    pub fn kill(&mut self) {
        for stage in &mut self.stages {
            if !job_stage_terminated(&stage.outcome) {
                stage.outcome = ChildWaitOutcome::StillRunning;
            }
        }
        self.kill_group_and_stages();
    }

    fn kill_group_and_stages(&self) {
        self.group.kill();
        for identity in self.stages.iter().filter_map(|stage| stage.identity.as_ref()) {
            let stage = ProcessGroup::from_pgid(identity.pid as libc::pid_t).signaling_pid_only();
            identity.signal_for_cancellation(stage, libc::SIGKILL);
        }
    }

    fn collect_ready_events(&mut self) -> Result<bool, RunError> {
        let mut stopped = false;
        for stage in &mut self.stages {
            if job_stage_terminated(&stage.outcome) {
                continue;
            }
            let Some(pid) = job_stage_pid(stage)? else {
                continue;
            };
            let flags = rprocess::WaitOptions::NOHANG
                | rprocess::WaitOptions::UNTRACED
                | rprocess::WaitOptions::CONTINUED;
            loop {
                match wait4(pid.as_raw_nonzero().get(), flags) {
                    Ok(None) => break,
                    Ok(Some(event)) => {
                        let continued = wifcontinued(event.status);
                        stopped |= record_job_stage(stage, &event);
                        if !continued {
                            break;
                        }
                    }
                    Err(rustix::io::Errno::INTR) => {}
                    Err(error) => return Err(map_wait_error(io::Error::from(error))),
                }
            }
        }
        Ok(stopped)
    }

    fn wait_group_event(&mut self) -> Result<bool, RunError> {
        let pgid = rprocess::Pid::from_raw(self.group.pgid)
            .ok_or_else(|| RunError::new("wait", "job process group is out of range"))?;
        let flags = rprocess::WaitOptions::UNTRACED | rprocess::WaitOptions::CONTINUED;
        loop {
            match wait4(-pgid.as_raw_nonzero().get(), flags) {
                Ok(Some(event)) => {
                    let pid = event.pid.as_raw_pid() as u32;
                    return Ok(self
                        .stages
                        .iter_mut()
                        .find(|stage| stage.pid == Some(pid))
                        .is_some_and(|stage| record_job_stage(stage, &event)));
                }
                Ok(None) => return Ok(false),
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(map_wait_error(io::Error::from(error))),
            }
        }
    }
}

fn job_stage_pid(stage: &JobStage) -> Result<Option<rprocess::Pid>, RunError> {
    stage
        .pid
        .map(|pid| {
            rprocess::Pid::from_raw(pid as i32)
                .ok_or_else(|| RunError::new("wait", "job stage pid is out of range"))
        })
        .transpose()
}

fn job_stage_terminated(outcome: &ChildWaitOutcome) -> bool {
    matches!(
        outcome,
        ChildWaitOutcome::Exited(_) | ChildWaitOutcome::Signaled(_)
    )
}

fn record_job_stage(stage: &mut JobStage, event: &WaitEvent) -> bool {
    let Some(pid) = stage.pid else {
        return false;
    };
    stage.outcome = job_wait_outcome(event, stage.index, &stage.target, pid);
    if job_stage_terminated(&stage.outcome) {
        stage.input = None;
        stage.child = None;
        stage.identity = None;
    }
    matches!(stage.outcome, ChildWaitOutcome::Stopped { .. })
}

fn job_wait_outcome(
    event: &WaitEvent,
    index: usize,
    target: &[u8],
    pid: u32,
) -> ChildWaitOutcome {
    if wifcontinued(event.status) {
        ChildWaitOutcome::StillRunning
    } else {
        child_wait_outcome_from_raw(event.status, index, target, Some(pid)).charged(event.usage)
    }
}

impl Drop for PipelineJob {
    fn drop(&mut self) {
        if self
            .stages
            .iter()
            .all(|stage| job_stage_terminated(&stage.outcome))
        {
            self.cgroup.keep_survivors();
            return;
        }
        self.kill_group_and_stages();
        for stage in &mut self.stages {
            if job_stage_terminated(&stage.outcome) {
                continue;
            }
            stage.input = None;
            let _ = reap_job_stage(stage);
            stage.child = None;
        }
    }
}

fn reap_job_stage(stage: &mut JobStage) -> Result<(), RunError> {
    let Some(pid) = job_stage_pid(stage)? else {
        return Ok(());
    };
    loop {
        match wait4(pid.as_raw_nonzero().get(), rprocess::WaitOptions::empty()) {
            Ok(Some(event)) => {
                record_job_stage(stage, &event);
                return Ok(());
            }
            Ok(None) => return Ok(()),
            Err(rustix::io::Errno::INTR) => {}
            Err(rustix::io::Errno::CHILD) => return Ok(()),
            Err(error) => return Err(map_wait_error(io::Error::from(error))),
        }
    }
}

/// Feeds each unfinished stage and, when `collect` is set, records the stages
/// that exited. Returns how many are unfinished. The group's leader is reaped
/// last, so the group id stays safe to signal while another stage runs.
fn advance_pipeline(
    children: &mut [StartedChild],
    group: ProcessGroup,
    segment_statuses: &mut [Option<ProcessSegmentStatus>],
    collect: bool,
) -> Result<usize, RunError> {
    let mut remaining = children
        .iter()
        .filter(|started| segment_statuses[started.index].is_none())
        .count();
    // The leader is the first started stage.
    for started in children.iter_mut().rev() {
        if segment_statuses[started.index].is_some() {
            continue;
        }
        feed_input(&mut started.input)?;
        if !collect || (remaining > 1 && started.leads(group)) {
            continue;
        }
        if let Some(exit) = started.identity.poll_exit()? {
            segment_statuses[started.index] = Some(started.record_exit(exit));
            remaining -= 1;
        }
    }
    Ok(remaining)
}

/// Kills the unfinished stages and reaps them within one cancellation grace.
/// The reaper takes a stage that outlasts it, which leaves no segment status.
fn stop_pipeline(
    children: &mut [StartedChild],
    group: ProcessGroup,
    segment_statuses: &mut [Option<ProcessSegmentStatus>],
) -> Option<RunError> {
    signal_owned_children(children, group, libc::SIGKILL);
    let deadline = canceled_reap_deadline();
    let mut failure = None;
    for started in children.iter_mut().rev() {
        if segment_statuses[started.index].is_some() {
            continue;
        }
        started.input = None;
        match wait_stream_exit(&started.identity, Some(deadline)) {
            Ok(StreamWaitOutcome::Reaped(exit)) => {
                segment_statuses[started.index] = Some(started.record_exit(exit));
            }
            Ok(StreamWaitOutcome::HandedToReaper) => {}
            Ok(StreamWaitOutcome::OwnershipLost) => record_stream_failure(
                &mut failure, map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)),
            ),
            Err(error) => {
                record_stream_failure(&mut failure, error);
                if let Err(error) = finish_stream_reap(&started.identity) {
                    record_stream_failure(&mut failure, error);
                }
            }
        }
    }
    failure
}

fn pipeline_timeout(
    children: &mut [StartedChild],
    group: ProcessGroup,
    segment_statuses: &mut [Option<ProcessSegmentStatus>],
) -> RunError {
    let cleanup = stop_pipeline(children, group, segment_statuses);
    let mut error = RunError::new("timeout", "process pipeline timed out");
    if children.iter().all(|started| segment_statuses[started.index].is_some()) {
        error = error.with_status(ProcessStatus::from_segments(
            segment_statuses.iter().flatten().cloned().collect(),
        ));
    }
    with_optional_cleanup(error, cleanup)
}

fn wait_children(
    children: &mut [StartedChild],
    group: ProcessGroup,
    segment_statuses: &mut [Option<ProcessSegmentStatus>],
    deadline: Option<Instant>,
    policy: &mut dyn CancellationPolicy,
) -> Result<Option<Cancellation>, RunError> {
    let mut cancellation = None;
    let mut exit_fds: Option<Vec<Option<OwnedFd>>> = None;
    loop {
        let ending = cancelled_group_is_ending(cancellation.as_ref(), group);
        let remaining = match advance_pipeline(children, group, segment_statuses, !ending) {
            Ok(remaining) => remaining,
            Err(error) => {
                let cleanup = stop_pipeline(children, group, segment_statuses);
                return Err(with_optional_cleanup(error, cleanup));
            }
        };
        if remaining > 0 && timeout_elapsed(deadline) {
            return Err(pipeline_timeout(children, group, segment_statuses));
        }
        check_cancellation(group, children, &mut cancellation, policy);
        if let Some(canceled) = cancellation.filter(Cancellation::reap_overdue) {
            let cleanup = stop_pipeline(children, group, segment_statuses);
            policy.process_group_finished(group);
            return Err(with_optional_cleanup(canceled.error(None), cleanup));
        }
        if remaining == 0 {
            break;
        }
        if ending {
            std::thread::sleep(WAIT_POLL);
            continue;
        }
        let exit_fds = exit_fds.get_or_insert_with(|| {
            children
                .iter()
                .map(|started| {
                    if segment_statuses[started.index].is_none() {
                        open_child_exit_fd(started.child.id())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        });
        await_child_exit(
            children
                .iter()
                .zip(exit_fds.iter())
                .filter(|(started, _)| segment_statuses[started.index].is_none())
                .filter(|(started, _)| remaining == 1 || !started.leads(group))
                .filter_map(|(_, exit_fd)| exit_fd.as_ref()),
            WAIT_POLL,
        );
    }
    policy.process_group_finished(group);
    Ok(cancellation)
}

fn waitpid_managed(child: &mut ManagedChild, mode: WaitMode) -> Result<ChildWaitOutcome, RunError> {
    drive_managed_input(child)?;
    wait_managed_status(child, mode)
}

fn wait_managed_status(child: &mut ManagedChild, mode: WaitMode) -> Result<ChildWaitOutcome, RunError> {
    if child.consumed {
        return Ok(ChildWaitOutcome::StillRunning);
    }
    let blocking = mode == WaitMode::InteractiveForeground && child.input.is_none();
    let mut flags = rprocess::WaitOptions::NOHANG;
    if mode != WaitMode::Script {
        flags |= rprocess::WaitOptions::UNTRACED;
    }
    let mut exit_fd = None;
    loop {
        // The authority lock covers the nonblocking wait4 and token
        // invalidation together. Do not sleep or block while holding it.
        match child.identity.poll_managed_wait(flags)? {
            ChildWait::Running if blocking => {
                let fd = exit_fd.get_or_insert_with(|| open_child_exit_fd(child.pid));
                // A stop is not necessarily visible on the exit descriptor.
                await_child_exit(fd.iter(), WAIT_POLL);
            }
            ChildWait::Running => return Ok(ChildWaitOutcome::StillRunning),
            ChildWait::OwnershipLost => {
                child.consumed = true;
                child.input = None;
                return Err(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)));
            }
            ChildWait::Event(event) => {
                let outcome = child_wait_outcome_from_raw(
                    event.status, 0, &child.target, Some(child.pid),
                ).charged(event.usage);
                if matches!(
                    outcome,
                    ChildWaitOutcome::Exited(_) | ChildWaitOutcome::Signaled(_)
                ) {
                    child.consumed = true;
                    child.input = None;
                    let _ = child.cgroup.close();
                }
                return Ok(outcome);
            }
        }
    }
}

fn waitpid_blocking_until_exit(child: &mut ManagedChild) -> Result<ChildWaitOutcome, RunError> {
    loop {
        let mode = if child.input.is_some() {
            WaitMode::Script
        } else {
            WaitMode::InteractiveForeground
        };
        match waitpid_managed(child, mode)? {
            ChildWaitOutcome::Stopped { .. } | ChildWaitOutcome::StillRunning => {
                std::thread::sleep(WAIT_POLL);
                continue;
            }
            outcome => return Ok(outcome),
        }
    }
}

// POSIX wait-status decode. rustix exposes these as `WaitStatus` methods, but
// its only constructor is crate-private, so this raw-int path (exercised by the
// unit tests below, which synthesise statuses) reimplements the small macros.
const fn wifexited(status: i32) -> bool {
    status & 0x7f == 0
}
const fn wexitstatus(status: i32) -> i32 {
    (status >> 8) & 0xff
}
const fn wifsignaled(status: i32) -> bool {
    (((status & 0x7f) + 1) as i8 >> 1) > 0
}
const fn wtermsig(status: i32) -> i32 {
    status & 0x7f
}
const fn wifstopped(status: i32) -> bool {
    status & 0xff == 0x7f
}
const fn wstopsig(status: i32) -> i32 {
    (status >> 8) & 0xff
}
const fn wifcontinued(status: i32) -> bool {
    // Linux has a status of its own; macOS reports a stop by `SIGCONT`.
    if cfg!(target_os = "linux") {
        status == 0xffff
    } else {
        wifstopped(status) && wstopsig(status) == libc::SIGCONT
    }
}

impl ChildWaitOutcome {
    fn charged(self, usage: ChildUsage) -> Self {
        match self {
            Self::Exited(status) => Self::Exited(status.charged(usage)),
            Self::Signaled(status) => Self::Signaled(status.charged(usage)),
            other => other,
        }
    }
}

fn child_wait_outcome_from_raw(
    status: libc::c_int,
    index: usize,
    target: &[u8],
    pid: Option<u32>,
) -> ChildWaitOutcome {
    if wifexited(status) {
        return ChildWaitOutcome::Exited(ProcessStatus::from_segments(vec![
            ProcessSegmentStatus {
                index,
                target: target.to_vec(),
                pid,
                success: wexitstatus(status) == 0,
                kind: ProcessSegmentStatusKind::Exit,
                code: Some(wexitstatus(status)),
                error_kind: None,
                error_message: None,
                errno: None,
                usage: None,
            },
        ]));
    }
    if wifsignaled(status) {
        return ChildWaitOutcome::Signaled(ProcessStatus::from_segments(vec![
            ProcessSegmentStatus {
                index,
                target: target.to_vec(),
                pid,
                success: false,
                kind: ProcessSegmentStatusKind::Signal,
                code: Some(wtermsig(status)),
                error_kind: None,
                error_message: None,
                errno: None,
                usage: None,
            },
        ]));
    }
    if wifstopped(status) {
        return ChildWaitOutcome::Stopped {
            signal: wstopsig(status),
        };
    }
    ChildWaitOutcome::Signaled(ProcessStatus::from_segments(vec![ProcessSegmentStatus {
        index,
        target: target.to_vec(),
        pid,
        success: false,
        kind: ProcessSegmentStatusKind::Signal,
        code: None,
        error_kind: None,
        error_message: None,
        errno: None,
        usage: None,
    }]))
}

fn timeout_elapsed(deadline: Option<Instant>) -> bool {
    deadline.is_some_and(|deadline| Instant::now() >= deadline)
}

/// Whether a signalled group still has members to stop. A caller leaves the
/// group's leader unreaped meanwhile: a leader that exits on the signal can
/// leave a descendant that ignores it, and once the leader is reaped the group
/// id is no longer safe to signal. The grace period bounds the wait.
fn cancelled_group_is_ending(cancellation: Option<&Cancellation>, group: ProcessGroup) -> bool {
    cancellation.is_some_and(|state| state.killed_at.is_none()) && group_has_live_member(group.id())
}

fn check_cancellation<M: Borrow<TimedChildIdentity>>(
    group: ProcessGroup,
    members: &[M],
    cancellation: &mut Option<Cancellation>,
    policy: &mut dyn CancellationPolicy,
) {
    match policy.check_process_group(group) {
        CancellationDecision::Continue => {}
        CancellationDecision::Forward(signal) => {
            if cancellation.is_none() {
                signal_owned_children(members, group, signal);
                *cancellation = Some(Cancellation::new(signal));
            }
        }
        CancellationDecision::Escalate(signal) => {
            signal_owned_children(members, group, libc::SIGKILL);
            cancellation
                .get_or_insert_with(|| Cancellation::new(signal))
                .killed_at
                .get_or_insert_with(Instant::now);
        }
    }
    if let Some(cancellation) = cancellation
        && cancellation.killed_at.is_none()
        && cancellation.started_at.elapsed() >= CANCELLATION_GRACE
    {
        signal_owned_children(members, group, libc::SIGKILL);
        cancellation.killed_at = Some(Instant::now());
    }
}

fn configure_process_group(command: &mut Command, group: ProcessGroupConfig) {
    reset_ignored_signals(command);
    place_in_process_group(command, group);
}

fn reset_ignored_signals(command: &mut Command) {
    if !child_signals_start_as_defaults() {
        command.reset_signals(SignalReset {
            signals: &CHILD_RESET_SIGNALS,
            sigpipe_ignored: sigpipe_ignored(),
        });
    }
}

fn place_in_process_group(command: &mut Command, group: ProcessGroupConfig) {
    match group {
        ProcessGroupConfig::Inherit => {}
        ProcessGroupConfig::NewRoot => {
            command.process_group(0);
        }
        ProcessGroupConfig::Join(pgid) => {
            command.process_group(pgid);
        }
    }
}

const CHILD_RESET_SIGNALS: [libc::c_int; 12] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGTSTP,
    libc::SIGTTIN,
    libc::SIGTTOU,
    libc::SIGUSR1,
    libc::SIGUSR2,
    libc::SIGALRM,
    libc::SIGXCPU,
    libc::SIGXFSZ,
];

/// A `pre_exec` closure forces the standard library to fork, and a fork holds
/// the parent's address-space lock exclusively while it copies page tables, which
/// stalls every faulting thread in a many-threaded process. Exec already drops
/// handlers, so only ignored signals need the reset.
fn child_signals_start_as_defaults() -> bool {
    child_signals_start_as_defaults_with(signal_ignored, sigpipe_ignored())
}

fn child_signals_start_as_defaults_with(
    ignored: impl Fn(libc::c_int) -> bool,
    sigpipe_ignored: bool,
) -> bool {
    !sigpipe_ignored && !CHILD_RESET_SIGNALS.iter().any(|&signal| ignored(signal))
}

fn signal_ignored(signal: libc::c_int) -> bool {
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    let queried = unsafe { libc::sigaction(signal, std::ptr::null(), &mut action) } == 0;
    queried && action.sa_sigaction == libc::SIG_IGN
}

fn assign_child_to_process_group(child: &Child, group: ProcessGroup) {
    if let Err(err) = rprocess::setpgid(
        rprocess::Pid::from_raw(child.id() as i32),
        rprocess::Pid::from_raw(group.pgid),
    ) {
        let error = io::Error::from(err);
        if !is_benign_setpgid_race(&error) {
            let _ = error;
        }
    }
}

fn is_benign_setpgid_race(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::EACCES | libc::EPERM | libc::ESRCH)
    )
}

fn signal_process_group(group: ProcessGroup, signal: i32) {
    let Some(pgid) = rprocess::Pid::from_raw(group.pgid) else {
        return;
    };
    let Some(signal) = signal_from_i32(signal) else {
        return;
    };
    let result = if group.pid_only {
        rprocess::kill_process(pgid, signal)
    } else {
        rprocess::kill_process_group(pgid, signal)
    };
    if let Err(error) = result {
        let error = io::Error::from(error);
        if !matches!(error.raw_os_error(), Some(libc::ESRCH)) {
            let _ = error;
        }
    }
}

fn tcsetpgrp_ignoring_ttou(fd: RawFd, pgid: libc::pid_t) -> io::Result<()> {
    let mut set = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    let mut previous = unsafe { std::mem::zeroed::<libc::sigset_t>() };
    let masked = unsafe {
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTTOU);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, &mut previous) == 0
    };
    let result = rprocess::Pid::from_raw(pgid)
        .ok_or_else(|| io::Error::from_raw_os_error(libc::EINVAL))
        .and_then(|pid| {
            let fd = unsafe { BorrowedFd::borrow_raw(fd) };
            termios::tcsetpgrp(fd, pid).map_err(io::Error::from)
        });
    if masked {
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut());
        }
    }
    result
}

fn install_signal_handler(signal: i32, handler: usize) -> io::Result<libc::sigaction> {
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = handler;
    action.sa_flags = 0;
    let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
    }
    change_process_signal_action(signal, &action, Some(&mut old))?;
    Ok(old)
}

fn restore_signal_handler(signal: i32, old: &libc::sigaction) {
    let _ = change_process_signal_action(signal, old, None);
}

fn change_process_signal_action(
    signal: i32,
    action: &libc::sigaction,
    old: Option<&mut libc::sigaction>,
) -> io::Result<()> {
    let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
    if signal == libc::SIGCHLD {
        let mut authority = child_status_authority();
        authority.check_signal_action(action)?;
        if unsafe { libc::sigaction(signal, action, &mut previous) } != 0 {
            return Err(io::Error::last_os_error());
        }
        authority.update_status_retention(signal_action_retains_child_status(&previous));
        authority.update_status_retention(signal_action_retains_child_status(action));
    } else if unsafe { libc::sigaction(signal, action, &mut previous) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if let Some(old) = old {
        *old = previous;
    }
    Ok(())
}

fn invocation_command(invocation: &ProcessInvocation, executable: PathBuf) -> Result<Command, RunError> {
    let mut command = Command::new(executable);
    command
        .arg0(OsStr::from_bytes(&invocation.argv0))
        .args(invocation.argv.iter().map(|arg| OsStr::from_bytes(arg)));
    if let Some(mask) = invocation.child_umask {
        command.child_umask(mask);
    }
    if let Some(bytes) = invocation.address_space {
        #[cfg(target_os = "linux")]
        command.child_address_space(bytes);
        #[cfg(not(target_os = "linux"))]
        {
            let _ = bytes;
            return Err(RunError::new("spawn", "a child address space limit requires Linux"));
        }
    }
    Ok(command)
}

/// The work of the forked child in the order it needs: the cgroup by the path
/// the caller sees, namespaces while it has
/// the caller's privileges, the requested identity, the Landlock domain, then a
/// held executable.
fn prepare_child(command: &mut Command, invocation: &ProcessInvocation, scope: &CgroupScope) -> Result<(), RunError> {
    if let Some(cgroup) = scope.path().or(invocation.cgroup.as_deref()) {
        command.cgroup(cgroup).map_err(map_spawn_error)?;
    }
    if let Some(entry) = &invocation.namespaces {
        crate::runtime::namespace::prepare(entry, command)?;
    }
    if let Some(credentials) = &invocation.credentials {
        command.credentials(credentials).map_err(map_spawn_error)?;
    }
    if let Some(confinement) = &invocation.confinement {
        crate::runtime::confinement::prepare(confinement, command)?;
    }
    if let Some(executable) = &invocation.rooted_executable {
        exec_rooted_executable(command, executable, invocation)?;
    }
    Ok(())
}

fn command_with_stdio(
    invocation: &ProcessInvocation,
    executable: PathBuf,
    stdin: ChildStdio,
    stdout: ChildStdio,
    stderr: ChildStdio,
    group: ProcessGroupConfig,
    inherited: u8,
    scope: &CgroupScope,
    policy: &mut dyn CancellationPolicy,
) -> Result<Command, RunError> {
    let mut command = invocation_command(invocation, executable)?;
    command
        .current_dir(&invocation.cwd)
        .stdin(stdin)
        .stdout(stdout)
        .stderr(stderr);
    for (name, value) in &invocation.env {
        command.env(os_string_from_bytes(name), os_string_from_bytes(value));
    }
    configure_process_group(&mut command, group);
    inherit_standard_streams(&mut command, inherited, &invocation.redirections);
    apply_redirections(&mut command, &invocation.redirections, policy)?;
    prepare_child(&mut command, invocation, scope)?;
    Ok(command)
}

fn command_with_managed_stdio(
    invocation: &ProcessInvocation,
    executable: PathBuf,
    options: SpawnManagedOptions,
    scope: &CgroupScope,
    policy: &mut dyn CancellationPolicy,
) -> Result<Command, RunError> {
    let mut command = invocation_command(invocation, executable)?;
    command
        .current_dir(&invocation.cwd)
        .stdin(managed_stdio(options.stdin))
        .stdout(managed_stdio(options.stdout))
        .stderr(managed_stdio(options.stderr));
    for (name, value) in &invocation.env {
        command.env(os_string_from_bytes(name), os_string_from_bytes(value));
    }
    configure_managed_child(&mut command, options);
    let inherited = (if options.stdin == ManagedStdio::Inherit { 1 } else { 0 })
        | (if options.stdout == ManagedStdio::Inherit { 2 } else { 0 })
        | (if options.stderr == ManagedStdio::Inherit { 4 } else { 0 });
    inherit_standard_streams(&mut command, inherited, &invocation.redirections);
    apply_redirections(&mut command, &invocation.redirections, policy)?;
    prepare_child(&mut command, invocation, scope)?;
    Ok(command)
}

fn managed_stdio(stdio: ManagedStdio) -> ChildStdio {
    match stdio {
        ManagedStdio::Inherit => ChildStdio::Inherit,
        ManagedStdio::Null => ChildStdio::Null,
        ManagedStdio::Piped => ChildStdio::Piped,
    }
}

fn invocation_program(invocation: &ProcessInvocation) -> Result<PathBuf, RunError> {
    match invocation.rooted_executable {
        Some(_) => Ok(path_from_target(&invocation.target)),
        None => resolve_executable(invocation),
    }
}

pub fn resolve_executable(invocation: &ProcessInvocation) -> Result<PathBuf, RunError> {
    if invocation.rooted_executable.is_some() {
        return Err(RunError::new(
            ROOTED_EXECUTABLE_UNSUPPORTED,
            "a command from FsRoot.command starts only through spawn, process.run, or process.spawn",
        ));
    }
    if invocation.target.contains(&b'/') {
        let path = path_from_target(&invocation.target);
        let executable = if path.is_absolute() {
            path
        } else {
            invocation.cwd.join(path)
        };
        validate_executable(&executable)
            .map_err(|error| name_missing_executable(error, &invocation.target))?;
        return Ok(executable);
    }

    let Some(path_bytes) = invocation.env.get(b"PATH".as_slice()) else {
        return Err(missing_executable(&invocation.target));
    };
    // Search in order every time: both the cwd and the contents of earlier
    // PATH entries can change while a previously selected program still exists.
    let target = OsStr::from_bytes(&invocation.target);
    let mut found_non_executable = false;
    for dir in std::env::split_paths(OsStr::from_bytes(path_bytes)) {
        let base = if dir.as_os_str().is_empty() {
            invocation.cwd.clone()
        } else if dir.is_absolute() {
            dir
        } else {
            invocation.cwd.join(dir)
        };
        let candidate = base.join(target);
        match validate_executable(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind == "not-executable" => found_non_executable = true,
            Err(error) if error.kind == "permission-denied" => found_non_executable = true,
            Err(_) => {}
        }
    }

    if found_non_executable {
        Err(RunError::new(
            "not-executable",
            "executable was found but is not executable",
        ))
    } else {
        Err(missing_executable(&invocation.target))
    }
}

const ROOTED_EXECUTABLE_UNSUPPORTED: &str = "rooted-executable-unsupported";

#[cfg(target_os = "linux")]
fn exec_rooted_executable(
    command: &mut Command,
    executable: &RootedExecutable,
    invocation: &ProcessInvocation,
) -> Result<(), RunError> {
    let image = RootedExecImage::new(executable, invocation)?;
    // SAFETY: `RootedExecImage::exec` makes one execveat syscall over buffers
    // built before the fork and allocates nothing.
    unsafe {
        command.pre_exec(move || Err(image.exec()));
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn exec_rooted_executable(
    _command: &mut Command,
    _executable: &RootedExecutable,
    _invocation: &ProcessInvocation,
) -> Result<(), RunError> {
    Err(RunError::new(
        "unsupported-platform",
        "a rooted executable starts only on Linux",
    ))
}

#[cfg(target_os = "linux")]
struct RootedExecImage {
    executable: RootedExecutable,
    _strings: Vec<std::ffi::CString>,
    argv: Vec<*const libc::c_char>,
    envp: Vec<*const libc::c_char>,
}

// SAFETY: `argv` and `envp` point into the heap buffers of `_strings`, which
// the image owns and never mutates, so sharing or moving the image keeps them valid.
#[cfg(target_os = "linux")]
unsafe impl Send for RootedExecImage {}
// SAFETY: as for `Send`; the image is read-only after construction.
#[cfg(target_os = "linux")]
unsafe impl Sync for RootedExecImage {}

#[cfg(target_os = "linux")]
impl RootedExecImage {
    fn new(executable: &RootedExecutable, invocation: &ProcessInvocation) -> Result<Self, RunError> {
        let c_string = |bytes: Vec<u8>| {
            std::ffi::CString::new(bytes)
                .map_err(|_| RunError::new("nul-argv", "argv and environment cannot contain NUL"))
        };
        let mut argument_strings = Vec::with_capacity(invocation.argv.len() + 1);
        argument_strings.push(c_string(invocation.argv0.clone())?);
        for argument in &invocation.argv {
            argument_strings.push(c_string(argument.clone())?);
        }
        let mut environment_strings = Vec::with_capacity(invocation.env.len());
        for (name, value) in &invocation.env {
            let mut entry = name.clone();
            entry.push(b'=');
            entry.extend_from_slice(value);
            environment_strings.push(c_string(entry)?);
        }
        let pointers = |strings: &[std::ffi::CString]| {
            strings
                .iter()
                .map(|string| string.as_ptr())
                .chain(std::iter::once(std::ptr::null()))
                .collect::<Vec<_>>()
        };
        let argv = pointers(&argument_strings);
        let envp = pointers(&environment_strings);
        argument_strings.extend(environment_strings);
        Ok(Self {
            executable: executable.clone(),
            _strings: argument_strings,
            argv,
            envp,
        })
    }

    fn exec(&self) -> io::Error {
        // SAFETY: the descriptor is open for the image's lifetime, the path is
        // an empty C string, and both arrays are null-terminated and point to
        // live C strings.
        unsafe {
            libc::syscall(
                libc::SYS_execveat,
                self.executable.0.as_raw_fd(),
                c"".as_ptr(),
                self.argv.as_ptr(),
                self.envp.as_ptr(),
                libc::AT_EMPTY_PATH,
            );
        }
        io::Error::last_os_error()
    }
}

fn configure_managed_child(command: &mut Command, options: SpawnManagedOptions) {
    if options.reset_signals {
        reset_ignored_signals(command);
    }
    if options.spawn.ignore_hup {
        command.ignore_hup();
    }
    if options.spawn.new_session {
        command.new_session();
        return;
    }
    place_in_process_group(
        command,
        match options.group {
            ProcessGroupConfig::Inherit if options.spawn.detach => ProcessGroupConfig::NewRoot,
            group => group,
        },
    );
}

fn validate_executable(path: &Path) -> Result<(), RunError> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(RunError::new("not-found", "executable not found"));
        }
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            return Err(RunError::new(
                "permission-denied",
                "permission denied resolving executable",
            ));
        }
        Err(error) => return Err(map_spawn_error(error)),
    };
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(RunError::new(
            "not-executable",
            "path is not an executable file",
        ));
    }
    Ok(())
}

fn process_status(
    status: std::process::ExitStatus,
    index: usize,
    target: &[u8],
    pid: Option<u32>,
    usage: Option<ChildUsage>,
) -> ProcessStatus {
    ProcessStatus::from_segments(vec![process_segment_status(status, index, target, pid, usage)])
}

fn process_segment_status(
    status: std::process::ExitStatus,
    index: usize,
    target: &[u8],
    pid: Option<u32>,
    usage: Option<ChildUsage>,
) -> ProcessSegmentStatus {
    if let Some(code) = status.code() {
        ProcessSegmentStatus {
            index,
            target: target.to_vec(),
            pid,
            success: code == 0,
            kind: ProcessSegmentStatusKind::Exit,
            code: Some(code),
            error_kind: None,
            error_message: None,
            errno: None,
            usage,
        }
    } else if let Some(signal) = status.signal() {
        ProcessSegmentStatus {
            index,
            target: target.to_vec(),
            pid,
            success: false,
            kind: ProcessSegmentStatusKind::Signal,
            code: Some(signal),
            error_kind: None,
            error_message: None,
            errno: None,
            usage,
        }
    } else {
        ProcessSegmentStatus {
            index,
            target: target.to_vec(),
            pid,
            success: false,
            kind: ProcessSegmentStatusKind::Signal,
            code: None,
            error_kind: None,
            error_message: None,
            errno: None,
            usage,
        }
    }
}

fn process_end_from_exec_failure(index: usize, target: &[u8], error: RunError) -> ProcessEnd {
    ProcessEnd {
        pid: None,
        status: Some(ProcessStatus::from_segments(vec![exec_failure_segment(
            index, target, error,
        )])),
        error: None,
    }
}

fn exec_failure_segment(index: usize, target: &[u8], error: RunError) -> ProcessSegmentStatus {
    ProcessSegmentStatus {
        index,
        target: target.to_vec(),
        pid: None,
        success: false,
        kind: ProcessSegmentStatusKind::Exec,
        code: None,
        error_kind: Some(error.kind),
        error_message: Some(error.message),
        errno: error.errno,
        usage: None,
    }
}

pub(crate) fn validate_input_sources(redirections: &[ProcessRedirection]) -> Result<(), RunError> {
    if redirections
        .iter()
        .any(|item| matches!(item, ProcessRedirection::Input { .. }))
        && redirections
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    ProcessRedirection::Input { .. }
                        | ProcessRedirection::File {
                            stream: RedirectionStream::Stdin,
                            ..
                        }
                        | ProcessRedirection::Dup {
                            stream: RedirectionStream::Stdin,
                            ..
                        }
                        | ProcessRedirection::ChildDup {
                            stream: RedirectionStream::Stdin,
                            ..
                        }
                        | ProcessRedirection::ChildClose {
                            stream: RedirectionStream::Stdin,
                        }
                )
            })
            .count()
            != 1
    {
        return Err(RunError::new(
            "redirection",
            "Bytes input cannot compete with another stdin source",
        ));
    }
    Ok(())
}

pub(crate) fn inherit_standard_streams(
    command: &mut Command,
    mut inherited: u8,
    redirections: &[ProcessRedirection],
) {
    for redirection in redirections {
        let stream = match redirection {
            ProcessRedirection::Input { .. } => RedirectionStream::Stdin,
            ProcessRedirection::File { stream, .. } | ProcessRedirection::Dup { stream, .. } => *stream,
            ProcessRedirection::ChildDup { .. } | ProcessRedirection::ChildClose { .. } => break,
        };
        inherited &= !(1 << stream_fd(stream));
    }
    crate::startup_stdio::inherit(command, inherited);
}

pub(crate) fn apply_redirections(
    command: &mut Command,
    redirections: &[ProcessRedirection],
    policy: &mut dyn CancellationPolicy,
) -> Result<(), RunError> {
    validate_input_sources(redirections)?;
    // A `ChildDup` copies whatever its source descriptor is at that point in
    // the list, so it and everything after it must run in the child, in order,
    // on top of the streams the parent has already set up. Files are opened
    // here so a failure is still reported as a redirection error.
    let split = redirections
        .iter()
        .position(|redirection| matches!(redirection, ProcessRedirection::ChildDup { .. } | ProcessRedirection::ChildClose { .. }))
        .unwrap_or(redirections.len());
    let (parent_side, child_side) = redirections.split_at(split);
    apply_parent_redirections(command, parent_side, policy)?;
    for redirection in child_side {
        match redirection {
            ProcessRedirection::Input { .. } => {
                command.stdin(ChildStdio::Piped);
            }
            ProcessRedirection::File { stream, mode, path } => {
                let file = open_redirection(path, *mode, policy)?;
                child_dup_owned(command, *stream, rustix::fd::OwnedFd::from(file));
            }
            ProcessRedirection::Dup { stream, fd } => {
                if *fd < 0 {
                    return Err(RunError::new(
                        "redirection",
                        "fd duplication target must be non-negative",
                    ));
                }
                crate::startup_stdio::check(*fd).map_err(map_redirection_error)?;
                let borrowed = unsafe { BorrowedFd::borrow_raw(*fd) };
                let owned = rio::fcntl_dupfd_cloexec(borrowed, 0)
                    .map_err(|error| map_redirection_error(error.into()))?;
                child_dup_owned(command, *stream, owned);
            }
            ProcessRedirection::ChildDup { stream, fd } => {
                child_dup(command, *stream, *fd)?;
            }
            ProcessRedirection::ChildClose { stream } => {
                child_close(command, *stream);
            }
        }
    }
    Ok(())
}

fn apply_parent_redirections(
    command: &mut Command,
    redirections: &[ProcessRedirection],
    policy: &mut dyn CancellationPolicy,
) -> Result<(), RunError> {
    let mut index = 0;
    while index < redirections.len() {
        if let (
            ProcessRedirection::File {
                stream: first_stream,
                mode: first_mode,
                path: first_path,
            },
            Some(ProcessRedirection::File {
                stream: second_stream,
                mode: second_mode,
                path: second_path,
            }),
        ) = (&redirections[index], redirections.get(index + 1))
            && stdout_stderr_pair(*first_stream, *second_stream)
            && first_mode == second_mode
            && first_path == second_path
        {
            let file = open_redirection(first_path, *first_mode, policy)?;
            let cloned = file.try_clone().map_err(map_redirection_error)?;
            apply_file_stdio(command, *first_stream, ChildStdio::from(OwnedFd::from(file)));
            apply_file_stdio(command, *second_stream, ChildStdio::from(OwnedFd::from(cloned)));
            index += 2;
            continue;
        }

        let redirection = &redirections[index];
        match redirection {
            ProcessRedirection::Input { .. } => {
                command.stdin(ChildStdio::Piped);
            }
            ProcessRedirection::File { stream, mode, path } => {
                let file = open_redirection(path, *mode, policy)?;
                apply_file_stdio(command, *stream, ChildStdio::from(OwnedFd::from(file)));
            }
            ProcessRedirection::Dup { stream, fd } => {
                let stdio = duplicate_fd(*fd)?;
                apply_file_stdio(command, *stream, stdio);
            }
            ProcessRedirection::ChildDup { .. } | ProcessRedirection::ChildClose { .. } => {
                unreachable!("child-side redirections are applied by apply_redirections")
            }
        }
        index += 1;
    }
    Ok(())
}

fn stream_fd(stream: RedirectionStream) -> i32 {
    match stream {
        RedirectionStream::Stdin => libc::STDIN_FILENO,
        RedirectionStream::Stdout => libc::STDOUT_FILENO,
        RedirectionStream::Stderr => libc::STDERR_FILENO,
    }
}

fn child_close(command: &mut Command, stream: RedirectionStream) {
    command.close_fd(stream_fd(stream));
}

/// Registers a `dup2(fd, stream)` to run in the child once its standard streams
/// are in place. Duplications run in the order they were registered.
fn child_dup(command: &mut Command, stream: RedirectionStream, fd: i32) -> Result<(), RunError> {
    if fd < 0 {
        return Err(RunError::new(
            "redirection",
            "fd duplication target must be non-negative",
        ));
    }
    command.dup_fd(fd, stream_fd(stream));
    Ok(())
}

/// Like `child_dup`, for a descriptor the parent opened: the plan owns it
/// until the command is dropped, so it stays open across the spawn.
fn child_dup_owned(command: &mut Command, stream: RedirectionStream, source: rustix::fd::OwnedFd) {
    command.dup_owned_fd(source, stream_fd(stream));
}

fn stdout_stderr_pair(first: RedirectionStream, second: RedirectionStream) -> bool {
    matches!(
        (first, second),
        (RedirectionStream::Stdout, RedirectionStream::Stderr)
            | (RedirectionStream::Stderr, RedirectionStream::Stdout)
    )
}

fn apply_file_stdio(command: &mut Command, stream: RedirectionStream, stdio: ChildStdio) {
    match stream {
        RedirectionStream::Stdin => {
            command.stdin(stdio);
        }
        RedirectionStream::Stdout => {
            command.stdout(stdio);
        }
        RedirectionStream::Stderr => {
            command.stderr(stdio);
        }
    }
}

fn file_redirection_file(
    path: &Path,
    mode: FileRedirectionMode,
) -> Result<std::fs::File, RunError> {
    let mut options = OpenOptions::new();
    // The runner opens redirections before spawning the child; a session
    // leader must not acquire a controlling terminal from a PTY slave.
    options.custom_flags(libc::O_NOCTTY);
    match mode {
        FileRedirectionMode::Read => {
            options.read(true);
        }
        FileRedirectionMode::Write => {
            options.write(true).create(true).truncate(true);
        }
        FileRedirectionMode::Append => {
            options.write(true).create(true).append(true);
        }
    }
    options.open(path).map_err(map_redirection_error)
}

/// Opens a redirection. A FIFO waits for its other end as a blocking open
/// does, but the wait ends when the policy cancels the launch.
pub fn open_redirection(
    path: &Path,
    mode: FileRedirectionMode,
    policy: &mut dyn CancellationPolicy,
) -> Result<std::fs::File, RunError> {
    use crate::modules::fs::{
        canceled_signal, open_fifo_reader, opens_a_duplicate, restore_blocking, wait_fifo_peer,
    };
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    let Ok(initial) = std::fs::metadata(path) else {
        return file_redirection_file(path, mode);
    };
    if !initial.file_type().is_fifo() || opens_a_duplicate(&initial) {
        return file_redirection_file(path, mode);
    }
    let check_identity = |metadata: &std::fs::Metadata| {
        if metadata.file_type().is_fifo()
            && (metadata.dev(), metadata.ino()) == (initial.dev(), initial.ino())
        {
            Ok(())
        } else {
            Err(io::Error::other("FIFO changed while waiting for its other end"))
        }
    };
    let canceled = &mut || policy.launch_canceled();
    let opened = if mode == FileRedirectionMode::Read {
        open_fifo_reader(path, check_identity, canceled)
    } else {
        // Do not create or truncate a replacement encountered while waiting.
        let mut options = OpenOptions::new();
        options
            .write(true)
            .append(mode == FileRedirectionMode::Append)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK);
        wait_fifo_peer(canceled, || {
            check_identity(&std::fs::metadata(path)?)?;
            match options.open(path) {
                Ok(file) => {
                    check_identity(&file.metadata()?)?;
                    Ok(Some(file))
                }
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) => Ok(None),
                Err(error) => Err(error),
            }
        })
        .and_then(|file| restore_blocking(&file).map(|()| file))
    };
    let file = opened.map_err(|error| match canceled_signal(&error) {
        Some(signal) => RunError::canceled(signal, None),
        None => map_redirection_error(error),
    })?;
    match policy.launch_canceled() {
        Some(signal) => Err(RunError::canceled(signal, None)),
        None => Ok(file),
    }
}

fn duplicate_fd(fd: i32) -> Result<ChildStdio, RunError> {
    if fd < 0 {
        return Err(RunError::new(
            "redirection",
            "fd duplication target must be non-negative",
        ));
    }
    crate::startup_stdio::check(fd).map_err(map_redirection_error)?;
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let duplicated = rio::fcntl_dupfd_cloexec(borrowed, 0)
        .map_err(|error| map_redirection_error(error.into()))?;
    Ok(ChildStdio::from(duplicated))
}

fn set_nonblocking(fd: BorrowedFd<'_>) -> Result<(), RunError> {
    let mut flags = rfs::fcntl_getfl(fd).map_err(|error| RunError::host("io", &error))?;
    flags.insert(rfs::OFlags::NONBLOCK);
    rfs::fcntl_setfl(fd, flags).map_err(|error| RunError::host("io", &error))
}

fn signal_from_i32(signal: i32) -> Option<rprocess::Signal> {
    NonZeroI32::new(signal)
        .map(|signal| unsafe { rprocess::Signal::from_raw_nonzero_unchecked(signal) })
}

fn path_from_target(target: &[u8]) -> PathBuf {
    PathBuf::from(os_string_from_bytes(target))
}

fn os_string_from_bytes(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

fn map_spawn_error(error: io::Error) -> RunError {
    if let Some(failure) = error
        .raw_os_error()
        .and_then(crate::runtime::namespace::step_failure)
    {
        return failure;
    }
    if let Some(cause) = crate::runtime::cgroup::join_failure(&error) {
        return RunError {
            errno: cause.raw_os_error(),
            ..RunError::new("cgroup", format!("cannot join the child's cgroup: {cause}"))
        };
    }
    if let Some(cause) = crate::runtime::credentials::change_failure(&error) {
        return RunError {
            errno: cause.raw_os_error(),
            ..RunError::new(crate::runtime::credentials::KIND, format!("cannot apply the child credentials: {cause}"))
        };
    }
    match error.raw_os_error() {
        Some(libc::ENOEXEC) => RunError::new("exec-format", "executable format error"),
        Some(libc::EACCES) => RunError::new("permission-denied", "permission denied"),
        Some(libc::ENOENT) => RunError::new("not-found", "executable not found"),
        _ => match error.kind() {
            io::ErrorKind::NotFound => RunError::new("not-found", "executable not found"),
            io::ErrorKind::PermissionDenied => {
                RunError::new("permission-denied", "permission denied")
            }
            _ => RunError::host("spawn", &error),
        },
    }
}

fn missing_executable(target: &[u8]) -> RunError {
    let target = String::from_utf8_lossy(target);
    RunError::new("not-found", format!("executable not found: {target:?}"))
}

fn name_missing_executable(error: RunError, target: &[u8]) -> RunError {
    if error.kind == "not-found" {
        missing_executable(target)
    } else {
        error
    }
}

fn map_exec_error(error: io::Error, target: &[u8]) -> RunError {
    name_missing_executable(map_spawn_error(error), target)
}

fn map_cgroup_error(error: CgroupError) -> RunError {
    RunError::new(error.kind, error.message)
}

/// The scope that limits every one of `invocations`, as the first asks.
fn cpu_scope(invocations: &[ProcessInvocation], prefix: &str) -> Result<CgroupScope, RunError> {
    let cpu_max = invocations.first().and_then(|invocation| invocation.cpu_max);
    if cpu_max.is_some() && invocations.iter().any(|invocation| invocation.cgroup.is_some()) {
        return Err(RunError::new("cgroup", "cpu_max cannot be combined with an explicit cgroup"));
    }
    CgroupScope::cpu_max(cpu_max, prefix).map_err(map_cgroup_error)
}

fn close_scope(scope: &mut CgroupScope, error: RunError) -> RunError {
    with_optional_cleanup(error, scope.close().err().map(map_cgroup_error))
}

fn abort_scope(scope: &mut CgroupScope, error: RunError) -> RunError {
    with_optional_cleanup(error, scope.abort().err().map(map_cgroup_error))
}

fn setup_error_is_hard(error: &RunError) -> bool {
    matches!(
        error.kind.as_str(),
        "redirection" | "canceled" | "cgroup" | "unsupported-platform" | "io" | crate::runtime::confinement::KIND
            | crate::runtime::credentials::KIND
    )
}

fn map_wait_error(error: io::Error) -> RunError {
    RunError::host("io", &error)
}

fn map_redirection_error(error: io::Error) -> RunError {
    RunError::host("redirection", &error)
}

pub fn path_bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(all(target_os = "linux", any(feature = "allocator-bun", feature = "crabc-idle")))]
    fn a_thread_that_waits_for_its_worker_gives_back_its_free_memory() {
        let page_size = rustix::param::page_size();
        let count_resident = |pages: &[usize]| {
            pages.iter().filter(|&&page| {
                let mut state = 0u8;
                // SAFETY: mincore reads no memory at the address and writes one byte for one page.
                let result = unsafe { libc::mincore(page as *mut libc::c_void, page_size, &mut state) };
                result == 0 && state & 1 == 1
            }).count()
        };
        let mut blocks: Vec<Box<[u8; 512]>> = (0..40_000).map(|_| Box::new([1; 512])).collect();
        let mut pages: Vec<usize> = blocks.iter().map(|block| block.as_ptr() as usize & !(page_size - 1)).collect();
        pages.dedup();
        assert_eq!(count_resident(&pages), pages.len());
        let mut index = 0;
        blocks.retain(|_| {
            index += 1;
            index % 128 == 0
        });
        let left = crate::runtime::eval::on_stack_of(1 << 20, || {
            let start = Instant::now();
            while count_resident(&pages) >= pages.len() / 3 && start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(10));
            }
            count_resident(&pages)
        });
        assert!(left < pages.len() / 3, "{left} of {} pages stayed resident", pages.len());
        assert!(blocks.iter().all(|block| block.iter().all(|&byte| byte == 1)));
    }

    #[test]
    fn the_end_of_a_worker_ends_the_wait_for_it() {
        let start = Instant::now();
        for _ in 0..500 {
            assert_eq!(crate::runtime::eval::on_stack_of(1 << 20, || 7), 7);
            let panicked = std::panic::catch_unwind(|| {
                crate::runtime::eval::on_stack_of(1 << 20, || std::panic::resume_unwind(Box::new("worker")))
            });
            assert!(panicked.is_err());
        }
        assert!(start.elapsed() < Duration::from_secs(30), "each wait took its whole time limit");
    }

    #[test]
    fn preparation_ends_on_every_path_out_of_it() {
        fn failing_preparation() -> Result<(), &'static str> {
            let _preparing = Preparation::begin();
            assert!(PREPARING.load(Ordering::SeqCst));
            Err("check failed")
        }
        assert!(failing_preparation().is_err());
        assert!(!PREPARING.load(Ordering::SeqCst), "a failed preparation left the process preparing");
        let unwound = std::panic::catch_unwind(|| {
            let _preparing = Preparation::begin();
            std::panic::resume_unwind(Box::new("preparation panicked"));
        });
        assert!(unwound.is_err());
        assert!(!PREPARING.load(Ordering::SeqCst), "an unwound preparation left the process preparing");
    }

    fn sleep_invocation() -> ProcessInvocation {
        ProcessInvocation {
            target: b"/bin/sleep".to_vec(),
            argv0: b"/bin/sleep".to_vec(),
            argv: vec![b"30".to_vec()],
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

    #[test]
    fn managed_wait_invalidates_child_identity_on_reap() {
        let mut invocation = sleep_invocation();
        invocation.argv = vec![b"0".to_vec()];
        let mut child = spawn_managed(
            &invocation, SpawnManagedOptions::inherited_process_group(),
        ).unwrap();
        let identity = child.identity.clone();
        assert!(identity.is_valid());
        assert!(matches!(
            waitpid_blocking_until_exit(&mut child).unwrap(), ChildWaitOutcome::Exited(_),
        ));
        assert!(child.consumed);
        assert!(!identity.is_valid());
    }

    /// Serializes the tests that use the process-wide reaper, each from a
    /// state in which its worker has retired.
    fn idle_reaper() -> MutexGuard<'static, ()> {
        let serial = STREAM_REAPER_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        wait_for_reaper(|reaper| !reaper.running);
        serial
    }

    fn wait_for_reaper(reached: impl Fn(&StreamReaper) -> bool) {
        let limit = Instant::now() + Duration::from_secs(5);
        while !reached(&REAPER.lock().unwrap_or_else(|error| error.into_inner())) {
            assert!(Instant::now() < limit, "the reaper did not reach the expected state");
            std::thread::sleep(WAIT_POLL);
        }
    }

    #[test]
    fn full_reaper_leaves_the_wait_with_the_caller_and_retires_when_drained() {
        let _serial = idle_reaper();
        let mut children = (0..=REAPER_CAPACITY)
            .map(|_| spawn_managed(
                &sleep_invocation(), SpawnManagedOptions::inherited_process_group(),
            ).unwrap())
            .collect::<Vec<_>>();
        let kept = children.pop().unwrap();
        for child in &children {
            assert!(release_stream_to_reaper(&child.identity).unwrap());
        }
        assert!(!release_stream_to_reaper(&kept.identity).unwrap(), "the reaper exceeded its capacity");
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| wait_stream_exit(&kept.identity, Some(Instant::now())));
            assert!(kept.identity.signal_for_cancellation(kept.process_group(), libc::SIGKILL));
            assert!(
                matches!(waiting.join().unwrap(), Ok(StreamWaitOutcome::Reaped(_))),
                "the refused caller lost its wait",
            );
        });

        let next = spawn_managed(
            &sleep_invocation(), SpawnManagedOptions::inherited_process_group(),
        ).unwrap();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| wait_stream_exit(&next.identity, Some(Instant::now())));
            let retired = children.swap_remove(0);
            retired.identity.signal_for_cancellation(retired.process_group(), libc::SIGKILL);
            assert!(
                matches!(waiting.join().unwrap(), Ok(StreamWaitOutcome::HandedToReaper)),
                "a retired child did not make room for the waiting caller",
            );
        });
        children.push(next);

        for child in &children {
            assert!(child.identity.signal_for_cancellation(child.process_group(), libc::SIGKILL));
        }
        wait_for_reaper(|reaper| !reaper.running);
        assert_eq!(REAPER.lock().unwrap().owned, 0);
        for child in &children {
            let pid = rprocess::Pid::from_raw(child.pid as i32).unwrap();
            assert_eq!(
                rprocess::waitpid(Some(pid), rprocess::WaitOptions::NOHANG).map(|_| ()),
                Err(rio::Errno::CHILD),
                "a drained reaper left a child unreaped",
            );
        }
    }

    fn wait_until_reaped(pid: rprocess::Pid) {
        let limit = Instant::now() + Duration::from_secs(3);
        loop {
            match rprocess::waitid(
                rprocess::WaitId::Pid(pid),
                rprocess::WaitIdOptions::NOHANG
                    | rprocess::WaitIdOptions::EXITED
                    | rprocess::WaitIdOptions::NOWAIT,
            ) {
                Err(rio::Errno::CHILD) => return,
                Ok(Some(_)) | Ok(None) => {
                    assert!(
                        Instant::now() < limit,
                        "the background reaper did not collect process {pid:?}"
                    );
                    std::thread::sleep(WAIT_POLL);
                }
                Err(error) => panic!("waitid failed while waiting for reaper: {error}"),
            }
        }
    }

    #[test]
    fn managed_timeout_hands_off_reap_without_losing_timeout() {
        let _serial = idle_reaper();
        let mut invocation = sleep_invocation();
        invocation.argv = vec![b"1".to_vec()];
        let mut child = spawn_managed(
            &invocation, SpawnManagedOptions::inherited_process_group(),
        ).unwrap();
        let pid = rprocess::Pid::from_raw(child.pid as i32).unwrap();
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        let error = finish_managed_timeout(&mut child);
        assert_eq!(error.kind, "timeout");
        assert!(error.status.is_none());
        assert!(child.consumed);
        wait_until_reaped(pid);
    }

    #[test]
    fn stopped_pipeline_hands_off_stages_that_outlast_the_deadline() {
        let _serial = idle_reaper();
        let invocations = [sleep_invocation(), sleep_invocation()];
        let mut started = start_pipeline(
            &invocations, false, None, StageFailure::Halt, &mut DefaultCancellationPolicy,
        ).unwrap();
        let pids = started.children.iter()
            .map(|child| rprocess::Pid::from_raw(child.child.id() as i32).unwrap())
            .collect::<Vec<_>>();
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        let error = pipeline_timeout(
            &mut started.children, started.group.unwrap(), &mut started.segment_statuses,
        );
        assert_eq!(error.kind, "timeout");
        assert!(error.status.is_none(), "handoff cannot report an unobserved status");
        assert!(error.contexts.is_empty(), "handoff is not a cleanup failure: {error:?}");
        for pid in pids {
            wait_until_reaped(pid);
        }
    }

    #[test]
    fn wait_children_observes_a_cancellation_recorded_as_the_last_stage_finishes() {
        struct CancelAfterLastStage {
            pids: Vec<u32>,
            signal: i32,
            checks: usize,
            finished: usize,
        }

        impl CancellationPolicy for CancelAfterLastStage {
            fn check_process_group(&mut self, _group: ProcessGroup) -> CancellationDecision {
                self.checks += 1;
                let all_reaped = self.pids.iter().all(|&pid| {
                    let pid = rprocess::Pid::from_raw(pid as i32).expect("stage pid fits");
                    matches!(
                        rprocess::waitid(
                            rprocess::WaitId::Pid(pid),
                            rprocess::WaitIdOptions::NOHANG
                                | rprocess::WaitIdOptions::EXITED
                                | rprocess::WaitIdOptions::NOWAIT,
                        ),
                        Err(rustix::io::Errno::CHILD)
                    )
                });
                if all_reaped {
                    CancellationDecision::Forward(self.signal)
                } else {
                    CancellationDecision::Continue
                }
            }

            fn process_group_finished(&mut self, _group: ProcessGroup) {
                self.finished += 1;
            }
        }

        let mut invocation = sleep_invocation();
        invocation.argv = vec![b"0".to_vec()];
        let invocations = [invocation.clone(), invocation];
        let mut started = start_pipeline(
            &invocations, false, None, StageFailure::Halt, &mut DefaultCancellationPolicy,
        ).unwrap();
        let mut policy = CancelAfterLastStage {
            pids: started.children.iter().map(|stage| stage.child.id()).collect(),
            signal: libc::SIGTERM,
            checks: 0,
            finished: 0,
        };
        let cancellation = wait_children(
            &mut started.children,
            started.group.expect("pipeline group"),
            &mut started.segment_statuses,
            None,
            &mut policy,
        ).unwrap().expect("a cancellation recorded as the last stage finished cancels the wait");
        assert!(policy.checks > 0);
        assert_eq!(policy.finished, 1);
        assert_eq!(cancellation.signal, libc::SIGTERM);
        assert_eq!(cancellation.error(None).kind, "canceled");
    }

    #[test]
    fn dropped_pipeline_job_stops_a_stage_that_left_its_group() {
        let mut regrouping = sleep_invocation();
        regrouping.target = b"/bin/sh".to_vec();
        regrouping.argv0 = regrouping.target.clone();
        let script: &[u8] = if cfg!(target_os = "macos") {
            b"exec perl -e 'setpgrp; sleep 5'"
        } else {
            b"exec setsid sleep 5"
        };
        regrouping.argv = vec![b"-c".to_vec(), script.to_vec()];
        let job = PipelineJob::spawn(&[sleep_invocation(), regrouping], &mut DefaultCancellationPolicy).unwrap();
        let stage = rprocess::Pid::from_raw(job.pids()[1] as i32).unwrap();
        let limit = Instant::now() + Duration::from_secs(3);
        while rprocess::getpgid(Some(stage)).unwrap() != stage {
            assert!(Instant::now() < limit, "the stage did not leave its group");
            std::thread::sleep(WAIT_POLL);
        }
        let started = Instant::now();
        drop(job);
        assert!(started.elapsed() < Duration::from_secs(2), "drop waited for the stage to finish");
        wait_until_reaped(stage);
    }

    #[test]
    fn capture_reaper_admission_failure_does_not_launch_child() {
        let _serial = idle_reaper();
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("started");
        let mut invocation = sleep_invocation();
        invocation.target = b"/bin/sh".to_vec();
        invocation.argv0 = invocation.target.clone();
        invocation.argv = vec![
            b"-c".to_vec(), b"echo started > \"$1\"".to_vec(), b"sh".to_vec(),
            marker.as_os_str().as_bytes().to_vec(),
        ];
        invocation.timeout = Some(Duration::from_secs(1));
        FAIL_CAPTURE_REAPER_ADMISSION.with(|hook| hook.set(true));
        let error = run_capture(&invocation).unwrap_err();
        assert!(error.message.contains("injected capture reaper admission failure"));
        assert!(!marker.exists(), "capture launched without a reaper reservation");
        run_capture(&invocation).unwrap();
        assert!(marker.exists(), "admitted control did not launch child");
    }

    #[test]
    fn capture_overflow_releases_its_process_group() {
        #[derive(Default)]
        struct Groups { seen: Option<ProcessGroup>, finished: Option<ProcessGroup> }
        impl CancellationPolicy for Groups {
            fn check_process_group(&mut self, group: ProcessGroup) -> CancellationDecision {
                self.seen = Some(group);
                CancellationDecision::Continue
            }
            fn process_group_finished(&mut self, group: ProcessGroup) {
                self.finished = Some(group);
            }
        }
        let mut invocation = sleep_invocation();
        invocation.target = b"/bin/sh".to_vec();
        invocation.argv0 = invocation.target.clone();
        invocation.argv = vec![b"-c".to_vec(), b"/bin/sleep 0.1; echo over; /bin/sleep 30".to_vec()];
        let mut policy = Groups::default();
        let error = run_capture_with_limit(&invocation, 4, &mut policy).unwrap_err();
        assert_eq!(error.kind, "capture-limit");
        assert!(policy.seen.is_some());
        assert_eq!(policy.finished, policy.seen);
    }

    #[test]
    fn capture_timeout_missed_deadline_transfers_reap_to_background() {
        let _serial = idle_reaper();
        let mut invocation = sleep_invocation();
        invocation.timeout = Some(Duration::from_millis(20));
        DIRECT_SIGNAL.with(|hook| hook.set(None));
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        let error = run_capture(&invocation).unwrap_err();
        assert_eq!(error.kind, "timeout");
        assert!(error.contexts.iter().any(|context| {
            context.message.as_deref() == Some("could not reap canceled process stream after SIGKILL")
        }));
        let pid = DIRECT_SIGNAL.with(|hook| hook.get()).expect("direct child was signaled");
        wait_until_reaped(rprocess::Pid::from_raw(pid as i32).unwrap());
    }

    #[test]
    fn stream_timeout_reaper_admission_failure_does_not_launch_child() {
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("started");
        let mut invocation = sleep_invocation();
        invocation.target = b"/bin/sh".to_vec();
        invocation.argv0 = invocation.target.clone();
        invocation.argv = vec![
            b"-c".to_vec(), b"echo started > \"$1\"".to_vec(), b"sh".to_vec(),
            marker.as_os_str().as_bytes().to_vec(),
        ];
        invocation.timeout = Some(Duration::from_secs(1));
        FAIL_CAPTURE_REAPER_ADMISSION.with(|hook| hook.set(true));
        let Err(error) = ProcessStream::start(&invocation, &mut DefaultCancellationPolicy) else { panic!("stream launched without a reaper reservation") };
        assert!(error.message.contains("injected capture reaper admission failure"));
        assert!(!marker.exists());
    }

    fn wait_for_stream_timeout(stream: &mut ProcessStream) {
        // Observe the actual timeout without consuming a child wait. `next`
        // may already reap a dead child before reaching the timeout cleanup.
        let limit = Instant::now() + Duration::from_secs(5);
        while !stream.is_timed_out() {
            stream.update_timeout_watch().unwrap();
            assert!(Instant::now() < limit, "the timeout watcher did not finish");
            std::thread::sleep(WAIT_POLL);
        }
    }

    #[test]
    fn stream_timeout_missed_deadline_transfers_reap_to_background() {
        let _serial = idle_reaper();
        let mut invocation = sleep_invocation();
        invocation.timeout = Some(Duration::from_millis(20));
        let mut stream = ProcessStream::start(&invocation, &mut DefaultCancellationPolicy).unwrap();
        let pid = rprocess::Pid::from_raw(stream.child.pid as i32).unwrap();
        wait_for_stream_timeout(&mut stream);
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        let error = stream.finish_timed_out_pull();
        assert_eq!(error.kind, "timeout");
        assert_eq!(error.message, "process timed out");
        assert!(error.status.is_none(), "handoff cannot report an unobserved status");
        assert!(error.contexts.is_empty(), "handoff is not a cleanup failure: {error:?}");
        assert!(error.cause.is_none());
        assert!(stream.child.consumed, "the admitted background reaper owns the wait");
        drop(stream);
        wait_until_reaped(pid);
    }

    #[test]
    fn stream_timeout_preserves_observed_sigkill_status() {
        let _serial = idle_reaper();
        let mut invocation = sleep_invocation();
        invocation.timeout = Some(Duration::from_millis(20));
        let mut stream = ProcessStream::start(&invocation, &mut DefaultCancellationPolicy).unwrap();
        let pid = rprocess::Pid::from_raw(stream.child.pid as i32).unwrap();
        wait_for_stream_timeout(&mut stream);
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            match stream.identity.observe().unwrap() {
                ChildIdentityObservation::Exited => break,
                ChildIdentityObservation::Running => {
                    assert!(Instant::now() < limit, "SIGKILL did not stop the timed-out child");
                    std::thread::sleep(WAIT_POLL);
                }
                ChildIdentityObservation::Lost => panic!("the timed-out child lost its wait owner"),
            }
        }
        let error = stream.finish_timed_out_pull();
        assert_eq!(error.kind, "timeout");
        let status = error.status.as_deref().expect("timeout retains the observed wait status");
        assert_eq!(status.kind, ProcessStatusKind::Signal);
        assert_eq!(status.code, Some(libc::SIGKILL));
        assert_eq!(status.segments[0].pid, Some(stream.child.pid));
        assert_eq!(stream.status.as_ref(), Some(status));
        assert!(stream.child.consumed);
        assert!(error.contexts.is_empty());
        assert!(error.cause.is_none());
        wait_until_reaped(pid);
    }

    #[test]
    fn stream_cancel_checks_ownership_again_after_group_signal() {
        let mut stream = ProcessStream::start(&sleep_invocation(), &mut DefaultCancellationPolicy).unwrap();
        DIRECT_SIGNAL.with(|hook| hook.set(None));
        LOSE_AFTER_GROUP.with(|hook| hook.set(true));
        let result = stream.cancel(None);
        let waited = stream.child.child.wait();
        assert_eq!(DIRECT_SIGNAL.with(|hook| hook.get()), None);
        assert!(waited.is_ok(), "the group signal must still stop the child: {waited:?}");
        assert!(result.is_err());
    }

    #[test]
    fn stream_cancel_missed_deadline_transfers_reap_to_background() {
        let _serial = idle_reaper();
        let mut stream = ProcessStream::start(&sleep_invocation(), &mut DefaultCancellationPolicy).unwrap();
        let pid = rprocess::Pid::from_raw(stream.child.pid as i32).unwrap();
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        let error = stream.cancel(None).unwrap_err();
        assert_eq!(error.kind, "io");
        assert!(stream.child.consumed);
        drop(stream);
        wait_until_reaped(pid);
    }

    #[test]
    fn wait_stream_exit_reaps_after_late_exit() {
        let _serial = idle_reaper();
        let stream = ProcessStream::start(&sleep_invocation(), &mut DefaultCancellationPolicy).unwrap();
        let pid = rprocess::Pid::from_raw(stream.child.pid as i32).unwrap();
        let outcome = wait_stream_exit(&stream.identity, Some(Instant::now())).unwrap();
        assert!(matches!(outcome, StreamWaitOutcome::HandedToReaper));
        let still_running = rprocess::waitid(
            rprocess::WaitId::Pid(pid),
            rprocess::WaitIdOptions::NOHANG
                | rprocess::WaitIdOptions::EXITED
                | rprocess::WaitIdOptions::NOWAIT,
        );
        assert!(matches!(still_running, Ok(None)), "producer exited before the deadline check: {still_running:?}");
        rprocess::kill_process(pid, rprocess::Signal::KILL).unwrap();
        wait_until_reaped(pid);
        drop(stream);
    }

    #[test]
    fn failed_reaper_start_during_stream_construction_still_collects_child() {
        let _serial = idle_reaper();
        let (child, mut watch, identity) = spawn_stream_managed(
            &sleep_invocation(),
            SpawnManagedOptions::inherited_process_group(),
            &mut DefaultCancellationPolicy,
        ).unwrap();
        let pid = rprocess::Pid::from_raw(child.pid as i32).unwrap();
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        FAIL_STREAM_REAPER_START.with(|hook| hook.set(true));
        let error = cleanup_stream_spawn_failure(
            RunError::new("redirection", "stream setup failed"),
            child.process_group(),
            &identity,
            &mut watch,
        );
        drop(child);
        assert_eq!(error.kind, "redirection");
        assert!(error.contexts.iter().any(|context| {
            context.message.as_deref() == Some("injected stream reaper worker start failure")
        }));
        wait_until_reaped(pid);
    }

    #[test]
    fn failed_reaper_start_keeps_stream_ownership() {
        let _serial = idle_reaper();
        let mut stream = ProcessStream::start(&sleep_invocation(), &mut DefaultCancellationPolicy).unwrap();
        let pid = rprocess::Pid::from_raw(stream.child.pid as i32).unwrap();
        EXPIRE_STREAM_CANCEL_DEADLINE.with(|hook| hook.set(true));
        FAIL_STREAM_REAPER_START.with(|hook| hook.set(true));
        let error = stream.cancel(None).unwrap_err();
        assert_eq!(error.kind, "io");
        assert!(
            !stream.child.consumed,
            "a failed reaper handoff must leave the child owned by the stream"
        );
        drop(stream);
        wait_until_reaped(pid);
    }

    #[test]
    fn pipeline_clone_failure_reaps_started_stage() {
        let invocation = sleep_invocation();
        let (_reader, writer) = io::pipe().unwrap();
        PIPELINE_CLONE_FAILURE.with(|hook| hook.set(Some(0)));
        assert!(start_pipeline(&[invocation.clone(), invocation], true, Some(&writer), StageFailure::Halt, &mut DefaultCancellationPolicy).is_err());
        let pid = rprocess::Pid::from_raw(PIPELINE_CLONE_FAILURE.with(|hook| hook.replace(None).unwrap()) as i32).unwrap();
        let result = rprocess::waitpid(Some(pid), rprocess::WaitOptions::NOHANG);
        if matches!(result, Ok(None)) {
            let _ = rprocess::kill_process(pid, rprocess::Signal::KILL);
            let _ = rprocess::waitpid(Some(pid), rprocess::WaitOptions::empty());
        }
        assert!(matches!(result, Err(rustix::io::Errno::CHILD)), "started child was still running or unreaped: {result:?}");
    }

    #[test]
    fn a_later_stage_with_its_own_cgroup_stops_a_limited_pipeline_before_any_spawn() {
        let root = tempfile::tempdir().unwrap();
        let marker = root.path().join("started");
        let mut first = sleep_invocation();
        first.target = b"/bin/sh".to_vec();
        first.argv0 = first.target.clone();
        first.argv = vec![
            b"-c".to_vec(), b"echo started > \"$1\"".to_vec(), b"sh".to_vec(),
            marker.as_os_str().as_bytes().to_vec(),
        ];
        first.cpu_max = Some(80);
        let mut second = sleep_invocation();
        second.cgroup = Some(root.path().to_path_buf());
        for halt in [StageFailure::Halt, StageFailure::Skip] {
            let refused = start_pipeline(
                &[first.clone(), second.clone()], false, None, halt, &mut DefaultCancellationPolicy,
            );
            let error = refused.err().expect("the options conflict");
            assert_eq!(error.message, "cpu_max cannot be combined with an explicit cgroup");
        }
        assert!(!marker.exists());
    }

    #[test]
    fn a_continued_child_is_told_apart_from_a_stopped_one() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = rprocess::Pid::from_child(&child);
        let next_status = |signal| {
            rprocess::kill_process(pid, signal).unwrap();
            let flags = rprocess::WaitOptions::UNTRACED | rprocess::WaitOptions::CONTINUED;
            let event = wait4(pid.as_raw_nonzero().get(), flags).unwrap();
            event.expect("a blocking wait returns an event").status
        };
        let stopped = next_status(rprocess::Signal::STOP);
        let continued = next_status(rprocess::Signal::CONT);
        child.kill().unwrap();
        child.wait().unwrap();

        assert!(wifstopped(stopped) && !wifcontinued(stopped));
        assert!(wifcontinued(continued));
    }

    #[test]
    fn raw_wait_status_distinguishes_exit_signal_and_stop() {
        let exited = child_wait_outcome_from_raw(7 << 8, 0, b"demo", Some(123));
        let ChildWaitOutcome::Exited(status) = exited else {
            panic!("expected exited outcome");
        };
        assert_eq!(status.kind, ProcessStatusKind::Exit);
        assert_eq!(status.code, Some(7));
        assert!(!status.success);
        assert_eq!(status.segments[0].target, b"demo");
        assert_eq!(status.segments[0].pid, Some(123));

        let signaled = child_wait_outcome_from_raw(libc::SIGTERM, 0, b"demo", Some(123));
        let ChildWaitOutcome::Signaled(status) = signaled else {
            panic!("expected signaled outcome");
        };
        assert_eq!(status.kind, ProcessStatusKind::Signal);
        assert_eq!(status.code, Some(libc::SIGTERM));
        assert!(!status.success);

        let stopped =
            child_wait_outcome_from_raw((libc::SIGTSTP << 8) | 0x7f, 0, b"demo", Some(123));
        assert_eq!(
            stopped,
            ChildWaitOutcome::Stopped {
                signal: libc::SIGTSTP
            }
        );
    }

    #[test]
    fn process_cleanup_errors_keep_their_order_and_nested_contexts() {
        let Value::RunError(primary) = Value::RunError(Box::new(RunError::new("io", "read")))
            .with_error_cause(Value::RunError(Box::new(RunError::new("spawn", "origin"))))
            .unwrap()
        else {
            panic!("a process error remains a process error")
        };
        let group_failure = RunError::new("io", "group signal").with_context(ErrorContext {
            kind: "group-kill".to_string(),
            message: Some("process group signal failed".to_string()),
            span: None,
        });
        let fallback_failure = RunError::new("io", "child signal").with_context(ErrorContext {
            kind: "child-kill".to_string(),
            message: Some("direct child signal failed".to_string()),
            span: None,
        });

        let combined = with_cleanup_error(
            with_cleanup_error(*primary, group_failure),
            fallback_failure,
        );
        assert_eq!(combined.contexts.len(), 2);
        let origin = combined.cause.as_ref().unwrap().as_value();
        assert_eq!(origin.error_kind(), Some("spawn"));
        let group_failure = origin.error_cause().unwrap().as_value();
        assert_eq!(group_failure.error_kind(), Some("io"));
        let Value::RunError(group_failure) = group_failure else {
            panic!("group failure remains a process error")
        };
        assert_eq!(group_failure.message, "group signal");
        assert_eq!(group_failure.contexts[0].kind, "group-kill");
        let fallback_failure = group_failure.cause.as_ref().unwrap().as_value();
        let Value::RunError(fallback_failure) = fallback_failure else {
            panic!("fallback failure remains a process error")
        };
        assert_eq!(fallback_failure.message, "child signal");
        assert_eq!(fallback_failure.contexts[0].kind, "child-kill");

        assert_eq!(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD)).variant_name(), "Io");
        assert!(map_wait_error(io::Error::from_raw_os_error(libc::ECHILD))
            .facets()
            .iter()
            .any(|facet| facet == "HostIo"));
        assert_eq!(RunError::new("timeout", "deadline").variant_name(), "Timeout");
    }

    #[test]
    fn process_timeout_stop_request_preserves_worker_failure() {
        let control = Mutex::new(ProcessTimeoutControl::StopRequested);
        let error = with_cleanup_error(
            RunError::new("io", "monitor failed"),
            RunError::new("io", "cleanup failed"),
        );

        let ProcessTimeoutOutcome::Failed(failure) = finish_process_timeout_watch(
            &control,
            ProcessTimeoutOutcome::Failed(ProcessTimeoutFailure {
                error,
                child_identity_lost: false,
            }),
        ) else {
            panic!("a worker failure remains observable after a stop request")
        };

        assert_eq!(failure.error.message, "monitor failed");
        let cleanup = failure.error.cause.as_ref().unwrap().as_value();
        let Value::RunError(cleanup) = cleanup else {
            panic!("the cleanup cause remains a process error")
        };
        assert_eq!(cleanup.message, "cleanup failed");
    }

    #[test]
    fn untimed_stream_retains_leader_wait_until_late_stdout_closes() {
        struct ReleaseAfterPoll {
            identity: TimedChildIdentity,
            release: std::path::PathBuf,
            retained: Option<bool>,
            finished: usize,
        }

        impl CancellationPolicy for ReleaseAfterPoll {
            fn check_process_group(&mut self, _group: ProcessGroup) -> CancellationDecision {
                if self.retained.is_none() {
                    self.retained = Some(matches!(
                        self.identity.observe().unwrap(),
                        ChildIdentityObservation::Exited
                    ));
                    std::fs::write(&self.release, b"").unwrap();
                }
                CancellationDecision::Continue
            }

            fn process_group_finished(&mut self, _group: ProcessGroup) {
                self.finished += 1;
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut invocation = sleep_invocation();
        invocation.target = b"/bin/sh".to_vec();
        invocation.argv0 = b"/bin/sh".to_vec();
        invocation.argv = vec![
            b"-c".to_vec(),
            br#"(i=0; while [ "$i" -lt 100 ] && [ ! -e release ]; do
                     /bin/sleep 0.05; i=$((i+1)); done
                 if [ -e release ]; then printf 'late row\n'; fi) & exit 0"#.to_vec(),
        ];
        invocation.cwd = root.path().to_path_buf();
        let mut stream = ProcessStream::start(&invocation, &mut DefaultCancellationPolicy).unwrap();
        let mut policy = ReleaseAfterPoll {
            identity: stream.identity.clone(),
            release: root.path().join("release"),
            retained: None,
            finished: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match stream.identity.observe().unwrap() {
                ChildIdentityObservation::Exited => break,
                ChildIdentityObservation::Running if Instant::now() < deadline => {
                    std::thread::sleep(WAIT_POLL);
                }
                _ => panic!("leader did not exit while the descendant held stdout"),
            }
        }

        let row = stream.next(&mut policy, None).unwrap();
        let finished_before_eof = policy.finished;
        let consumed_before_eof = stream.child.consumed;
        let eof = stream.next(&mut policy, None).unwrap();
        assert_eq!(row.as_deref(), Some(b"late row\n".as_slice()));
        assert!(eof.is_none());
        assert_eq!(policy.retained, Some(true));
        assert_eq!(finished_before_eof, 0);
        assert!(!consumed_before_eof);
        assert_eq!(policy.finished, 1);
        assert_eq!(stream.status.as_ref().unwrap().code, Some(0));
        assert!(stream.child.consumed);
    }

    #[test]
    fn stream_wait_authority_rejects_discarding_child_status_until_reaped() {
        let mut authority = ChildStatusAuthority::new();
        let mut default: libc::sigaction = unsafe { std::mem::zeroed() };
        default.sa_sigaction = libc::SIG_DFL;
        let mut ignored = default;
        ignored.sa_sigaction = libc::SIG_IGN;
        let mut no_wait = default;
        no_wait.sa_flags = libc::SA_NOCLDWAIT;

        let _ordinary_child = authority.register(1, false);
        let dropped = authority.register(2, true);
        drop(dropped);
        assert!(authority.check_signal_action(&ignored).is_ok());
        assert!(authority.check_signal_action(&no_wait).is_ok());

        let stream = authority.register(3, true);
        let pending_reap = stream.clone();
        drop(stream);
        assert!(authority.check_signal_action(&default).is_ok());
        for action in [&ignored, &no_wait] {
            assert_eq!(
                authority.check_signal_action(action).unwrap_err().raw_os_error(),
                Some(libc::EBUSY),
            );
        }

        authority.invalidate_identity(&pending_reap);
        assert!(authority.check_signal_action(&ignored).is_ok());
        assert!(authority.check_signal_action(&no_wait).is_ok());
    }

    #[test]
    fn stream_wait_authority_does_not_restore_lost_identity() {
        let mut authority = ChildStatusAuthority::new();
        let stream = authority.register(1, true);
        assert!(authority.is_valid(&stream));
        authority.update_status_retention(false);
        authority.update_status_retention(true);
        assert!(!authority.is_valid(&stream));
    }

    #[test]
    fn child_signal_reset_is_skipped_only_when_no_disposition_needs_it() {
        assert!(child_signals_start_as_defaults_with(|_| false, false));
        assert!(!child_signals_start_as_defaults_with(|_| false, true));
        for signal in CHILD_RESET_SIGNALS {
            assert!(
                !child_signals_start_as_defaults_with(|ignored| ignored == signal, false),
                "an ignored signal {signal} must keep the reset"
            );
        }
        assert!(child_signals_start_as_defaults_with(|signal| signal == libc::SIGCHLD, false));
    }

    #[cfg(target_os = "linux")]
    fn spawn_shell(script: &str, configure: impl FnOnce(&mut Command)) -> String {
        use std::io::Read;
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", script])
            .stdin(ChildStdio::Null)
            .stdout(ChildStdio::Piped);
        configure(&mut command);
        let mut child = command.spawn().expect("the shell starts");
        let mut text = String::new();
        child
            .stdout
            .take()
            .expect("piped stdout")
            .read_to_string(&mut text)
            .expect("shell output is text");
        assert!(child.wait().expect("the shell exits").success());
        text
    }

    #[cfg(target_os = "linux")]
    fn with_sigquit_ignored<T>(body: impl FnOnce() -> T) -> T {
        static SERIAL: Mutex<()> = Mutex::new(());
        let _serial = SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = unsafe { libc::signal(libc::SIGQUIT, libc::SIG_IGN) };
        let result = catch_unwind(AssertUnwindSafe(body));
        unsafe { libc::signal(libc::SIGQUIT, previous) };
        result.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    }

    #[cfg(target_os = "linux")]
    fn spawned_identity_and_group(configure: impl FnOnce(&mut Command)) -> (i32, i32) {
        let text = spawn_shell(r#"echo $$ $(cut -d' ' -f5 /proc/$$/stat)"#, configure);
        let mut fields = text.split_whitespace().map(|field| field.parse::<i32>().expect("a number"));
        (fields.next().expect("pid"), fields.next().expect("pgrp"))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn spawn_paths_place_children_in_the_same_group() {
        let own_group = rprocess::getpgrp().as_raw_nonzero().get();
        for group in [ProcessGroupConfig::NewRoot, ProcessGroupConfig::Inherit, ProcessGroupConfig::Join(own_group)] {
            for sigquit_ignored in [false, true] {
                let place = || spawned_identity_and_group(|command| configure_process_group(command, group));
                let (pid, placed) = if sigquit_ignored { with_sigquit_ignored(place) } else { place() };
                match group {
                    ProcessGroupConfig::NewRoot => assert_eq!(placed, pid, "a new root leads its own group"),
                    ProcessGroupConfig::Inherit | ProcessGroupConfig::Join(_) => {
                        assert_eq!(placed, own_group, "{group:?} lands in the caller's group")
                    }
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    const CHILD_IGNORED_SIGNALS_PROBE: &str = "runtime::process::tests::report_child_ignored_signals";

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "subprocess-only disposition probe"]
    fn report_child_ignored_signals() {
        let status = std::fs::read_to_string("/proc/self/status").expect("read own proc status");
        let ignored = status
            .lines()
            .find_map(|line| line.strip_prefix("SigIgn:"))
            .expect("Linux reports ignored signals");
        println!("xsh-child-sigign={}", ignored.trim());
    }

    #[cfg(target_os = "linux")]
    fn spawn_ignored_signals_probe(configure: impl FnOnce(&mut Command)) -> u64 {
        use std::io::Read;
        // A shell can install its own SIGQUIT disposition after exec. The
        // test executable reads its own disposition without a shell.
        let executable = std::env::current_exe().expect("test executable path");
        let mut command = Command::new(executable);
        command
            .args(["--ignored", "--exact", CHILD_IGNORED_SIGNALS_PROBE, "--nocapture"])
            .stdin(ChildStdio::Null)
            .stdout(ChildStdio::Piped);
        configure(&mut command);
        let mut child = command.spawn().expect("the disposition probe starts");
        let mut text = String::new();
        child
            .stdout
            .take()
            .expect("piped stdout")
            .read_to_string(&mut text)
            .expect("disposition probe output is text");
        assert!(child.wait().expect("the disposition probe exits").success(), "{text}");
        let ignored = text
            .lines()
            .find_map(|line| line.split_once("xsh-child-sigign=").map(|(_, mask)| mask))
            .expect("child executed the disposition probe");
        u64::from_str_radix(ignored, 16).expect("a hexadecimal signal mask")
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ignored_signals_reset_in_the_child_without_forking() {
        let mut spawns_directly = false;
        let ignored = with_sigquit_ignored(|| {
            let inherited = spawn_ignored_signals_probe(|_| {});
            assert_ne!(inherited & (1 << (libc::SIGQUIT - 1)), 0, "control child inherits SIGQUIT ignore");
            spawn_ignored_signals_probe(|command| {
                configure_process_group(command, ProcessGroupConfig::NewRoot);
                spawns_directly = command.spawns_directly();
            })
        });
        for signal in CHILD_RESET_SIGNALS {
            assert_eq!(ignored & (1 << (signal - 1)), 0, "signal {signal} starts at its default");
        }
        assert!(spawns_directly || !cfg!(all(target_os = "linux", target_env = "musl")));
    }

    #[test]
    fn setpgid_race_filter_covers_exec_and_exit_races() {
        for code in [libc::EACCES, libc::EPERM, libc::ESRCH] {
            assert!(is_benign_setpgid_race(&io::Error::from_raw_os_error(code)));
        }
        assert!(!is_benign_setpgid_race(&io::Error::from_raw_os_error(
            libc::EINVAL
        )));
    }

    #[test]
    fn capture_allows_explicit_stdout_redirection() {
        let output_path = std::env::temp_dir().join(format!(
            "xsh-process-capture-redirection-{}",
            std::process::id()
        ));
        let env = std::env::vars_os()
            .map(|(name, value)| (name.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect();
        let invocation = ProcessInvocation {
            target: b"sh".to_vec(),
            argv0: b"sh".to_vec(),
            argv: vec![
                b"-c".to_vec(),
                b"printf redirected; printf captured >&2".to_vec(),
            ],
            cwd: std::env::current_dir().expect("current directory"),
            env,
            env_overlay: BTreeMap::new(),
            redirections: vec![ProcessRedirection::File {
                stream: RedirectionStream::Stdout,
                mode: FileRedirectionMode::Write,
                path: output_path.clone(),
            }],
            timeout: None,
            cpu_max: None,
            child_umask: None,
            address_space: None,
            cgroup: None, credentials: None,
            accepted_exit_codes: None,
            namespaces: None,
            confinement: None,
            rooted_executable: None,
        };

        let output = run_capture_with_stderr(&invocation).expect("capture redirected process");
        assert!(output.end.status.expect("process status").success);
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, b"captured");
        assert_eq!(
            std::fs::read(&output_path).expect("read redirected output"),
            b"redirected"
        );
        std::fs::remove_file(output_path).expect("remove redirected output");
    }

    #[test]
    fn child_close_preserves_redirection_order_and_parent_stdio() {
        let parent_stdin = rio::fcntl_getfd(std::io::stdin()).ok();
        let run = |redirections: &[ProcessRedirection]| {
            let mut command = Command::new("/usr/bin/python3");
            command.args(["-c", "import os, sys\ntry: os.fstat(0)\nexcept OSError as error:\n if error.errno != 9: raise\n sys.stdout.write('closed')\nelse: sys.stdout.write('open')"]);
            command.stdout(ChildStdio::Piped);
            apply_redirections(&mut command, redirections, &mut DefaultCancellationPolicy).expect("prepare child redirections");
            let mut child = command.spawn().expect("run child");
            let mut output = Vec::new();
            std::io::Read::read_to_end(&mut child.stdout.take().expect("capture child stdout"), &mut output)
                .expect("read child output");
            assert!(child.wait().expect("wait child").success());
            output
        };
        let close = ProcessRedirection::ChildClose { stream: RedirectionStream::Stdin };
        let open = ProcessRedirection::File {
            stream: RedirectionStream::Stdin,
            mode: FileRedirectionMode::Read,
            path: PathBuf::from("/dev/null"),
        };
        assert_eq!(run(std::slice::from_ref(&close)), b"closed");
        assert_eq!(run(&[close.clone(), open.clone()]), b"open");
        assert_eq!(run(&[open, close]), b"closed");
        assert_eq!(rio::fcntl_getfd(std::io::stdin()).ok(), parent_stdin);
    }

    #[test]
    fn child_dup_follows_the_childs_own_redirections() {
        let output_path =
            std::env::temp_dir().join(format!("xsh-process-child-dup-{}", std::process::id()));
        let env = std::env::vars_os()
            .map(|(name, value)| (name.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect();
        let dup_stderr_onto_stdout = ProcessRedirection::ChildDup {
            stream: RedirectionStream::Stderr,
            fd: 1,
        };
        let stdout_to_file = ProcessRedirection::File {
            stream: RedirectionStream::Stdout,
            mode: FileRedirectionMode::Write,
            path: output_path.clone(),
        };
        let run = |redirections: Vec<ProcessRedirection>| {
            let invocation = ProcessInvocation {
                target: b"sh".to_vec(),
                argv0: b"sh".to_vec(),
                argv: vec![b"-c".to_vec(), b"printf out; printf err >&2".to_vec()],
                cwd: std::env::current_dir().expect("current directory"),
                env: BTreeMap::clone(&env),
                env_overlay: BTreeMap::new(),
                redirections,
                timeout: None,
                cpu_max: None,
                child_umask: None,
                address_space: None,
                cgroup: None, credentials: None,
                accepted_exit_codes: None,
                namespaces: None,
                confinement: None,
                rooted_executable: None,
            };
            run_capture_with_stderr(&invocation).expect("capture process")
        };

        // `> file 2>&1`: the duplicate sees the file, so both streams land in it.
        let output = run(vec![stdout_to_file.clone(), dup_stderr_onto_stdout.clone()]);
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        assert_eq!(std::fs::read(&output_path).expect("read output"), b"outerr");

        // `2>&1 > file`: the duplicate happened first, so stderr stays on the
        // original standard output.
        let output = run(vec![dup_stderr_onto_stdout, stdout_to_file]);
        assert_eq!(output.stdout, b"err");
        assert_eq!(std::fs::read(&output_path).expect("read output"), b"out");
        std::fs::remove_file(output_path).expect("remove output");
    }

    struct LaunchPolicy<F>(F);

    impl<F: FnMut() -> Option<i32>> CancellationPolicy for LaunchPolicy<F> {
        fn check_process_group(&mut self, _group: ProcessGroup) -> CancellationDecision {
            CancellationDecision::Continue
        }

        fn launch_canceled(&mut self) -> Option<i32> {
            (self.0)()
        }
    }

    fn make_fifo(path: &Path) {
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: `path` is a NUL-terminated string that outlives the call.
        assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
    }

    #[test]
    fn fifo_input_redirection_waits_for_an_idle_writer_and_keeps_every_byte() {
        use std::io::{Read, Write};

        let root = tempfile::tempdir().unwrap();
        let fifo = root.path().join("input");
        make_fifo(&fifo);
        let mut writer = None;
        let mut checks = 0;
        let mut input = open_redirection(
            &fifo, FileRedirectionMode::Read, &mut LaunchPolicy(|| {
                checks += 1;
                if checks == 3 {
                    writer = Some(OpenOptions::new().write(true).open(&fifo).unwrap());
                }
                None
            }),
        ).unwrap();
        if cfg!(target_os = "linux") {
            assert_eq!(checks, 4, "the open must return once an idle writer connects");
        } else {
            assert!(checks >= 3, "the open must wait for a writer");
        }
        assert!(!rfs::fcntl_getfl(&input).unwrap().contains(rfs::OFlags::NONBLOCK));
        let mut writer = writer.unwrap();
        writer.write_all(b"every byte").unwrap();
        drop(writer);
        let mut received = Vec::new();
        input.read_to_end(&mut received).unwrap();
        assert_eq!(received, b"every byte");
    }

    #[test]
    fn fifo_output_redirection_keeps_append_and_clears_nonblocking() {
        let root = tempfile::tempdir().unwrap();
        let fifo = root.path().join("output");
        make_fifo(&fifo);
        let _reader = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK)
            .open(&fifo).unwrap();
        let output = open_redirection(
            &fifo, FileRedirectionMode::Append, &mut LaunchPolicy(|| None),
        ).unwrap();
        let flags = rfs::fcntl_getfl(&output).unwrap();
        assert!(flags.contains(rfs::OFlags::APPEND));
        assert!(!flags.contains(rfs::OFlags::NONBLOCK));
    }

    #[test]
    fn fifo_output_redirection_does_not_create_or_truncate_after_rename() {
        use std::os::unix::fs::FileTypeExt;

        for replace in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let fifo = root.path().join("output");
            let moved = root.path().join("moved-output");
            make_fifo(&fifo);
            let mut checks = 0;
            let error = open_redirection(
                &fifo, FileRedirectionMode::Write, &mut LaunchPolicy(|| {
                    checks += 1;
                    if checks == 2 {
                        std::fs::rename(&fifo, &moved).unwrap();
                        if replace {
                            std::fs::write(&fifo, b"keep this").unwrap();
                        }
                    }
                    None
                }),
            ).unwrap_err();
            assert_eq!(checks, 2, "the first open must wait for a reader");
            assert_eq!(error.kind, "redirection");
            assert!(std::fs::metadata(&moved).unwrap().file_type().is_fifo());
            if replace {
                assert!(error.message.contains("FIFO changed"));
                assert_eq!(std::fs::read(&fifo).unwrap(), b"keep this");
            } else {
                assert!(!fifo.exists());
            }
        }
    }

    #[test]
    fn managed_cancel_reaps_process_group_child() {
        let env = std::env::vars_os()
            .map(|(name, value)| (name.as_bytes().to_vec(), value.as_bytes().to_vec()))
            .collect();
        let cwd = std::env::current_dir().expect("current directory");
        let invocation = ProcessInvocation {
            target: b"sh".to_vec(),
            argv0: b"sh".to_vec(),
            argv: vec![b"-c".to_vec(), b"sleep 5".to_vec()],
            cwd: cwd.clone(),
            env,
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
        };
        let options = SpawnManagedOptions {
            stdin: ManagedStdio::Null,
            stdout: ManagedStdio::Piped,
            stderr: ManagedStdio::Null,
            group: ProcessGroupConfig::NewRoot,
            reset_signals: true,
            spawn: SpawnOptions::default(),
        };
        let child = spawn_managed(&invocation, options).expect("spawn managed child");

        assert_eq!(child.argv, invocation.argv);
        assert_eq!(child.cwd, cwd);
        assert!(child.env_overlay.is_empty());
        assert!(!child.detached);
        assert_eq!(child.group_id(), Some(child.pid));

        let status = cancel_managed(child, libc::SIGTERM, Duration::from_millis(10))
            .expect("cancel managed child")
            .expect("cancellation status");
        assert!(!status.success);
    }
    #[test]
    fn accepted_exit_codes_validate_bounds_and_keep_actual_status() {
        for invalid in [vec![], vec![-1], vec![256], vec![0, 0]] {
            assert!(AcceptedExitCodes::new(&invalid).is_err());
        }
        let accepted = AcceptedExitCodes::new(&[0, 1, 255]).unwrap();
        let status = ProcessStatus::exited(1);
        assert!(completion_error(&status, &[Some(accepted)], true).is_none());
        assert!(!status.success);
        assert_eq!(status.code, Some(1));
        let rejected_zero = completion_error(
            &ProcessStatus::exited(0),
            &[Some(AcceptedExitCodes::new(&[1]).unwrap())],
            false,
        )
        .unwrap();
        assert_eq!(rejected_zero.kind, "unexpected-exit");
        let signaled = ProcessStatus::signaled(libc::SIGTERM);
        let set = AcceptedExitCodes::new(&[0, 128 + i64::from(libc::SIGTERM)]).unwrap();
        assert_eq!(
            completion_error(&signaled, &[Some(set)], false)
                .unwrap()
                .kind,
            "signal"
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn pending_signal_relay_skips_shared_signals_and_re_raises_thread_private_ones() {
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        static SERIAL: Mutex<()> = Mutex::new(());
        static HANDLED: AtomicUsize = AtomicUsize::new(0);
        static STOP: AtomicBool = AtomicBool::new(false);

        extern "C" fn count(_: libc::c_int) {
            HANDLED.fetch_add(1, Ordering::SeqCst);
        }

        let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Initialize the probe before this test replaces the signal's handler.
        assert!(!pending_signals_are_shared(), "XNU pending signals belong to one thread");
        let signal = libc::SIGURG;
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = count as *const () as usize;
        // SAFETY: action is initialized storage and the mask is emptied.
        unsafe { libc::sigemptyset(&mut action.sa_mask) };
        let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: both structures are live and signal is a valid signal.
        assert_eq!(unsafe { libc::sigaction(signal, &action, &mut previous) }, 0);

        let receiver = std::thread::spawn(move || {
            // SAFETY: the set is initialized and applies to this thread.
            unsafe {
                let mut set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut set);
                libc::sigaddset(&mut set, signal);
                libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
            }
            while !STOP.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let routed = SignalsRoutedToWorker::on_this_thread();
        let pending_now = || {
            // SAFETY: pending is initialized storage.
            unsafe {
                let mut pending: libc::sigset_t = std::mem::zeroed();
                libc::sigpending(&mut pending);
                libc::sigismember(&pending, signal) == 1
            }
        };
        let drain = || {
            // SAFETY: the set is initialized and applies to this thread.
            unsafe {
                let mut set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut set);
                libc::sigaddset(&mut set, signal);
                libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
                libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
            }
        };

        // Where pending signals are shared, the kernel delivers them to the
        // worker when it unblocks, so the relay must leave them pending.
        HANDLED.store(0, Ordering::SeqCst);
        assert_eq!(unsafe { libc::pthread_kill(libc::pthread_self(), signal) }, 0);
        routed.relay_pending_signals_with(true);
        assert!(pending_now(), "the shared-pending relay consumed the signal");
        assert_eq!(HANDLED.load(Ordering::SeqCst), 0, "the relay ran the handler on the joining thread");
        drain();
        assert_eq!(HANDLED.load(Ordering::SeqCst), 1);

        // Where pending signals are thread-private, the relay consumes one and
        // re-raises it, so an unblocked thread receives it.
        HANDLED.store(0, Ordering::SeqCst);
        assert_eq!(unsafe { libc::pthread_kill(libc::pthread_self(), signal) }, 0);
        routed.relay_pending_signals_with(false);
        let mut waited = 0;
        while HANDLED.load(Ordering::SeqCst) == 0 && waited < 1000 {
            std::thread::sleep(Duration::from_millis(1));
            waited += 1;
        }
        assert_eq!(HANDLED.load(Ordering::SeqCst), 1, "the thread-private relay did not re-raise the signal");
        assert!(!pending_now(), "the relay left the consumed signal pending");

        STOP.store(true, Ordering::SeqCst);
        receiver.join().unwrap();
        drop(routed);
        // SAFETY: previous came from sigaction for this signal.
        unsafe { libc::sigaction(signal, &previous, std::ptr::null_mut()); }
    }
}
