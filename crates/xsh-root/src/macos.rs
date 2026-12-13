use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};

use crate::Resolve;

// `O_RESOLVE_BENEATH` is present in the macOS 26 SDK's `sys/fcntl.h` as
// `0x00001000`. libc 0.2.186 does not expose the Darwin constant yet.
const O_RESOLVE_BENEATH: libc::c_int = 0x0000_1000;
// `O_NOFOLLOW_ANY` is `0x20000000` in the same header: it fails the open when
// any component of the path is a symbolic link.
const O_NOFOLLOW_ANY: libc::c_int = 0x2000_0000;

pub(crate) fn open_root(path: &CStr) -> io::Result<OwnedFd> {
    open_directory(|flags| {
        // SAFETY: `path` is a NUL-terminated C string and the flags require a
        // directory without creating one.
        unsafe { libc::open(path.as_ptr(), flags) }
    })
}

pub(crate) fn open_dir(
    dirfd: BorrowedFd<'_>,
    path: &CStr,
    resolve: Resolve,
) -> io::Result<OwnedFd> {
    open_directory(|flags| openat(dirfd, path, flags, 0, resolve))
}

fn open_directory(open: impl Fn(libc::c_int) -> libc::c_int) -> io::Result<OwnedFd> {
    let flags = libc::O_DIRECTORY | libc::O_CLOEXEC;
    match root_from_fd(open(flags | libc::O_RDONLY)) {
        // Darwin keeps search authority on an O_SEARCH descriptor, so use it
        // only when the ordinary directory open is denied.
        Err(error) if error.raw_os_error() == Some(libc::EACCES) => {
            root_from_fd(open(flags | libc::O_SEARCH))
        }
        result => result,
    }
}

pub(crate) fn open_stat_target(dirfd: BorrowedFd<'_>, path: &CStr) -> io::Result<File> {
    file_from_fd(openat(
        dirfd,
        path,
        libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
        0,
        Resolve::Beneath,
    ))
}

/// Opens a fresh description of a directory that denies search permission,
/// which `openat(fd, ".")` needs. The reopen goes through the directory's
/// current path, so it fails unless it reaches the same directory.
pub(crate) fn open_readable_dir(directory: BorrowedFd<'_>) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, fstat, getpath, open};
    let path = getpath(directory)?;
    let reopened = open(
        path.as_c_str(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let (expected, found) = (fstat(directory)?, fstat(&reopened)?);
    if (expected.st_dev, expected.st_ino) != (found.st_dev, found.st_ino) {
        return Err(io::Error::other("directory moved while it was reopened for listing"));
    }
    Ok(File::from(reopened))
}

pub(crate) fn open_file(
    dirfd: BorrowedFd<'_>,
    path: &CStr,
    flags: libc::c_int,
    mode: libc::mode_t,
    resolve: Resolve,
) -> io::Result<File> {
    file_from_fd(openat(dirfd, path, flags | libc::O_CLOEXEC | libc::O_NOCTTY, mode, resolve))
}

fn openat(
    dirfd: BorrowedFd<'_>,
    path: &CStr,
    flags: libc::c_int,
    mode: libc::mode_t,
    resolve: Resolve,
) -> libc::c_int {
    let strict = match resolve {
        Resolve::Beneath => 0,
        Resolve::NoSymlinks => O_NOFOLLOW_ANY,
    };
    // SAFETY: `path` is a NUL-terminated C string, `dirfd` remains open for
    // this call, and `mode` is only observed by the kernel with `O_CREAT`.
    unsafe {
        libc::openat(
            dirfd.as_raw_fd(),
            path.as_ptr(),
            flags | O_RESOLVE_BENEATH | strict,
            libc::c_uint::from(mode),
        )
    }
}

fn file_from_fd(fd: libc::c_int) -> io::Result<File> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a nonnegative descriptor returned by this module's opening
    // syscall is newly owned here and has not been wrapped elsewhere.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    Ok(File::from(fd))
}

fn root_from_fd(fd: libc::c_int) -> io::Result<OwnedFd> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a nonnegative descriptor returned by this module's root-open
    // syscall is newly owned here and has not been wrapped elsewhere.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}
