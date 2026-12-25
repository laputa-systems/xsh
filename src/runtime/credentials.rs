//! The identity a command plan asks its child to take before it executes.

use std::io;
use std::sync::Arc;

pub const KIND: &str = "credentials";

/// Marks the OS error number a failed credential change reports to the parent,
/// above the bits an errno and a namespace step use.
const FAILED: i32 = 1 << 24;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Credentials {
    pub uid: u32,
    pub gid: u32,
    /// The complete supplementary group list, which replaces the inherited one.
    pub groups: Arc<[u32]>,
}

/// The host error behind a failed credential change, or `None` when `error`
/// is any other spawn failure.
pub(crate) fn change_failure(error: &io::Error) -> Option<io::Error> {
    let raw = error.raw_os_error()?;
    (raw > 0 && raw & FAILED != 0).then(|| io::Error::from_raw_os_error(raw & !FAILED))
}

/// The hook that gives the child `credentials`. It belongs after every step
/// that needs the caller's privileges and directly before the exec.
#[cfg(target_os = "linux")]
pub(crate) fn child_hook(
    credentials: &Credentials,
) -> io::Result<impl FnMut() -> io::Result<()> + Send + Sync + 'static> {
    let Credentials { uid, gid, groups } = credentials.clone();
    Ok(move || {
        // SAFETY: the calls are async-signal-safe and the group list outlives
        // them. libc applies each change to every thread, which matters when
        // unix.exec runs the hook in the calling process.
        let changed = unsafe {
            libc::setgroups(groups.len() as _, groups.as_ptr()) == 0
                && libc::setresgid(gid, gid, gid) == 0
                && libc::setresuid(uid, uid, uid) == 0
        };
        if changed {
            Ok(())
        } else {
            let errno = io::Error::last_os_error().raw_os_error().unwrap_or(libc::EPERM);
            Err(io::Error::from_raw_os_error(FAILED | errno))
        }
    })
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn child_hook(_credentials: &Credentials) -> io::Result<fn() -> io::Result<()>> {
    Err(io::Error::from_raw_os_error(FAILED | libc::ENOTSUP))
}
