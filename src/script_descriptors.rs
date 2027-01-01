//! Descriptors a script names by number. The script owns them, so nothing in
//! Rust holds a handle that proves one stays open.

use std::io;
use std::os::fd::{BorrowedFd, OwnedFd, RawFd};
use std::sync::{PoisonError, RwLock};

/// Parallel pipeline workers can close a number while another duplicates it.
/// Closes share the lock, so one that lingers delays no other close.
static CLOSES: RwLock<()> = RwLock::new(());

/// Duplicates `fd` to an owned close-on-exec descriptor numbered `min` or
/// higher. A closed number, or a standard stream absent at startup, is `EBADF`.
pub(crate) fn duplicate(fd: RawFd, min: RawFd) -> io::Result<OwnedFd> {
    crate::startup_stdio::check(fd)?;
    let _no_closes = CLOSES.write().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: F_GETFD established that the descriptor is open, and script
    // closes wait for the lock, which outlives the borrow.
    let source = unsafe { BorrowedFd::borrow_raw(fd) };
    rustix::io::fcntl_dupfd_cloexec(source, min).map_err(io::Error::from)
}

/// Closes a descriptor the script owns.
///
/// # Safety
///
/// `fd` must be a descriptor the script owns, and no Rust value may own it.
pub(crate) unsafe fn close(fd: RawFd) {
    let _closing = CLOSES.read().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: the caller guarantees the script owns this descriptor.
    unsafe { rustix::io::close(fd) };
    // A closed VM descriptor ends every guest-memory slot that named it.
    crate::modules::guest_memory::close_vm(crate::modules::guest_memory::Owner::Fd(fd));
}
