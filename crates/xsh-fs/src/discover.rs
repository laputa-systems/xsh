//! Pruned discovery: names and kinds only, in parallel, without an index.

use crate::identity::stat_at;
use crate::pool::Pool;
use crate::scan::fsutil::{open_child_directory, open_directory};
use crate::scan::names::{Listing, for_each_name};
use rustix::fs::{Dev, FileType, Stat};
use rustix::io::Errno;
use std::collections::VecDeque;
use std::ffi::{CStr, OsString};
use std::{fmt, io};
use std::num::NonZeroUsize;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
    descriptor: BorrowedFd<'a>,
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

    /// Reads the entry's metadata, or a symbolic link's own.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry is gone or cannot be read.
    pub fn stat(&self) -> io::Result<Stat> {
        Ok(stat_at(self.descriptor, self.name)?)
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
    /// Entries that were listed and gone before they could be read.
    pub vanished: usize,
    pub unread: Vec<Unread>,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Each worker holds up to 10 open directories. Fewer run when the system refuses a thread.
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

struct Walk<J, R, C> {
    judge: J,
    report: R,
    options: Options,
    device: Dev,
    cancelled: C,
    pool: Pool<Task>,
    summary: Mutex<Summary>,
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
    discover_in(open_directory(root)?, options, cancelled, judge, report)
}

/// As `discover`, below the directory open as `top`.
pub(crate) fn discover_in(
    top: OwnedFd,
    options: Options,
    cancelled: impl Fn() -> bool + Sync,
    judge: impl Fn(&Candidate<'_>) -> Verdict + Sync,
    report: impl Fn(Found) + Sync,
) -> io::Result<Summary> {
    let device = device_of(&top)?;
    let walk = Walk {
        judge,
        report,
        options,
        device,
        cancelled,
        pool: Pool::new(),
        summary: Mutex::default(),
        top,
    };
    let mut worker = Worker::new();
    walk.list(&Arc::new(Directory { parent: None, name: c"".into() }), walk.top.as_fd(), &mut worker)?;
    std::thread::scope(|scope| {
        for _ in 1..options.workers.get() {
            walk.pool.start_helper(scope, || walk.work(Worker::new()));
        }
        walk.work(worker);
    });
    if (walk.cancelled)() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(walk.summary.into_inner().expect("a worker's panic already ended the search"))
}

/// Several walks at once then stay inside macOS's default limit of 256 descriptors. A worker reopens the
/// other ancestors when it needs them.
const MOST_OPEN: usize = 8;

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
    fn work(&self, mut worker: Worker) {
        let _others = self.pool.close_on_panic();
        while let Some(task) = self.pool.next(&mut worker.tasks) {
            if (self.cancelled)() {
                self.pool.close();
                break;
            }
            self.visit(task, &mut worker);
            self.pool.share(&mut worker.tasks);
        }
        let mut summary = self.summary.lock().expect("no code that can panic runs under this lock");
        summary.entries += worker.summary.entries;
        summary.directories += worker.summary.directories;
        summary.vanished += worker.summary.vanished;
        summary.unread.append(&mut worker.summary.unread);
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
            Err(error) if error.kind() == io::ErrorKind::NotFound => worker.summary.vanished += 1,
            Err(error) => worker.summary.unread.push(Unread { path: parent.path_to(name.to_bytes()), error }),
        }
    }

    fn list(&self, directory: &Arc<Directory>, descriptor: BorrowedFd<'_>, worker: &mut Worker) -> io::Result<()> {
        let Worker { listing, tasks, summary, .. } = worker;
        summary.directories += 1;
        for_each_name(descriptor, listing, |name, kind, _| {
            summary.entries += 1;
            let kind = if kind == FileType::Unknown {
                match stat_at(descriptor, name) {
                    Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                    Err(Errno::NOENT) => {
                        summary.vanished += 1;
                        return;
                    }
                    Err(error) => {
                        let path = directory.path_to(name.to_bytes());
                        summary.unread.push(Unread { path, error: error.into() });
                        return;
                    }
                }
            } else {
                kind
            };
            match (self.judge)(&Candidate { directory, descriptor, name: name.to_bytes(), kind }) {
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
