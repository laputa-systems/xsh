//! Stops `lslocks` between its read of `/proc/locks` and the rest of its
//! collection, so a test can end the lock's holder in that window.
//!
//! `owner-exit-observer DIRECTORY HOLDER_PID INODE MAJOR:MINOR COUNT WORDS...`
//! traces two commands, the reference in the first COUNT words and the
//! candidate in the rest, each until it has read the holder's row. It reports
//! both rows, waits for `RESUME`, lets both finish and reports their exit
//! codes, negative for a signal. Their output goes to `reference.stdout`,
//! `candidate.stderr` and so on in DIRECTORY.
//!
//! TERM and the test's own timeout may kill the observer at any point:
//! PTRACE_O_EXITKILL then makes the kernel kill both commands.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitOptions, WaitStatus};
use rustix::time::Timespec;

use crate::keeper::{json_string, reply};

const AUDIT_ARCH_X86_64: u32 = 0xC000_003E;
const PTRACE_GET_SYSCALL_INFO: i32 = 0x420E;
const SYSCALL_ENTRY: u8 = 1;
const SYSCALL_EXIT: u8 = 2;
/// The syscall record up to the third argument of an entry.
const ENTRY_RECORD: i64 = 80;
/// The syscall record up to the error flag of an exit.
const EXIT_RECORD: i64 = 33;
const SYS_READ: u64 = 0;
const SYSCALL_STOP: i32 = libc::SIGTRAP | 0x80;
const MAX_SNAPSHOT: usize = 65536;

/// The kernel's `struct ptrace_syscall_info`, with its union as plain words.
#[repr(C)]
#[derive(Default)]
struct SyscallInfo {
    op: u8,
    reserved: u8,
    flags: u16,
    arch: u32,
    instruction_pointer: u64,
    stack_pointer: u64,
    data: [u64; 8],
}

/// Only requests that take integers or a pointer to storage the caller keeps
/// alive for the call may go through here.
fn ptrace(request: i32, tid: i32, address: usize, data: usize) -> Result<i64, String> {
    // SAFETY: every caller passes integers or the address of a live, writable
    // value large enough for the request; the kernel rejects a foreign thread.
    let result = unsafe { libc::ptrace(request as _, tid, address, data) };
    if result == -1 {
        return Err(format!("ptrace request={request} pid={tid}: {}", io::Error::last_os_error()));
    }
    Ok(result)
}

struct Holder {
    pid: i32,
    inode: u64,
    device: (u32, u32),
}

impl Holder {
    /// The holder's complete line in a `/proc/locks` snapshot.
    fn row<'a>(&self, snapshot: &'a [u8]) -> Option<&'a str> {
        snapshot.split_inclusive(|byte| *byte == b'\n').find_map(|line| {
            let line = std::str::from_utf8(line).ok()?;
            let fields: Vec<&str> = line.strip_suffix('\n')?.split_ascii_whitespace().collect();
            let [_, "POSIX", "ADVISORY", "WRITE", pid, identity, _, _] = fields.as_slice() else {
                return None;
            };
            let (device, inode) = identity.rsplit_once(':')?;
            let (major, minor) = device.split_once(':')?;
            let device = (
                u32::from_str_radix(major, 16).ok()?,
                u32::from_str_radix(minor, 16).ok()?,
            );
            let found = pid.parse() == Ok(self.pid)
                && inode.parse() == Ok(self.inode)
                && device == self.device;
            found.then_some(line)
        })
    }
}

struct Tracee {
    child: Child,
    threads: BTreeSet<i32>,
    unattached: BTreeSet<i32>,
    held: i32,
}

impl Tracee {
    /// Starts the command in its own process group. Its exec stops it.
    fn start(words: &[OsString], directory: &Path, label: &str) -> Result<Self, String> {
        let capture = |stream: &str| -> Result<File, String> {
            let path = directory.join(format!("{label}.{stream}"));
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .map_err(|error| format!("create {}: {error}", path.display()))
        };
        let (program, arguments) = words.split_first().ok_or("the traced command is empty")?;
        let mut command = Command::new(program);
        command
            .args(arguments)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(capture("stdout")?)
            .stderr(capture("stderr")?);
        // SAFETY: the closure only makes the async-signal-safe ptrace system call.
        unsafe {
            command.pre_exec(|| {
                if libc::ptrace(libc::PTRACE_TRACEME, 0, 0_usize, 0_usize) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().map_err(|error| format!("start {label}: {error}"))?;
        let pid = child.id() as i32;
        Ok(Self {
            child,
            threads: BTreeSet::from([pid]),
            unattached: BTreeSet::new(),
            held: pid,
        })
    }

    fn pid(&self) -> i32 {
        self.child.id() as i32
    }

    fn group(&self) -> Result<Pid, String> {
        Pid::from_raw(self.pid()).ok_or_else(|| "invalid tracee pid".to_string())
    }

    fn wait(&mut self, deadline: Instant) -> Result<(i32, WaitStatus), String> {
        let options = WaitOptions::NOHANG | WaitOptions::from_bits_retain(libc::__WALL as u32);
        loop {
            let waited = rustix::process::waitpgid(self.group()?, options)
                .map_err(|error| format!("wait for tracee: {error}"))?;
            if let Some((tid, status)) = waited {
                let tid = tid.as_raw_nonzero().get();
                if !status.stopped() {
                    self.threads.remove(&tid);
                }
                return Ok((tid, status));
            }
            if Instant::now() >= deadline {
                return Err("owned syscall observer exceeded its deadline".to_string());
            }
            std::thread::yield_now();
        }
    }

    /// Whether the stop only announces a new thread.
    fn new_thread_stop(&mut self, tid: i32, status: WaitStatus) -> Result<bool, String> {
        match status.as_raw() >> 16 {
            libc::PTRACE_EVENT_FORK | libc::PTRACE_EVENT_VFORK => {
                return Err("lslocks observer encountered an unexpected process fork".to_string());
            }
            libc::PTRACE_EVENT_CLONE => {
                let mut thread: libc::c_ulong = 0;
                ptrace(libc::PTRACE_GETEVENTMSG as i32, tid, 0, (&raw mut thread).addr())?;
                let thread = thread as i32;
                if self.threads.insert(thread) {
                    self.unattached.insert(thread);
                }
                return Ok(true);
            }
            0 => {}
            _ => return Ok(self.threads.insert(tid)),
        }
        Ok(self.threads.insert(tid)
            || (status.stopping_signal() == Some(libc::SIGSTOP) && self.unattached.remove(&tid)))
    }

    /// Runs the command until one of its threads has read the holder's row,
    /// and leaves that thread stopped at the end of the read.
    fn pause_after_holder_read(&mut self, holder: &Holder, deadline: Instant) -> Result<String, String> {
        let (_, status) = self.wait(deadline)?;
        if status.stopping_signal() != Some(libc::SIGTRAP) {
            return Err(format!("tracee did not stop at its exec: {status:?}"));
        }
        let options = libc::PTRACE_O_TRACESYSGOOD
            | libc::PTRACE_O_TRACEFORK
            | libc::PTRACE_O_TRACEVFORK
            | libc::PTRACE_O_TRACECLONE
            | libc::PTRACE_O_TRACEEXEC
            | libc::PTRACE_O_EXITKILL;
        ptrace(libc::PTRACE_SETOPTIONS as i32, self.pid(), 0, options as usize)?;
        let mut resumed = self.pid();
        let mut delivered = 0;
        let mut pending_reads: BTreeMap<i32, (u64, u64)> = BTreeMap::new();
        let mut snapshots: BTreeMap<i32, Vec<u8>> = BTreeMap::new();
        loop {
            if resumed != 0 {
                ptrace(libc::PTRACE_SYSCALL as i32, resumed, 0, delivered as usize)?;
            }
            let (tid, status) = self.wait(deadline)?;
            resumed = tid;
            delivered = 0;
            let Some(signal) = status.stopping_signal() else {
                resumed = 0;
                pending_reads.remove(&tid);
                if tid == self.pid() {
                    return Err("tracee exited before returning the owned /proc/locks row".to_string());
                }
                continue;
            };
            if self.new_thread_stop(tid, status)? {
                continue;
            }
            if status.as_raw() >> 16 == libc::PTRACE_EVENT_EXEC {
                pending_reads.clear();
                continue;
            }
            if signal != SYSCALL_STOP {
                delivered = signal;
                continue;
            }
            let mut info = SyscallInfo::default();
            let available = ptrace(
                PTRACE_GET_SYSCALL_INFO,
                tid,
                size_of::<SyscallInfo>(),
                (&raw mut info).addr(),
            )?;
            if info.arch != AUDIT_ARCH_X86_64 {
                return Err("syscall observer requires x86_64 Linux tracees".to_string());
            }
            if info.op == SYSCALL_ENTRY {
                if available < ENTRY_RECORD {
                    return Err("kernel returned a truncated syscall entry record".to_string());
                }
                pending_reads.remove(&tid);
                if info.data[0] == SYS_READ {
                    pending_reads.insert(tid, (info.data[1], info.data[2]));
                }
            } else if info.op == SYSCALL_EXIT {
                if available < EXIT_RECORD {
                    return Err("kernel returned a truncated syscall exit record".to_string());
                }
                let Some((descriptor, address)) = pending_reads.remove(&tid) else {
                    continue;
                };
                let count = usize::try_from(info.data[0].cast_signed()).unwrap_or(0);
                if count == 0 || !reads_lock_table(tid, descriptor)? {
                    continue;
                }
                let snapshot = snapshots.entry(tid).or_default();
                let start = snapshot.len();
                if count > MAX_SNAPSHOT - start {
                    return Err("owned procfs lock snapshot exceeds 64 KiB".to_string());
                }
                snapshot.resize(start + count, 0);
                File::open(format!("/proc/{tid}/mem"))
                    .and_then(|memory| memory.read_exact_at(&mut snapshot[start..], address))
                    .map_err(|error| format!("read tracee memory: {error}"))?;
                if let Some(row) = holder.row(snapshot) {
                    self.held = tid;
                    return Ok(row.to_string());
                }
            }
        }
    }

    fn finish(&mut self, deadline: Instant) -> Result<i32, String> {
        ptrace(libc::PTRACE_CONT as i32, self.held, 0, 0)?;
        loop {
            let (tid, status) = self.wait(deadline)?;
            let Some(signal) = status.stopping_signal() else {
                if tid == self.pid() {
                    return status
                        .exit_status()
                        .or_else(|| status.terminating_signal().map(|signal| -signal))
                        .ok_or_else(|| format!("unknown tracee status {status:?}"));
                }
                continue;
            };
            let silent = self.new_thread_stop(tid, status)?
                || status.as_raw() >> 16 == libc::PTRACE_EVENT_EXEC
                || signal == SYSCALL_STOP;
            let delivered = if silent { 0 } else { signal };
            ptrace(libc::PTRACE_CONT as i32, tid, 0, delivered as usize)?;
        }
    }

    fn stop(&mut self) -> Result<(), String> {
        match rustix::process::kill_process_group(self.group()?, Signal::KILL) {
            Ok(()) | Err(Errno::SRCH) => {}
            Err(error) => return Err(format!("kill tracee: {error}")),
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.threads.is_empty() {
            self.wait(deadline)?;
        }
        Ok(())
    }
}

fn reads_lock_table(tid: i32, descriptor: u64) -> Result<bool, String> {
    std::fs::read_link(format!("/proc/{tid}/fd/{descriptor}"))
        .map(|target| target == Path::new("/proc/locks"))
        .map_err(|error| format!("read tracee descriptor: {error}"))
}

fn wait_for_resume(holder: &Holder, deadline: Instant) -> Result<(), String> {
    let stdin = io::stdin();
    let timeout = Timespec::try_from(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| error.to_string())?;
    let mut request = String::new();
    let mut fds = [PollFd::from_borrowed_fd(stdin.as_fd(), PollFlags::IN)];
    if rustix::event::poll(&mut fds, Some(&timeout)).map_err(|error| error.to_string())? > 0 {
        stdin.read_line(&mut request).map_err(|error| error.to_string())?;
    }
    if request != "RESUME\n" {
        return Err("observer expected RESUME after the holder was reaped".to_string());
    }
    if Path::new(&format!("/proc/{}", holder.pid)).exists() {
        return Err("holder still exists at the collection barrier".to_string());
    }
    let locks = std::fs::read("/proc/locks").map_err(|error| error.to_string())?;
    if holder.row(&locks).is_some() {
        return Err("owned lock still exists at the collection barrier".to_string());
    }
    Ok(())
}

fn trace(
    holder: &Holder,
    directory: &Path,
    commands: [(&str, &[OsString]); 2],
    tracees: &mut Vec<Tracee>,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut rows = Vec::new();
    for (label, words) in commands {
        tracees.push(Tracee::start(words, directory, label)?);
        let row = tracees
            .last_mut()
            .ok_or("no tracee")?
            .pause_after_holder_read(holder, deadline)
            .map_err(|error| format!("{label}: {error}"))?;
        rows.push(format!("\"{label}_row\":{}", json_string(&row)));
    }
    reply(&format!(
        "{{\"holder_pid\":{},\"inode\":{},{}}}",
        holder.pid,
        holder.inode,
        rows.join(","),
    ))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    wait_for_resume(holder, deadline)?;
    let mut codes = Vec::new();
    for ((label, _), tracee) in commands.iter().zip(tracees) {
        codes.push(format!("\"{label}\":{}", tracee.finish(deadline)?));
    }
    reply(&format!("{{{}}}", codes.join(",")))
}

pub(crate) fn observe(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    const USAGE: &str =
        "usage: owner-exit-observer DIRECTORY HOLDER_PID INODE MAJOR:MINOR COUNT WORDS...";
    let args: Vec<OsString> = args.collect();
    let [directory, pid, inode, device, count, words @ ..] = args.as_slice() else {
        return Err(USAGE.to_string());
    };
    let text = |arg: &OsString| arg.to_str().map(str::to_string).ok_or(USAGE);
    let device = text(device)?;
    let (major, minor) = device.split_once(':').ok_or(USAGE)?;
    let holder = Holder {
        pid: text(pid)?.parse().map_err(|_| USAGE)?,
        inode: text(inode)?.parse().map_err(|_| USAGE)?,
        device: (
            major.parse().map_err(|_| USAGE)?,
            minor.parse().map_err(|_| USAGE)?,
        ),
    };
    let count: usize = text(count)?.parse().map_err(|_| USAGE)?;
    let (reference, candidate) = words.split_at_checked(count).ok_or(USAGE)?;

    let mut tracees = Vec::new();
    let outcome = if cfg!(target_arch = "x86_64") {
        let commands = [("reference", reference), ("candidate", candidate)];
        trace(&holder, Path::new(directory), commands, &mut tracees)
    } else {
        Err("owner disappearance observer supports x86_64 Linux only".to_string())
    };
    let Err(mut message) = outcome else {
        return Ok(());
    };
    for tracee in &mut tracees {
        if let Err(error) = tracee.stop() {
            message = format!("{message}; owned tracee cleanup also failed: {error}");
        }
    }
    reply(&format!("{{\"error\":{}}}", json_string(&message)))?;
    Err(message)
}
