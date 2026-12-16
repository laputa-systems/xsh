use super::Targets;
use rustc_hash::FxHashSet;
use rustix::event::kqueue::{Event, EventFilter, EventFlags, VnodeEvents, kevent, kqueue};
use rustix::fs::{self, FileType, Mode, OFlags};
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;
use std::time::Duration;

pub(super) struct Queue {
    // The queue must drop before any registered descriptor.
    fd: OwnedFd,
    nodes: Vec<OwnedFd>,
    selected: Vec<Option<(i32, u64)>>,
}

impl Queue {
    pub(super) fn open(targets: &Targets) -> io::Result<Self> {
        let fd = kqueue()?;
        rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::CLOEXEC)?;
        let mut queue = Self { fd, nodes: Vec::new(), selected: Vec::new() };
        let mut pending = targets.trees.clone();
        let mut visited = FxHashSet::default();
        while let Some(dir) = pending.pop() {
            let node = queue.arm(&dir, true, false)?;
            if !visited.insert(node) {
                continue;
            }
            for entry in dir.read_dir()? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    pending.push(entry.path());
                } else if kind.is_file() {
                    queue.arm(&entry.path(), false, false)?;
                }
            }
        }
        let mut parents = FxHashSet::default();
        for path in &targets.files {
            let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            if parents.insert(parent) {
                queue.arm(parent, true, true)?;
            }
            let identity = match queue.arm(path, false, false) {
                Ok(node) => Some(node),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            queue.selected.push(identity);
        }
        Ok(queue)
    }

    fn arm(&mut self, path: &Path, directory: bool, parent: bool) -> io::Result<(i32, u64)> {
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        if directory {
            flags |= OFlags::DIRECTORY;
        }
        let file = fs::open(path, flags, Mode::empty())?;
        let metadata = fs::fstat(&file)?;
        if !directory && FileType::from_raw_mode(metadata.st_mode) != FileType::RegularFile {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let filter = EventFilter::Vnode {
            vnode: file.as_raw_fd(),
            flags: VnodeEvents::WRITE | VnodeEvents::EXTEND | VnodeEvents::ATTRIBUTES
                | VnodeEvents::DELETE | VnodeEvents::RENAME | VnodeEvents::REVOKE,
        };
        self.nodes.push(file);
        let event = Event::new(filter, EventFlags::ADD | EventFlags::CLEAR,
            std::ptr::without_provenance_mut(usize::from(parent)));
        let mut empty: [Event; 0] = [];
        // SAFETY: nodes retains the registered file until after fd is dropped.
        unsafe { kevent(&self.fd, &[event], &mut empty, Some(Duration::ZERO)) }?;
        Ok((metadata.st_dev, metadata.st_ino))
    }

    pub(super) fn changed(&mut self, targets: &Targets, wait: Duration) -> io::Result<bool> {
        let mut buffer = [MaybeUninit::<Event>::uninit()];
        // SAFETY: no new registrations and all watched files remain in nodes.
        let (events, _) = unsafe { kevent(&self.fd, &[], &mut buffer, Some(wait)) }?;
        let Some(event) = events.first() else { return Ok(false) };
        if event.flags().contains(EventFlags::ERROR) {
            return Err(io::Error::from_raw_os_error(event.data() as i32));
        }
        if !event.udata().is_null()
            && let EventFilter::Vnode { flags, .. } = event.filter()
            && !flags.intersects(VnodeEvents::DELETE | VnodeEvents::RENAME | VnodeEvents::REVOKE)
        {
            let mut changed = false;
            for (path, previous) in targets.files.iter().zip(&self.selected) {
                let current = match fs::lstat(path) {
                    Ok(meta) => Some((meta.st_dev, meta.st_ino)),
                    Err(rustix::io::Errno::NOENT) => None,
                    Err(error) => return Err(error.into()),
                };
                changed |= *previous != current;
            }
            if !changed {
                return Ok(false);
            }
        }
        *self = Self::open(targets)?;
        Ok(true)
    }
}
