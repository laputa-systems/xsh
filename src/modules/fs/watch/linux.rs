use super::Targets;
use rustc_hash::{FxHashMap, FxHashSet};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, Reader, WatchFlags};
use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

enum Interest {
    Tree,
    Names(FxHashSet<OsString>),
}

pub(super) struct Queue {
    fd: OwnedFd,
    directories: FxHashMap<i32, Interest>,
}

impl Queue {
    pub(super) fn open(targets: &Targets) -> io::Result<Self> {
        let mut queue = Self {
            fd: inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?,
            directories: FxHashMap::default(),
        };
        queue.refresh(targets)?;
        Ok(queue)
    }

    fn arm(&self, dir: &Path) -> io::Result<i32> {
        Ok(inotify::add_watch(&self.fd, dir,
            WatchFlags::ONLYDIR | WatchFlags::DONT_FOLLOW | WatchFlags::CREATE
            | WatchFlags::DELETE | WatchFlags::DELETE_SELF | WatchFlags::MOVE
            | WatchFlags::MOVE_SELF | WatchFlags::MODIFY | WatchFlags::ATTRIB
        )?)
    }

    fn refresh(&mut self, targets: &Targets) -> io::Result<()> {
        let mut next = FxHashMap::default();
        let mut pending = targets.trees.clone();
        while let Some(dir) = pending.pop() {
            let wd = self.arm(&dir)?;
            if next.insert(wd, Interest::Tree).is_some() {
                continue;
            }
            for entry in dir.read_dir()? {
                let entry = entry?;
                if entry.file_type()?.is_dir() {
                    pending.push(entry.path());
                }
            }
        }
        for file in &targets.files {
            let name = file.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            let wd = self.arm(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            if let Interest::Names(names) = next.entry(wd)
                .or_insert_with(|| Interest::Names(FxHashSet::default())) {
                names.insert(name.to_owned());
            }
        }
        for &wd in self.directories.keys() {
            if !next.contains_key(&wd) {
                match inotify::remove_watch(&self.fd, wd) {
                    Ok(()) | Err(rustix::io::Errno::INVAL) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.directories = next;
        Ok(())
    }

    pub(super) fn changed(&mut self, targets: &Targets, wait: Duration) -> io::Result<bool> {
        let mut fds = [PollFd::new(&self.fd, PollFlags::IN)];
        let timeout = rustix::event::Timespec::try_from(wait).expect("bounded wait");
        if poll(&mut fds, Some(&timeout))? == 0 {
            return Ok(false);
        }
        let mut buffer = [MaybeUninit::uninit(); 8192];
        let mut reader = Reader::new(&self.fd, &mut buffer);
        let mut changed = false;
        let mut refresh = false;
        loop {
            let event = reader.next()?;
            let flags = event.events();
            if flags.contains(ReadFlags::QUEUE_OVERFLOW) {
                return Err(io::Error::other("inotify queue overflow; rescan all targets"));
            }
            if let Some(interest) = self.directories.get(&event.wd()) {
                let lost = flags.intersects(ReadFlags::DELETE_SELF | ReadFlags::MOVE_SELF
                    | ReadFlags::IGNORED | ReadFlags::UNMOUNT);
                refresh |= lost || (flags.contains(ReadFlags::ISDIR)
                    && flags.intersects(ReadFlags::CREATE | ReadFlags::DELETE
                        | ReadFlags::MOVED_FROM | ReadFlags::MOVED_TO));
                changed |= lost || match interest {
                    Interest::Tree => true,
                    Interest::Names(names) => event.file_name().is_some_and(|name| {
                        names.contains(std::ffi::OsStr::from_bytes(name.to_bytes()))
                    }),
                };
            }
            if reader.is_buffer_empty() {
                break;
            }
        }
        if refresh {
            self.refresh(targets)?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
#[test]
fn watch_reports_kernel_queue_overflow() {
    let limit: usize = std::fs::read_to_string("/proc/sys/fs/inotify/max_queued_events")
        .unwrap().trim().parse().unwrap();
    if limit > 65536 {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let targets = Targets { trees: vec![root.path().to_owned()], files: vec![] };
    let mut queue = Queue::open(&targets).unwrap();
    let path = root.path().join("churn");
    for _ in 0..=limit / 2 {
        std::fs::File::create(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
    }
    loop {
        match queue.changed(&targets, Duration::ZERO) {
            Ok(true) => continue,
            Ok(false) => panic!("queue drained without reporting overflow"),
            Err(error) => {
                assert!(error.to_string().contains("queue overflow"), "{error}");
                break;
            }
        }
    }
}
