use std::collections::BTreeMap;
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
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
    let cloexec = rustix::io::FdFlags::from_bits_retain(flags as u32)
        .contains(rustix::io::FdFlags::CLOEXEC);
    Ok(Some((identity(borrowed)?, cloexec)))
}

fn identity(fd: BorrowedFd<'_>) -> io::Result<DescriptorIdentity> {
    let stat = rustix::fs::fstat(fd)?;
    Ok(DescriptorIdentity {
        device: stat.st_dev as u64,
        inode: stat.st_ino as u64,
        kind: (stat.st_mode as u32) & (libc::S_IFMT as u32),
        generation: stat.st_gen,
    })
}

struct Entry {
    identity: DescriptorIdentity,
    source: OwnedFd,
}

struct Registry {
    captured: bool,
    fds: BTreeMap<i32, Entry>,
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

pub(crate) struct Replacement {
    registry: MutexGuard<'static, Registry>,
    target: i32,
    entry: Option<Entry>,
}

impl Replacement {
    pub(crate) fn commit(mut self) {
        if let Some(entry) = self.entry {
            self.registry.fds.insert(self.target, entry);
        }
    }
}

impl Snapshot {
    pub(crate) fn prepare(self, source: BorrowedFd<'_>, target: i32) -> io::Result<Replacement> {
        let mut registry = self.registry;
        for entry in registry.fds.values_mut() {
            if entry.source.as_raw_fd() == source.as_raw_fd() {
                return Err(io::Error::from_raw_os_error(libc::EBADF));
            }
            if entry.source.as_raw_fd() == target {
                entry.source = rustix::io::fcntl_dupfd_cloexec(&entry.source, 3)?;
            }
        }
        let entry = if target > libc::STDERR_FILENO {
            let mut saved = rustix::io::fcntl_dupfd_cloexec(source, 3)?;
            if saved.as_raw_fd() == target {
                saved = rustix::io::fcntl_dupfd_cloexec(source, 3)?;
            }
            Some(Entry { identity: identity(saved.as_fd())?, source: saved })
        } else {
            None
        };
        Ok(Replacement { registry, target, entry })
    }
}

#[cfg(test)]
pub(crate) fn mark(owner: &impl AsFd) {
    let source = owner.as_fd();
    snapshot().unwrap().prepare(source, source.as_raw_fd()).unwrap().commit();
}

pub(crate) fn forget(fd: i32) {
    registry().fds.remove(&fd);
}

pub(crate) fn forget_and_close(fd: i32, close: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let mut registry = registry();
    if registry.fds.values().any(|entry| entry.source.as_raw_fd() == fd) {
        return Err(io::Error::from_raw_os_error(libc::EBADF));
    }
    registry.fds.remove(&fd);
    close()
}

pub(crate) struct Snapshot {
    registry: MutexGuard<'static, Registry>,
}

impl Snapshot {
    pub(crate) fn fds(&mut self) -> Vec<(BorrowedFd<'_>, i32)> {
        let registry = &mut *self.registry;
        registry.fds.retain(|&fd, entry| {
            matches!(
                live_descriptor(fd),
                Ok(Some((current, false))) if current == entry.identity
            )
        });
        registry.fds.iter().map(|(&fd, entry)| (entry.source.as_fd(), fd)).collect()
    }
}

fn capture_registry(
    registry: &mut Registry,
    scan: impl FnOnce() -> io::Result<Vec<(i32, Entry)>>,
) -> io::Result<()> {
    if registry.captured {
        return Ok(());
    }
    let found = scan()?;
    for (fd, entry) in found {
        registry.fds.entry(fd).or_insert(entry);
    }
    registry.captured = true;
    Ok(())
}

pub(crate) fn snapshot() -> io::Result<Snapshot> {
    let mut registry = registry();
    capture_registry(&mut registry, scan_inherited_descriptors)?;
    Ok(Snapshot { registry })
}

fn scan_inherited_descriptors() -> io::Result<Vec<(i32, Entry)>> {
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
            // SAFETY: startup descriptors remain open during the initial scan.
            let inherited = unsafe { BorrowedFd::borrow_raw(fd) };
            let source = rustix::io::fcntl_dupfd_cloexec(inherited, 3)?;
            found.push((fd, Entry { identity, source }));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, DescriptorIdentity, Entry, Registry, capture_registry};
    use std::io;

    fn identity(inode: u64) -> DescriptorIdentity {
        DescriptorIdentity { device: 1, inode, kind: 0, generation: 0 }
    }

    fn entry(inode: u64) -> Entry {
        Entry { identity: identity(inode), source: std::fs::File::open("/dev/null").unwrap().into() }
    }

    #[test]
    fn private_source_survives_target_collision_and_releases_on_notify_close() {
        use crate::source::{SourceId, Span};
        use std::io::Read;
        use std::os::fd::{AsFd, AsRawFd, IntoRawFd};
        use std::os::unix::net::UnixStream;

        let (mut reader, writer) = UnixStream::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        rustix::io::fcntl_setfd(&writer, rustix::io::FdFlags::empty()).unwrap();
        super::mark(&writer);
        let raw = writer.as_raw_fd();
        let private = super::registry().fds[&raw].source.as_raw_fd();
        let span = Span::new(SourceId::new(0), 0, 0);
        assert!(crate::modules::unix::notify_close_native(private.into(), span).is_err());
        let replacement = super::snapshot().unwrap().prepare(reader.as_fd(), private).unwrap();
        let moved = &replacement.registry.fds[&raw].source;
        assert_ne!(moved.as_raw_fd(), private);
        rustix::io::write(moved, b"x").unwrap();
        drop(replacement);
        crate::modules::unix::notify_close_native(writer.into_raw_fd().into(), span).unwrap();
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"x");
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
            Ok(vec![(9, entry(90))])
        }).unwrap();
        assert!(registry.captured);
        assert_eq!(registry.fds.len(), 1);
        assert_eq!(registry.fds[&9].identity, identity(90));

        capture_registry(&mut registry, || {
            scans += 1;
            Ok(vec![(10, entry(100))])
        }).unwrap();
        assert_eq!(scans, 1);
        assert_eq!(registry.fds.len(), 1);
        assert_eq!(registry.fds[&9].identity, identity(90));
    }
}
