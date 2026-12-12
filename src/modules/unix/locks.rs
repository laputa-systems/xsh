//! Record locks, open-file-description locks, `flock` and leases on a
//! descriptor the script owns.
//!
//! The lock lives as long as the kernel keeps it on that descriptor: closing
//! the descriptor (for POSIX record locks, any descriptor of the file in this
//! process) releases it, as does an explicit `unlock`. A blocking request can
//! also run on a helper thread, so the script can watch the kernel record the
//! waiting request (`/proc/locks` shows it with `->`) before it is granted.

use crate::modules::RuntimeOp;
use crate::modules::process::{Args, host_error};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};

pub(crate) fn handles(op: RuntimeOp) -> bool {
    matches!(
        op,
        RuntimeOp::UnixLockFd | RuntimeOp::UnixLockFdStart | RuntimeOp::UnixLockFdFinish | RuntimeOp::UnixSetLease
    )
}

pub(crate) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
    match op {
        RuntimeOp::UnixLockFd => lock_fd(args),
        RuntimeOp::UnixLockFdStart => lock_fd_start(args),
        RuntimeOp::UnixLockFdFinish => lock_fd_finish(args),
        RuntimeOp::UnixSetLease => set_lease(args),
        _ => unreachable!("lock primitive expected"),
    }
}

fn invalid(message: impl Into<String>, span: Span) -> RuntimeError {
    RuntimeError::new("invalid-argument", message.into()).with_span(span)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Flock,
    Posix,
    Ofd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Read,
    Write,
    Unlock,
}

/// One validated request: the descriptor stays the script's.
#[derive(Clone, Copy, Debug)]
struct Request {
    fd: libc::c_int,
    kind: Kind,
    mode: Mode,
    start: i64,
    length: i64,
}

fn descriptor(args: &Args<'_>, index: usize) -> Result<libc::c_int, RuntimeError> {
    let fd = args.int(index)?;
    libc::c_int::try_from(fd)
        .ok()
        .filter(|fd| *fd >= 0)
        .ok_or_else(|| invalid("fd must be a non-negative descriptor number", args.span()))
}

fn mode(name: &str, span: Span) -> Result<Mode, RuntimeError> {
    match name {
        "read" => Ok(Mode::Read),
        "write" => Ok(Mode::Write),
        "unlock" => Ok(Mode::Unlock),
        other => Err(invalid(format!("mode must be read, write or unlock, found `{other}`"), span)),
    }
}

fn request(args: &Args<'_>) -> Result<Request, RuntimeError> {
    let span = args.span();
    let fd = descriptor(args, 0)?;
    let kind = match args.str(1)?.as_str() {
        "flock" => Kind::Flock,
        "posix" => Kind::Posix,
        "ofd" => Kind::Ofd,
        other => return Err(invalid(format!("kind must be flock, posix or ofd, found `{other}`"), span)),
    };
    let mode = mode(&args.str(2)?, span)?;
    let start = args.int_or(3, 0)?;
    let length = args.int_or(4, 0)?;
    if start < 0 {
        return Err(invalid("start must not be negative", span));
    }
    if length < 0 {
        return Err(invalid("length must not be negative; 0 reaches end of file", span));
    }
    if kind == Kind::Flock && (start != 0 || length != 0) {
        return Err(invalid("a flock lock covers the whole file; start and length must be 0", span));
    }
    Ok(Request { fd, kind, mode, start, length })
}

/// Applies a request, retrying interruption. `wait` selects the blocking form.
fn apply(request: Request, wait: bool) -> io::Result<()> {
    loop {
        let status = match request.kind {
            Kind::Flock => {
                let mut operation = match request.mode {
                    Mode::Read => libc::LOCK_SH,
                    Mode::Write => libc::LOCK_EX,
                    Mode::Unlock => libc::LOCK_UN,
                };
                if !wait {
                    operation |= libc::LOCK_NB;
                }
                // SAFETY: flock only reads the descriptor number; a closed one reports EBADF.
                unsafe { libc::flock(request.fd, operation) }
            }
            Kind::Posix | Kind::Ofd => {
                // SAFETY: a C flock record contains only integers and padding.
                let mut record = unsafe { std::mem::zeroed::<libc::flock>() };
                record.l_type = match request.mode {
                    Mode::Read => libc::F_RDLCK,
                    Mode::Write => libc::F_WRLCK,
                    Mode::Unlock => libc::F_UNLCK,
                } as _;
                record.l_whence = libc::SEEK_SET as _;
                record.l_start = request.start as _;
                record.l_len = request.length as _;
                // OFD requests require l_pid 0; the zeroed record has it.
                let command = match (request.kind, wait) {
                    (Kind::Posix, false) => libc::F_SETLK,
                    (Kind::Posix, true) => libc::F_SETLKW,
                    #[cfg(target_os = "linux")]
                    (_, false) => libc::F_OFD_SETLK,
                    #[cfg(target_os = "linux")]
                    (_, true) => libc::F_OFD_SETLKW,
                    #[cfg(not(target_os = "linux"))]
                    _ => return Err(io::Error::from_raw_os_error(libc::ENOSYS)),
                };
                // SAFETY: the record is a live, initialised struct flock for the duration of the call.
                unsafe { libc::fcntl(request.fd, command, &record) }
            }
        };
        if status == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn lock_fd(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let request = request(args)?;
    let wait = args.bool_or(5, false)?;
    apply(request, wait).map_err(|error| host_error("unix-lock-fd", error, args.span()))?;
    Ok(Value::ok(Value::Unit))
}

/// Starts a blocking request on a helper thread and returns a completion
/// descriptor. It becomes readable once the request is granted or fails, and
/// `lock_fd_finish` reports which. The helper only names the script's
/// descriptor by number, so the script must keep it open until then.
fn lock_fd_start(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let span = args.span();
    let request = request(args)?;
    if request.mode == Mode::Unlock {
        return Err(invalid("lock_fd_start waits for a read or write lock; unlock with lock_fd", span));
    }
    // SAFETY: F_GETFD only inspects the descriptor table.
    if unsafe { libc::fcntl(request.fd, libc::F_GETFD) } == -1 {
        return Err(host_error("unix-lock-fd-start", io::Error::last_os_error(), span));
    }
    let mut ends = [0 as libc::c_int; 2];
    // SAFETY: socketpair writes two descriptors into the array.
    let made = unsafe {
        libc::socketpair(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0, ends.as_mut_ptr())
    };
    if made != 0 {
        return Err(host_error("unix-lock-fd-start", io::Error::last_os_error(), span));
    }
    // SAFETY: socketpair succeeded, so both descriptors are new and owned here.
    let (script_end, helper_end) = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
    let spawned = std::thread::Builder::new()
        .name("xsh-lock-wait".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let code: i32 = match apply(request, true) {
                Ok(()) => 0,
                Err(error) => error.raw_os_error().unwrap_or(libc::EIO),
            };
            let bytes = code.to_ne_bytes();
            // SAFETY: the helper owns its end; NOSIGNAL turns a closed peer into EPIPE.
            unsafe {
                libc::send(helper_end.as_raw_fd(), bytes.as_ptr().cast(), bytes.len(), libc::MSG_NOSIGNAL);
            }
        });
    if let Err(error) = spawned {
        return Err(host_error("unix-lock-fd-start", error, span));
    }
    Ok(Value::ok(Value::Int(i64::from(script_end.into_raw_fd()))))
}

/// Waits for a started request, closes its completion descriptor, and
/// returns the request's outcome.
fn lock_fd_finish(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let span = args.span();
    let fd = descriptor(args, 0)?;
    // SAFETY: F_GETFD only inspects the descriptor table.
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1 {
        return Err(host_error("unix-lock-fd-finish", io::Error::last_os_error(), span));
    }
    // SAFETY: the script hands its completion descriptor back; it is closed here.
    let completion = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut bytes = [0_u8; 4];
    let mut filled = 0;
    while filled < bytes.len() {
        // SAFETY: the buffer slice is live and writable for its length.
        let read = unsafe {
            libc::recv(completion.as_raw_fd(), bytes[filled..].as_mut_ptr().cast(), bytes.len() - filled, 0)
        };
        match read {
            0 => return Err(invalid("descriptor is not a lock_fd_start completion", span)),
            count if count > 0 => filled += count as usize,
            _ => {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if error.raw_os_error() == Some(libc::ENOTSOCK) {
                    let _ = completion.into_raw_fd();
                    return Err(invalid("descriptor is not a lock_fd_start completion", span));
                }
                return Err(host_error("unix-lock-fd-finish", error, span));
            }
        }
    }
    match i32::from_ne_bytes(bytes) {
        0 => Ok(Value::ok(Value::Unit)),
        code => Err(host_error("unix-lock-fd", io::Error::from_raw_os_error(code), span)),
    }
}

fn set_lease(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let span = args.span();
    let fd = descriptor(args, 0)?;
    let lease = match mode(&args.str(1)?, span)? {
        Mode::Read => libc::F_RDLCK,
        Mode::Write => libc::F_WRLCK,
        Mode::Unlock => libc::F_UNLCK,
    };
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (fd, lease);
        return Err(host_error("unix-set-lease", io::Error::from_raw_os_error(libc::ENOSYS), span));
    }
    #[cfg(target_os = "linux")]
    loop {
        // SAFETY: F_SETLEASE takes the lease type as an integer argument.
        if unsafe { libc::fcntl(fd, libc::F_SETLEASE, lease) } == 0 {
            return Ok(Value::ok(Value::Unit));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(host_error("unix-set-lease", error, span));
        }
    }
}
