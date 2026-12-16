//! Descriptor replacement and explicit process credential transitions.

use crate::modules::RuntimeOp;
use crate::modules::process::{Args, host_error, name_error};
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use std::fs::OpenOptions;
use std::io;
use std::mem::ManuallyDrop;
use rustix::io as rio;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;

pub(crate) fn handles(op: RuntimeOp) -> bool {
    matches!(op, RuntimeOp::UnixRedirectFd | RuntimeOp::UnixDupFd | RuntimeOp::UnixDuplicateFd
        | RuntimeOp::UnixSetGroups | RuntimeOp::UnixSetCredentials
        | RuntimeOp::UnixSetUid | RuntimeOp::UnixSetGid
        | RuntimeOp::UnixSetResuid | RuntimeOp::UnixSetResgid)
}

pub(crate) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
    match op {
        RuntimeOp::UnixRedirectFd => redirect_fd(args),
        RuntimeOp::UnixDupFd => dup_fd(args),
        RuntimeOp::UnixDuplicateFd => duplicate_fd(args),
        RuntimeOp::UnixSetUid => set_identity(args, true),
        RuntimeOp::UnixSetGid => set_identity(args, false),
        RuntimeOp::UnixSetResuid => set_resid(args, true),
        RuntimeOp::UnixSetResgid => set_resid(args, false),
        RuntimeOp::UnixSetGroups => set_groups(args),
        RuntimeOp::UnixSetCredentials => set_credentials(args),
        _ => unreachable!("Unix process primitive expected"),
    }
}

fn invalid(kind: &str, message: &str, span: Span) -> RuntimeError {
    RuntimeError::new(kind, message).with_span(span)
}

fn descriptor(fd: i64, kind: &str, span: Span) -> Result<libc::c_int, RuntimeError> {
    libc::c_int::try_from(fd).ok().filter(|fd| *fd >= 0)
        .ok_or_else(|| invalid(kind, "fd must be between 0 and 2147483647", span))
}

fn checked_fd<'a>(fd: libc::c_int, kind: &str, span: Span) -> Result<BorrowedFd<'a>, RuntimeError> {
    crate::startup_stdio::check(fd).map_err(|error| host_error(kind, error, span))?;
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), span));
    }
    // SAFETY: F_GETFD established that the descriptor is open; the caller must keep it open throughout the borrow.
    Ok(unsafe { BorrowedFd::borrow_raw(fd) })
}

/// Descriptor replacement must survive exec, including when open allocated
/// the target descriptor itself or source and target were already equal.
fn duplicate(source: libc::c_int, target: libc::c_int, kind: &str, span: Span) -> Result<(), RuntimeError> {
    #[cfg(target_os = "macos")]
    let inherited = crate::inherited_descriptors::snapshot()
        .map_err(|error| host_error(kind, error, span))?;
    let source_fd = checked_fd(source, kind, span)?;
    #[cfg(target_os = "macos")]
    let replacement = inherited.prepare(source_fd, target)
        .map_err(|error| host_error(kind, error, span))?;
    if source == target {
        let cleared = rio::fcntl_getfd(source_fd)
            .and_then(|flags| rio::fcntl_setfd(source_fd, flags - rio::FdFlags::CLOEXEC));
        cleared.map_err(|error| host_error(kind, io::Error::from(error), span))?;
    } else if unsafe { libc::fcntl(target, libc::F_GETFD) } != -1 {
        // SAFETY: F_GETFD established that the target is open; ManuallyDrop retains the caller's ownership and the caller must keep it open during replacement.
        let mut target_fd = ManuallyDrop::new(unsafe { OwnedFd::from_raw_fd(target) });
        rio::dup2(source_fd, &mut target_fd)
            .map_err(|error| host_error(kind, io::Error::from(error), span))?;
    } else {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EBADF) {
            return Err(host_error(kind, error, span));
        }
        let duplicated = rio::fcntl_dupfd_cloexec(source_fd, target)
            .map_err(|error| host_error(kind, io::Error::from(error), span))?;
        if duplicated.as_raw_fd() != target {
            return Err(host_error(kind, io::Error::from_raw_os_error(libc::EBUSY), span));
        }
        rio::fcntl_setfd(&duplicated, rio::FdFlags::empty())
            .map_err(|error| host_error(kind, io::Error::from(error), span))?;
        let _ = duplicated.into_raw_fd();
    }
    crate::startup_stdio::replaced(target);
    #[cfg(target_os = "macos")]
    replacement.commit();
    Ok(())
}

fn redirect_fd(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let kind = "unix-redirect-fd";
    let span = args.span();
    let target = descriptor(args.int(0)?, kind, span)?;
    let path = args.path(1)?;
    let write = args.bool_or(2, false)?;
    let append = args.bool_or(3, false)?;
    let mode = args.int_or(4, 438)?;
    let exact_create_mode = args.bool_or(5, false)?;
    if exact_create_mode && !write {
        return Err(invalid(kind, "exact_create_mode requires write: true", span));
    }
    if append && !write {
        return Err(invalid(kind, "append requires write: true", span));
    }
    if !(0..=4095).contains(&mode) {
        return Err(invalid(kind, "mode must be between 0 and 4095", span));
    }
    let mut options = OpenOptions::new();
    options.mode(mode as u32);
    if write {
        options.write(true).create(true).append(append).truncate(!append);
    } else {
        options.read(true);
    }
    let opened = if exact_create_mode {
        // Exclusive creation identifies the only file whose permissions we
        // own. The initial umask-filtered mode never grants extra access.
        options.create(false).create_new(true);
        match options.open(&path) {
            Ok(file) => rustix::fs::fchmod(&file, rustix::fs::Mode::from_raw_mode(mode as _))
                .map(|()| file).map_err(io::Error::from),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                // Never create during reopen or chmod an existing file. A
                // concurrent removal stays a host error for the caller.
                options.create_new(false);
                options.open(&path)
            }
            Err(error) => Err(error),
        }
    } else {
        options.open(&path)
    };
    let file = opened
        .map_err(|error| name_error(&path.display().to_string(), host_error(kind, error, span)))?;
    duplicate(file.as_raw_fd(), target, kind, span)?;
    if file.as_raw_fd() == target {
        let _ = file.into_raw_fd();
    }
    Ok(Value::ok(Value::Unit))
}

fn dup_fd(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let kind = "unix-dup-fd";
    let span = args.span();
    let source = descriptor(args.int(0)?, kind, span)?;
    let target = descriptor(args.int(1)?, kind, span)?;
    duplicate(source, target, kind, span)?;
    Ok(Value::ok(Value::Unit))
}

fn duplicate_fd(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let kind = "unix-duplicate-fd";
    let span = args.span();
    let source = descriptor(args.int(0)?, kind, span)?;
    let min_fd = descriptor(args.int_or(1, 3)?, kind, span)?;
    let source_fd = checked_fd(source, kind, span)?;
    let saved = rio::fcntl_dupfd_cloexec(source_fd, min_fd)
        .map_err(|error| host_error(kind, io::Error::from(error), span))?;
    Ok(Value::ok(Value::Int(i64::from(saved.into_raw_fd()))))
}

// The all-ones UID/GID is the keep-current sentinel in credential syscalls;
// an explicit identity must never silently mean "leave it unchanged".
fn identity(id: i64, kind: &str, span: Span) -> Result<u32, RuntimeError> {
    u32::try_from(id).ok().filter(|id| *id != u32::MAX)
        .ok_or_else(|| invalid(kind, "identity must be between 0 and 4294967294", span))
}

fn group_ids(args: &Args<'_>, index: usize, kind: &str) -> Result<Vec<libc::gid_t>, RuntimeError> {
    args.ints(index)?.into_iter()
        .map(|id| identity(id, kind, args.span()))
        .collect()
}

fn replace_groups(groups: &[libc::gid_t], kind: &str, span: Span) -> Result<(), RuntimeError> {
    // libc coordinates credential changes with other process threads on Linux.
    if unsafe { libc::setgroups(groups.len() as _, groups.as_ptr()) } == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), span));
    }
    Ok(())
}

fn set_groups(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let kind = "unix-set-groups";
    let groups = group_ids(args, 0, kind)?;
    replace_groups(&groups, kind, args.span())?;
    Ok(Value::ok(Value::Unit))
}

/// Validate the whole request before touching credentials. Supplementary
/// groups and the primary GID must change before dropping UID privileges;
/// syscall failures cannot roll back completed credential changes.
fn set_credentials(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let kind = "unix-set-credentials";
    let span = args.span();
    let uid = identity(args.int(0)?, kind, span)?;
    let gid = identity(args.int(1)?, kind, span)?;
    let groups = group_ids(args, 2, kind)?;
    replace_groups(&groups, kind, span)?;
    if unsafe { libc::setgid(gid) } == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), span));
    }
    if unsafe { libc::setuid(uid) } == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), span));
    }
    Ok(Value::ok(Value::Unit))
}

fn set_identity(args: &Args<'_>, user: bool) -> Result<Value, RuntimeError> {
    let kind = if user { "unix-set-uid" } else { "unix-set-gid" };
    let id = identity(args.int(0)?, kind, args.span())?;
    let result = unsafe {
        if user { libc::setuid(id) } else { libc::setgid(id) }
    };
    if result == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), args.span()));
    }
    Ok(Value::ok(Value::Unit))
}

/// Sets the real, effective and saved IDs in one call; a `null` ID stays as it
/// is. The three IDs are independent, unlike setuid and setgid, which a
/// privileged process applies to all three.
fn set_resid(args: &Args<'_>, user: bool) -> Result<Value, RuntimeError> {
    let kind = if user { "unix-set-resuid" } else { "unix-set-resgid" };
    let span = args.span();
    // All-ones is the kernel's "leave unchanged" value.
    let mut ids = [u32::MAX; 3];
    for (index, id) in ids.iter_mut().enumerate() {
        if let Some(value) = args.int_or_null(index)? {
            *id = identity(value, kind, span)?;
        }
    }
    apply_resid(user, ids, kind, span)?;
    Ok(Value::ok(Value::Unit))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn apply_resid(user: bool, ids: [u32; 3], kind: &str, span: Span) -> Result<(), RuntimeError> {
    let result = unsafe {
        if user { libc::setresuid(ids[0], ids[1], ids[2]) } else { libc::setresgid(ids[0], ids[1], ids[2]) }
    };
    if result == -1 {
        return Err(host_error(kind, io::Error::last_os_error(), span));
    }
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn apply_resid(_user: bool, _ids: [u32; 3], _kind: &str, span: Span) -> Result<(), RuntimeError> {
    Err(RuntimeError::new(
        "unsupported-platform",
        "unix.set_resuid and unix.set_resgid are implemented on Linux",
    )
    .with_span(span))
}
