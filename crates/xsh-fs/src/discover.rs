//! Pruned discovery: names and kinds only, in parallel, without an index.

use crate::scan::fsutil::{open_child_directory, open_directory};
use crate::scan::names::{Listing, for_each_name};
use rustix::fs::{AtFlags, Dev, FileType};
use rustix::io::Errno;
use std::collections::VecDeque;
use std::ffi::{CStr, OsString};
use std::{fmt, io};
use std::num::NonZeroUsize;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};


/// What to do with one entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// Report the entry and do not look inside it.
    Report,
    /// Look inside when the entry is a directory.
    Enter,
    Skip,
}

/// One entry below the root, named before anything else about it is read.
pub struct Candidate<'a> {
    directory: &'a Directory,
    pub name: &'a [u8],
    pub kind: FileType,
}

impl fmt::Debug for Candidate<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Candidate")
            .field("name", &String::from_utf8_lossy(self.name))
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Candidate<'_> {
    /// Whether the entry is directly inside the root.
    pub fn is_top_level(&self) -> bool {
        self.directory.parent.is_none()
    }
}

/// A reported entry, with its path relative to the root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub kind: FileType,
}

/// A directory that could not be read, or an entry whose kind could not be, with its path relative to
/// the root.
#[derive(Debug)]
pub struct Unread {
    pub path: PathBuf,
    pub error: io::Error,
}

/// The work a discovery did. Failed directories are listed, not fatal.
#[derive(Debug, Default)]
pub struct Summary {
    pub entries: usize,
    pub directories: usize,
    pub unread: Vec<Unread>,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Each worker holds up to 34 open directories.
    pub workers: NonZeroUsize,
    pub one_file_system: bool,
}

struct Directory {
    parent: Option<Arc<Directory>>,
    name: Box<CStr>,
}

impl Directory {
    fn path_to(&self, name: &[u8]) -> PathBuf {
        let mut names = vec![name];
        let mut next = Some(self);
        while let Some(directory) = next {
            if directory.parent.is_some() {
                names.push(directory.name.to_bytes());
            }
            next = directory.parent.as_deref();
        }
        names.reverse();
        PathBuf::from(OsString::from_vec(names.join(&b'/')))
    }
}

struct Task {
    parent: Arc<Directory>,
    name: Box<CStr>,
}

struct Shared {
    tasks: Vec<Task>,
    idle: usize,
    summary: Summary,
    worker_panicked: bool,
}

struct Walk<J, R, C> {
    judge: J,
    report: R,
    options: Options,
    device: Dev,
    cancelled: C,
    shared: Mutex<Shared>,
    wake: Condvar,
    waiting: AtomicUsize,
    top: OwnedFd,
}

/// Lists everything below `root` that `judge` enters and calls `report` for each match.
///
/// Symbolic links are never followed below the root. `judge` and `report` run on several threads, in
/// no particular order. With `one_file_system`, directories on another device are not entered; a bind
/// mount of the root's own filesystem is.
///
/// # Errors
///
/// Returns an error when the root cannot be read, or `Interrupted` once `cancelled` returns true.
pub fn discover(
    root: &Path,
    options: Options,
    cancelled: impl Fn() -> bool + Sync,
    judge: impl Fn(&Candidate<'_>) -> Verdict + Sync,
    report: impl Fn(Found) + Sync,
) -> io::Result<Summary> {
    let top = open_directory(root)?;
    let device = device_of(&top)?;
    let walk = Walk {
        judge,
        report,
        options,
        device,
        cancelled,
        shared: Mutex::new(Shared { tasks: Vec::new(), idle: 0, summary: Summary::default(), worker_panicked: false }),
        wake: Condvar::new(),
        waiting: AtomicUsize::new(0),
        top,
    };
    let mut worker = Worker::new();
    walk.list(&Arc::new(Directory { parent: None, name: c"".into() }), walk.top.as_fd(), &mut worker)?;
    walk.lock().tasks = worker.tasks;
    walk.lock().summary = worker.summary;
    std::thread::scope(|scope| {
        for _ in 0..options.workers.get() {
            scope.spawn(|| walk.work());
        }
    });
    if (walk.cancelled)() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(walk.shared.into_inner().expect("a worker's panic already ended the search").summary)
}

/// Four workers then stay well inside macOS's default limit of 256 descriptors.
const MOST_OPEN: usize = 32;

struct Worker {
    listing: Listing,
    tasks: Vec<Task>,
    summary: Summary,
    /// The deepest directories on the path to the one visited last.
    open: VecDeque<(Arc<Directory>, OwnedFd)>,
}

impl Worker {
    fn new() -> Self {
        Self { listing: Listing::new(), tasks: Vec::new(), summary: Summary::default(), open: VecDeque::new() }
    }

    fn keep_open(&mut self, directory: Arc<Directory>, descriptor: OwnedFd) {
        if self.open.len() == MOST_OPEN {
            self.open.pop_front();
        }
        self.open.push_back((directory, descriptor));
    }

    fn open_child(&mut self, top: &OwnedFd, parent: &Arc<Directory>, name: &CStr) -> io::Result<OwnedFd> {
        let mut closed = Vec::new();
        let mut nearest = parent;
        while let Some(above) = &nearest.parent {
            if let Some(position) = self.open.iter().rposition(|(directory, _)| Arc::ptr_eq(directory, nearest)) {
                self.open.truncate(position + 1);
                break;
            }
            closed.push(nearest);
            nearest = above;
        }
        if nearest.parent.is_none() {
            self.open.clear();
        }
        for directory in closed.into_iter().rev() {
            let descriptor = open_child_directory(self.deepest(top), &*directory.name)?;
            self.keep_open(Arc::clone(directory), descriptor);
        }
        open_child_directory(self.deepest(top), name)
    }

    fn deepest<'a>(&'a self, top: &'a OwnedFd) -> BorrowedFd<'a> {
        self.open.back().map_or(top, |(_, descriptor)| descriptor).as_fd()
    }
}

impl<J, R, C> Walk<J, R, C>
where
    J: Fn(&Candidate<'_>) -> Verdict + Sync,
    R: Fn(Found) + Sync,
    C: Fn() -> bool + Sync,
{
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().expect("no code that can panic runs under this lock")
    }

    fn work(&self) {
        let _release = ReleaseOthersOnPanic(self);
        let mut worker = Worker::new();
        while let Some(task) = worker.tasks.pop().or_else(|| self.next_task(&mut worker.tasks)) {
            if (self.cancelled)() {
                worker.tasks.clear();
                self.lock().tasks.clear();
                continue;
            }
            self.visit(task, &mut worker);
            if worker.tasks.len() > 1 && self.waiting.load(Ordering::Relaxed) > 0 {
                let oldest_half = worker.tasks.len() / 2;
                self.lock().tasks.extend(worker.tasks.drain(..oldest_half));
                self.wake.notify_all();
            }
        }
        let summary = &mut self.lock().summary;
        summary.entries += worker.summary.entries;
        summary.directories += worker.summary.directories;
        summary.unread.append(&mut worker.summary.unread);
    }

    fn next_task(&self, tasks: &mut Vec<Task>) -> Option<Task> {
        const TAKEN_TOGETHER: usize = 8;
        let mut shared = self.lock();
        shared.idle += 1;
        loop {
            if shared.worker_panicked {
                self.wake.notify_all();
                return None;
            }
            if !shared.tasks.is_empty() {
                shared.idle -= 1;
                let first = shared.tasks.len().saturating_sub(TAKEN_TOGETHER);
                tasks.extend(shared.tasks.drain(first..));
                return tasks.pop();
            }
            if shared.idle == self.options.workers.get() {
                self.wake.notify_all();
                return None;
            }
            self.waiting.fetch_add(1, Ordering::Relaxed);
            shared = self.wake.wait(shared).expect("no code that can panic runs under this lock");
            self.waiting.fetch_sub(1, Ordering::Relaxed);
        }
    }

    fn visit(&self, task: Task, worker: &mut Worker) {
        let Task { parent, name } = task;
        let opened = worker.open_child(&self.top, &parent, &name).and_then(|descriptor| {
            let elsewhere = self.options.one_file_system && device_of(&descriptor)? != self.device;
            Ok((!elsewhere).then_some(descriptor))
        });
        match opened {
            Ok(None) => {}
            Ok(Some(descriptor)) => {
                let directory = Arc::new(Directory { parent: Some(parent), name });
                let listed = self.list(&directory, descriptor.as_fd(), worker);
                let has_children_to_visit = Arc::strong_count(&directory) > 1;
                if has_children_to_visit {
                    worker.keep_open(Arc::clone(&directory), descriptor);
                }
                if let Err(error) = listed {
                    let path = directory.path_to(b"");
                    worker.summary.unread.push(Unread { path: path.components().collect(), error });
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => worker.summary.unread.push(Unread { path: parent.path_to(name.to_bytes()), error }),
        }
    }

    fn list(&self, directory: &Arc<Directory>, descriptor: BorrowedFd<'_>, worker: &mut Worker) -> io::Result<()> {
        let Worker { listing, tasks, summary, .. } = worker;
        summary.directories += 1;
        for_each_name(descriptor, listing, |name, kind| {
            summary.entries += 1;
            let kind = if kind == FileType::Unknown {
                match rustix::fs::statat(descriptor, name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                    Err(Errno::NOENT) => return,
                    Err(error) => {
                        let path = directory.path_to(name.to_bytes());
                        summary.unread.push(Unread { path, error: error.into() });
                        return;
                    }
                }
            } else {
                kind
            };
            match (self.judge)(&Candidate { directory, name: name.to_bytes(), kind }) {
                Verdict::Report => (self.report)(Found { path: directory.path_to(name.to_bytes()), kind }),
                Verdict::Enter if kind == FileType::Directory => {
                    tasks.push(Task { parent: Arc::clone(directory), name: name.into() });
                }
                Verdict::Enter | Verdict::Skip => {}
            }
        })
    }
}

fn device_of(descriptor: &OwnedFd) -> io::Result<Dev> {
    Ok(rustix::fs::fstat(descriptor)?.st_dev)
}

/// A worker that panics never becomes idle, so the others would wait for it forever.
struct ReleaseOthersOnPanic<'a, J, R, C>(&'a Walk<J, R, C>);

impl<J, R, C> Drop for ReleaseOthersOnPanic<'_, J, R, C> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Ok(mut shared) = self.0.shared.lock() {
                shared.worker_panicked = true;
            }
            self.0.wake.notify_all();
        }
    }
}
