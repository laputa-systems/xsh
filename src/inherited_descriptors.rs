use std::collections::BTreeSet;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

static CAPTURED: AtomicBool = AtomicBool::new(false);
static INHERITED: LazyLock<Mutex<BTreeSet<i32>>> =
    LazyLock::new(|| Mutex::new(BTreeSet::new()));

pub(crate) fn mark(fd: i32) {
    if fd <= libc::STDERR_FILENO {
        return;
    }
    let mut inherited = INHERITED.lock().unwrap_or_else(|error| error.into_inner());
    inherited.insert(fd);
}

pub(crate) fn forget(fd: i32) {
    let mut inherited = INHERITED.lock().unwrap_or_else(|error| error.into_inner());
    inherited.remove(&fd);
}

pub(crate) fn snapshot() -> Vec<i32> {
    let inherited = INHERITED.lock().unwrap_or_else(|error| error.into_inner());
    inherited.iter().copied().collect()
}

pub(crate) fn capture_process_startup() -> io::Result<()> {
    if CAPTURED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let directory_fd = rustix::fs::open(
        "/dev/fd",
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::CLOEXEC
            | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::empty(),
    )
    .map_err(io::Error::from)?;
    let mut directory = rustix::fs::Dir::new(directory_fd).map_err(io::Error::from)?;
    let own_fd = directory
        .fd()
        .map_err(io::Error::from)?
        .as_raw_fd();
    let mut found = Vec::new();
    while let Some(entry) = directory.read() {
        let entry = entry.map_err(io::Error::from)?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        let Ok(fd) = name.parse::<i32>() else {
            continue;
        };
        if fd <= libc::STDERR_FILENO || fd == own_fd {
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
        // SAFETY: F_GETFD established that the descriptor is open.
        let flags = rustix::io::fcntl_getfd(unsafe { BorrowedFd::borrow_raw(fd) })
            .map_err(io::Error::from)?;
        if !flags.contains(rustix::io::FdFlags::CLOEXEC) {
            found.push(fd);
        }
    }
    let mut inherited = INHERITED.lock().unwrap_or_else(|error| error.into_inner());
    inherited.extend(found);
    Ok(())
}
