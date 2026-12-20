//! Parallel removal of a directory tree, without an index.

use crate::pool::Pool;
use crate::scan::names::{Listing, for_each_name};
use crate::identity::{DIRECTORY_FLAGS, retry, retry_errno};
use rustix::fs::{AtFlags, FileType, Mode, RawMode, Stat};
use rustix::io::Errno;
use std::collections::VecDeque;
use std::ffi::CStr;
use std::io;
use std::ops::Range;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// More workers mostly add contention inside the kernel.
const WORKERS: usize = 2;
/// Removals before a second thread is worth starting.
const ENTRIES_ALONE: usize = 256;
const NAMES_PER_TASK: usize = 512;
/// Names held before a listing pauses to unlink them, which bounds the memory for a huge directory.
const MOST_NAMES: usize = 1 << 18;
/// Ancestors that a worker keeps open. It reopens the others through `..`.
const MOST_OPEN: usize = 32;

/// Removes the directory at `path` and everything below it.
///
/// Symbolic links are removed, never followed. The depth of the tree is not limited by the stack, by
/// open descriptors or by `PATH_MAX`. Nothing is synchronized to disk, as with `rm`.
///
/// # Errors
///
/// Returns the first error and starts no more work, leaving whatever was not removed yet. A directory
/// that moves while the walk is inside it is an error, but may lose its entries first.
pub fn remove_tree(path: &Path) -> io::Result<()> {
    let root = retry(|| rustix::fs::open(path, DIRECTORY_FLAGS, Mode::empty()))?;
    empty_directory(root, Access::AsFound)?;
    std::fs::remove_dir(path)
}

/// What to do about a directory inside the tree that its owner cannot list or empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    AsFound,
    /// Give the owner read, write and search permission first.
    GrantOwner,
}

/// Removes everything below the directory open as `root`, as `remove_tree` does, but not the
/// directory itself.
///
/// # Errors
///
/// As for `remove_tree`.
pub fn empty_directory(root: OwnedFd, access: Access) -> io::Result<()> {
    let top = Arc::new(Directory {
        parent: None,
        name: c"".into(),
        identity: Identity::of(&rustix::fs::fstat(&root)?),
        unfinished: AtomicUsize::new(0),
    });
    let walk = Walk { top: root, access, pool: Pool::new(), failure: Mutex::new(None) };
    let mut worker = Worker::new();
    worker.open.push_back((Arc::clone(&top), walk.top.try_clone()?));
    walk.empty(&top, &mut worker)?;
    std::thread::scope(|scope| {
        let mut helpers = 1..WORKERS;
        walk.work(worker, |worker| {
            if worker.removed >= ENTRIES_ALONE && worker.tasks.len() > 1 && helpers.next().is_some() {
                walk.pool.start_helper(scope, || walk.work(Worker::new(), |_| {}));
            }
        });
    });
    walk.failure.into_inner().expect("a worker's panic already ended the removal").map_or(Ok(()), Err)
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Identity {
    device: rustix::fs::Dev,
    inode: u64,
}

impl Identity {
    fn of(stat: &Stat) -> Self {
        Self { device: stat.st_dev, inode: stat.st_ino }
    }
}

struct Directory {
    parent: Option<Arc<Directory>>,
    name: Box<CStr>,
    identity: Identity,
    /// Tasks left in this directory, each counting until everything below it is gone.
    unfinished: AtomicUsize,
}

impl Drop for Directory {
    // The default would recurse once per level.
    fn drop(&mut self) {
        let mut next = self.parent.take();
        while let Some(directory) = next {
            next = Arc::into_inner(directory).and_then(|mut directory| directory.parent.take());
        }
    }
}

/// The names in one directory that are not directories, in inode order.
struct Names {
    bytes: Vec<u8>,
    order: Vec<(u64, u32)>,
}

impl Names {
    fn get(&self, index: usize) -> &CStr {
        CStr::from_bytes_until_nul(&self.bytes[self.order[index].1 as usize..]).expect("each name was stored with its NUL")
    }
}

enum Work {
    Enter(Box<CStr>),
    Unlink(Arc<Names>, Range<usize>),
}

struct Task {
    directory: Arc<Directory>,
    work: Work,
}

struct Walk {
    top: OwnedFd,
    access: Access,
    pool: Pool<Task>,
    failure: Mutex<Option<io::Error>>,
}

struct Worker {
    listing: Listing,
    tasks: Vec<Task>,
    removed: usize,
    /// The directory being worked in, below the nearest of its ancestors.
    open: VecDeque<(Arc<Directory>, OwnedFd)>,
}

impl Worker {
    fn new() -> Self {
        Self { listing: Listing::new(), tasks: Vec::new(), removed: 0, open: VecDeque::new() }
    }

    fn keep_open(&mut self, directory: Arc<Directory>, descriptor: OwnedFd) {
        if self.open.len() == MOST_OPEN {
            self.open.pop_front();
        }
        self.open.push_back((directory, descriptor));
    }

    fn current(&self) -> BorrowedFd<'_> {
        self.open.back().expect("a worker is inside a directory").1.as_fd()
    }

    fn is_in(&self, directory: &Arc<Directory>) -> bool {
        self.open.back().is_some_and(|(current, _)| Arc::ptr_eq(current, directory))
    }
}

impl Walk {
    fn work(&self, mut worker: Worker, mut after_each: impl FnMut(&Worker)) {
        let _others = self.pool.close_on_panic();
        while let Some(task) = self.pool.next(&mut worker.tasks) {
            if let Err(error) = self.perform(task, &mut worker) {
                self.failure.lock().expect("no code that can panic runs under this lock").get_or_insert(error);
                self.pool.close();
            }
            if self.pool.is_closed() {
                return;
            }
            after_each(&worker);
            self.pool.share(&mut worker.tasks);
        }
    }

    fn perform(&self, task: Task, worker: &mut Worker) -> io::Result<()> {
        let Task { directory, work } = task;
        self.go_to(&directory, worker)?;
        match work {
            Work::Unlink(names, range) => {
                let directories = unlink_all(worker.current(), &names, range)?;
                directory.unfinished.fetch_add(directories.len(), Ordering::Relaxed);
                worker.tasks.extend(directories.into_iter().map(|name| Task {
                    directory: Arc::clone(&directory),
                    work: Work::Enter(name),
                }));
                finish_task(&directory, worker)
            }
            Work::Enter(name) => {
                let (descriptor, identity) = enter(worker.current(), &name, self.access)?;
                let entered =
                    Arc::new(Directory { parent: Some(directory), name, identity, unfinished: AtomicUsize::new(0) });
                worker.keep_open(Arc::clone(&entered), descriptor);
                self.empty(&entered, worker)
            }
        }
    }

    /// Removes what is directly inside `directory`, which is the worker's current one, or leaves tasks
    /// for it.
    fn empty(&self, directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
        let mut names = Names { bytes: Vec::new(), order: Vec::new() };
        let mut directories = Vec::new();
        let current = worker.open.back().expect("a worker is inside a directory").1.as_fd();
        let mut removed = 0;
        let mut failure = None;
        for_each_name(current, &mut worker.listing, |name, kind, inode| {
            if failure.is_some() {
                return;
            }
            if kind == FileType::Directory {
                directories.push(name.into());
                return;
            }
            let start = u32::try_from(names.bytes.len()).expect("MOST_NAMES names are shorter than 4 GiB");
            names.order.push((inode, start));
            names.bytes.extend_from_slice(name.to_bytes_with_nul());
            if names.order.len() == MOST_NAMES {
                names.order.sort_unstable();
                match unlink_all(current, &names, 0..MOST_NAMES) {
                    Ok(mut found) => directories.append(&mut found),
                    Err(error) => failure = Some(error),
                }
                removed += MOST_NAMES;
                names.order.clear();
                names.bytes.clear();
            }
        })?;
        if let Some(error) = failure {
            return Err(error);
        }
        names.order.sort_unstable();
        let count = names.order.len();
        worker.removed += removed + count + directories.len();
        let mut chunks = Vec::new();
        if count <= NAMES_PER_TASK {
            directories.append(&mut unlink_all(current, &names, 0..count)?);
        } else {
            let names = Arc::new(names);
            chunks.extend((0..count).step_by(NAMES_PER_TASK).map(|start| {
                Work::Unlink(Arc::clone(&names), start..count.min(start + NAMES_PER_TASK))
            }));
        }
        let tasks = directories.into_iter().map(Work::Enter).chain(chunks);
        let before = worker.tasks.len();
        worker.tasks.extend(tasks.map(|work| Task { directory: Arc::clone(directory), work }));
        match worker.tasks.len() - before {
            0 => leave(directory, worker),
            added => {
                directory.unfinished.store(added, Ordering::Relaxed);
                Ok(())
            }
        }
    }

    /// Makes `directory` the worker's current one. Only a task from another worker, or the first one
    /// after such a task, is anywhere else.
    fn go_to(&self, directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
        if worker.is_in(directory) {
            return Ok(());
        }
        worker.open.clear();
        let mut path = Vec::new();
        let mut next = directory;
        while let Some(parent) = &next.parent {
            path.push(next);
            next = parent;
        }
        worker.keep_open(Arc::clone(next), self.top.try_clone()?);
        for below in path.into_iter().rev() {
            let descriptor = reopen(worker.current(), &below.name, below)?;
            worker.keep_open(Arc::clone(below), descriptor);
        }
        Ok(())
    }
}

fn finish_task(directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
    if directory.unfinished.fetch_sub(1, Ordering::AcqRel) == 1 { leave(directory, worker) } else { Ok(()) }
}

/// Removes the worker's current directory, now empty, and each ancestor that this empties.
fn leave(directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
    let mut emptied = Arc::clone(directory);
    while let Some(parent) = &emptied.parent {
        let (_, descriptor) = worker.open.pop_back().expect("a worker is inside a directory");
        if !worker.is_in(parent) {
            let above = reopen(descriptor.as_fd(), c"..", parent)?;
            worker.keep_open(Arc::clone(parent), above);
        }
        drop(descriptor);
        retry_errno(|| rustix::fs::unlinkat(worker.current(), &*emptied.name, AtFlags::REMOVEDIR))?;
        if parent.unfinished.fetch_sub(1, Ordering::AcqRel) != 1 {
            break;
        }
        emptied = Arc::clone(parent);
    }
    Ok(())
}

/// Unlinks `names[range]` and returns the ones that turned out to be directories.
fn unlink_all(parent: BorrowedFd<'_>, names: &Names, range: Range<usize>) -> io::Result<Vec<Box<CStr>>> {
    let mut directories = Vec::new();
    for index in range {
        let name = names.get(index);
        match retry_errno(|| rustix::fs::unlinkat(parent, name, AtFlags::empty())) {
            Ok(()) => {}
            // Linux reports EISDIR for a directory and macOS EPERM, which also means "not allowed".
            Err(error @ (Errno::ISDIR | Errno::PERM)) => {
                let stat = retry(|| rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW))?;
                if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
                    return Err(error.into());
                }
                directories.push(name.into());
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(directories)
}

fn moved() -> io::Error {
    io::Error::other("directory tree changed while it was being removed")
}

fn open_directory(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<(OwnedFd, Stat)> {
    let descriptor = retry(|| rustix::fs::openat(parent, name, DIRECTORY_FLAGS, Mode::empty()))?;
    let stat = rustix::fs::fstat(&descriptor)?;
    Ok((descriptor, stat))
}

fn reopen(from: BorrowedFd<'_>, name: &CStr, expected: &Directory) -> io::Result<OwnedFd> {
    let (descriptor, stat) = open_directory(from, name)?;
    if Identity::of(&stat) == expected.identity { Ok(descriptor) } else { Err(moved()) }
}

const OWNER_ACCESS: RawMode = 0o700;

fn enter(parent: BorrowedFd<'_>, name: &CStr, access: Access) -> io::Result<(OwnedFd, Identity)> {
    match open_directory(parent, name) {
        Ok((descriptor, stat)) => {
            if access == Access::GrantOwner && stat.st_mode & OWNER_ACCESS != OWNER_ACCESS {
                rustix::fs::fchmod(&descriptor, Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS))?;
            }
            Ok((descriptor, Identity::of(&stat)))
        }
        Err(error) if access == Access::GrantOwner && error.raw_os_error() == Some(Errno::ACCESS.raw_os_error()) => {
            let granted = grant_owner_by_name(parent, name)?;
            let (descriptor, stat) = open_directory(parent, name)?;
            let identity = Identity::of(&stat);
            if identity == granted { Ok((descriptor, identity)) } else { Err(moved()) }
        }
        Err(error) => Err(error),
    }
}

/// Linux's `fchmodat` rejects `AT_SYMLINK_NOFOLLOW`, so this pins the directory with a path-only
/// descriptor and changes it through `/proc`.
#[cfg(target_os = "linux")]
fn grant_owner_by_name(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Identity> {
    use rustix::fs::OFlags;
    use std::os::fd::AsRawFd;
    let pinned = retry(|| rustix::fs::openat(parent, name, DIRECTORY_FLAGS | OFlags::PATH, Mode::empty()))?;
    let stat = rustix::fs::fstat(&pinned)?;
    let mode = Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS);
    rustix::fs::chmod(format!("/proc/self/fd/{}", pinned.as_raw_fd()), mode)?;
    Ok(Identity::of(&stat))
}

#[cfg(target_os = "macos")]
fn grant_owner_by_name(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Identity> {
    let stat = rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return Err(Errno::ACCESS.into());
    }
    rustix::fs::chmodat(parent, name, Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS), AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(Identity::of(&stat))
}
