//! System V IPC calls made straight to the kernel. The distribution build links
//! this helper against Crabc, whose libc has only `semctl` of this family.
//!
//! Each function returns what its libc namesake does and sets `errno`.

use std::ffi::{c_int, c_long, c_void};

/// Passes every argument in a full register, as `syscall(2)` requires.
macro_rules! call {
    ($number:ident $(, $argument:expr)*) => {
        // SAFETY: the caller upholds the contract of the named system call.
        unsafe { libc::syscall(libc::$number $(, $argument)*) }
    };
}

pub(crate) fn msgget(key: libc::key_t, flags: c_int) -> c_int {
    call!(SYS_msgget, c_long::from(key), c_long::from(flags)) as c_int
}

pub(crate) unsafe fn msgctl(id: c_int, command: c_int, status: *mut c_void) -> c_int {
    call!(SYS_msgctl, c_long::from(id), c_long::from(command), status) as c_int
}

pub(crate) unsafe fn msgsnd(id: c_int, message: *const c_void, size: usize, flags: c_int) -> c_int {
    call!(SYS_msgsnd, c_long::from(id), message, size, c_long::from(flags)) as c_int
}

pub(crate) unsafe fn msgrcv(
    id: c_int,
    message: *mut c_void,
    size: usize,
    kind: c_long,
    flags: c_int,
) -> c_int {
    call!(SYS_msgrcv, c_long::from(id), message, size, kind, c_long::from(flags)) as c_int
}

pub(crate) fn semget(key: libc::key_t, count: c_int, flags: c_int) -> c_int {
    call!(SYS_semget, c_long::from(key), c_long::from(count), c_long::from(flags)) as c_int
}

pub(crate) unsafe fn semop(id: c_int, operations: *mut libc::sembuf, count: usize) -> c_int {
    call!(SYS_semop, c_long::from(id), operations, count) as c_int
}

pub(crate) fn shmget(key: libc::key_t, size: usize, flags: c_int) -> c_int {
    call!(SYS_shmget, c_long::from(key), size, c_long::from(flags)) as c_int
}

pub(crate) unsafe fn shmctl(id: c_int, command: c_int, status: *mut c_void) -> c_int {
    call!(SYS_shmctl, c_long::from(id), c_long::from(command), status) as c_int
}

/// Returns `usize::MAX` as an address on failure.
pub(crate) unsafe fn shmat(id: c_int, address: *const c_void, flags: c_int) -> *mut c_void {
    let attached = call!(SYS_shmat, c_long::from(id), address, c_long::from(flags));
    std::ptr::with_exposed_provenance_mut(attached as usize)
}

pub(crate) unsafe fn shmdt(address: *const c_void) -> c_int {
    call!(SYS_shmdt, address) as c_int
}
