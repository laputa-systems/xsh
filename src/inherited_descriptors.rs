use std::collections::BTreeMap;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DescriptorIdentity {
    device: u64,
    inode: u64,
    kind: u32,
    generation: u32,
}

fn live_descriptor(fd: i32) -> io::Result<Option<(DescriptorIdentity, bool)>> {
    if fd <= libc::STDERR_FILENO {
        return Ok(None);
    }
    // SAFETY: F_GETFD reads descriptor flags without dereferencing pointers.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    if flags < 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EBADF) {
            return Ok(None);
        }
        return Err(error);
    }
    // SAFETY: F_GETFD established that the descriptor is open.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    let stat = rustix::fs::fstat(borrowed).map_err(io::Error::from)?;
    let identity = DescriptorIdentity {
        device: stat.st_dev as u64,
        inode: stat.st_ino as u64,
        kind: (stat.st_mode as u32) & (libc::S_IFMT as u32),
        generation: stat.st_gen,
    };
    let cloexec = rustix::io::FdFlags::from_bits_retain(flags as u32)
        .contains(rustix::io::FdFlags::CLOEXEC);
    Ok(Some((identity, cloexec)))
}

struct Registry {
    captured: bool,
    fds: BTreeMap<i32, DescriptorIdentity>,
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    captured: false,
    fds: BTreeMap::new(),
});

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|error| error.into_inner())
}

extern "C" fn capture_startup_descriptors() {
    let _ = snapshot();
}

#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static CAPTURE_STARTUP_DESCRIPTORS: extern "C" fn() = capture_startup_descriptors;

pub(crate) fn mark(fd: i32) {
    if fd <= libc::STDERR_FILENO {
        return;
    }
    let mut registry = registry();
    match live_descriptor(fd) {
        Ok(Some((identity, _))) => {
            registry.fds.insert(fd, identity);
        }
        _ => {
            registry.fds.remove(&fd);
        }
    }
}

#[cfg(test)]
pub(crate) fn forget(fd: i32) {
    registry().fds.remove(&fd);
}

pub(crate) fn forget_and_close(fd: i32, close: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let mut registry = registry();
    registry.fds.remove(&fd);
    close()
}

pub(crate) struct Snapshot {
    registry: MutexGuard<'static, Registry>,
}

impl Snapshot {
    pub(crate) fn fds(&mut self) -> Vec<i32> {
        let registry = &mut *self.registry;
        registry.fds.retain(|&fd, identity| {
            matches!(
                live_descriptor(fd),
                Ok(Some((current, false))) if current == *identity
            )
        });
        registry.fds.keys().copied().collect()
    }
}

fn capture_registry(
    registry: &mut Registry,
    scan: impl FnOnce() -> io::Result<Vec<(i32, DescriptorIdentity)>>,
) -> io::Result<()> {
    if registry.captured {
        return Ok(());
    }
    let found = scan()?;
    for (fd, identity) in found {
        registry.fds.insert(fd, identity);
    }
    registry.captured = true;
    Ok(())
}

pub(crate) fn snapshot() -> io::Result<Snapshot> {
    let mut registry = registry();
    capture_registry(&mut registry, scan_inherited_descriptors)?;
    Ok(Snapshot { registry })
}

fn scan_inherited_descriptors() -> io::Result<Vec<(i32, DescriptorIdentity)>> {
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
        if let Some((identity, false)) = live_descriptor(fd)? {
            found.push((fd, identity));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, DescriptorIdentity, Registry, capture_registry};
    use std::io;

    fn identity(inode: u64) -> DescriptorIdentity {
        DescriptorIdentity { device: 1, inode, kind: 0, generation: 0 }
    }

    #[test]
    fn failed_capture_does_not_retire_the_scan() {
        let mut registry = Registry { captured: false, fds: BTreeMap::new() };
        assert!(capture_registry(&mut registry, || {
            Err(io::Error::from_raw_os_error(libc::EIO))
        }).is_err());
        assert!(!registry.captured);
        assert!(registry.fds.is_empty());

        let mut scans = 0;
        capture_registry(&mut registry, || {
            scans += 1;
            Ok(vec![(9, identity(90))])
        }).unwrap();
        assert!(registry.captured);
        assert_eq!(registry.fds, BTreeMap::from([(9, identity(90))]));

        capture_registry(&mut registry, || {
            scans += 1;
            Ok(vec![(10, identity(100))])
        }).unwrap();
        assert_eq!(scans, 1);
        assert_eq!(registry.fds, BTreeMap::from([(9, identity(90))]));
    }
}
