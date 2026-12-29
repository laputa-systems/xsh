//! Parallel removal of a directory tree, without an index.

use crate::pool::Pool;
use crate::scan::names::{Listing, for_each_name};
use crate::identity::{DIRECTORY_FLAGS, removal_workers, retry, retry_errno};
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

/// Removals before a second thread is worth starting.
const ENTRIES_ALONE: usize = 256;
const NAMES_PER_TASK: usize = 512;
/// Names held before a listing pauses to unlink them, which bounds the memory for a huge directory.
const MOST_NAMES: usize = 1 << 18;
/// Ancestors that a worker keeps open. It reopens the others through `..`.
const MOST_OPEN: usize = 8;

/// Removes the directory at `path` and everything below it.
///
/// Symbolic links are removed, never followed. The depth of the tree is not limited by the stack, by
/// open descriptors or by `PATH_MAX`. Nothing is synchronized to disk, as with `rm`.
///
/// # Errors
///
/// Returns the first error and starts no more work, leaving whatever was not removed yet. A directory
/// that moves while the walk is inside it is an error, but may lose its entries first.
///
/// An entry below `path` that something else removes first counts as removed, and so does one that is
/// no longer at its name because it moved, unless the walk is inside it. An entry that something
/// else adds to a directory already listed stays, and the error is then `DirectoryNotEmpty`: the walk
/// does not list a directory again.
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
    let (walk, worker) = Walk::begin(root, access)?;
    walk.run(worker)
}

impl Walk {
    /// Removes what is directly inside `root`, or leaves tasks for it.
    fn begin(root: OwnedFd, access: Access) -> io::Result<(Self, Worker)> {
        let top = Arc::new(Directory {
            parent: None,
            name: c"".into(),
            identity: Identity::of(&rustix::fs::fstat(&root)?),
            unfinished: AtomicUsize::new(0),
        });
        let walk = Self { top: root, access, pool: Pool::new(), failure: Mutex::new(None) };
        let mut worker = Worker::new();
        worker.open.push_back((Arc::clone(&top), walk.top.try_clone()?));
        walk.empty(&top, &mut worker)?;
        Ok((walk, worker))
    }

    fn run(self, worker: Worker) -> io::Result<()> {
        let workers = removal_workers(rustix::fs::fstatfs(&self.top));
        std::thread::scope(|scope| {
            let mut helpers = 1..workers;
            self.work(worker, |worker| {
                if worker.removed >= ENTRIES_ALONE && worker.tasks.len() > 1 && helpers.next().is_some() {
                    self.pool.start_helper(scope, || self.work(Worker::new(), |_| {}));
                }
            });
        });
        self.failure.into_inner().expect("a worker's panic already ended the removal").map_or(Ok(()), Err)
    }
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
                return;
            }
            after_each(&worker);
            self.pool.share(&mut worker.tasks);
        }
    }

    fn perform(&self, task: Task, worker: &mut Worker) -> io::Result<()> {
        let Task { directory, work } = task;
        if !self.go_to(&directory, worker)? {
            return self.finish_task(&directory, worker);
        }
        match work {
            Work::Unlink(names, range) => {
                let directories = unlink_all(worker.current(), &names, range)?;
                directory.unfinished.fetch_add(directories.len(), Ordering::Relaxed);
                worker.tasks.extend(directories.into_iter().map(|name| Task {
                    directory: Arc::clone(&directory),
                    work: Work::Enter(name),
                }));
                self.finish_task(&directory, worker)
            }
            Work::Enter(name) => {
                let Some((descriptor, identity)) = enter(worker.current(), &name, self.access)? else {
                    return self.finish_task(&directory, worker);
                };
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
        let listed = for_each_name(current, &mut worker.listing, |name, kind, inode| {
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
        });
        // Linux reports a missing entry when the listed directory itself is removed.
        if directory.parent.is_some() {
            unless_gone(listed)?;
        } else {
            listed?;
        }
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
            0 => self.leave(directory, worker),
            added => {
                directory.unfinished.store(added, Ordering::Relaxed);
                Ok(())
            }
        }
    }

    /// Makes `directory` the worker's current one. Only a task from another worker, or the first one
    /// after such a task, is anywhere else. Returns false if the directory is gone.
    fn go_to(&self, directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<bool> {
        if worker.is_in(directory) {
            return Ok(true);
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
            let Some(descriptor) = reopen(worker.current(), &below.name, below)? else {
                return Ok(false);
            };
            worker.keep_open(Arc::clone(below), descriptor);
        }
        Ok(true)
    }

    fn finish_task(&self, directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
        if directory.unfinished.fetch_sub(1, Ordering::AcqRel) == 1 { self.leave(directory, worker) } else { Ok(()) }
    }

    /// Removes `directory`, now empty, and each ancestor that this empties. The worker is in
    /// `directory` unless that is gone.
    fn leave(&self, directory: &Arc<Directory>, worker: &mut Worker) -> io::Result<()> {
        let mut emptied = Arc::clone(directory);
        while let Some(parent) = &emptied.parent {
            if worker.is_in(&emptied) {
                let (_, descriptor) = worker.open.pop_back().expect("a worker is inside a directory");
                if !worker.is_in(parent)
                    && let Some(above) = reopen(descriptor.as_fd(), c"..", parent)?
                {
                    worker.keep_open(Arc::clone(parent), above);
                }
                if self.go_to(parent, worker)? {
                    let removed = retry(|| rustix::fs::unlinkat(worker.current(), &*emptied.name, AtFlags::REMOVEDIR));
                    if unless_gone(removed)?.is_none() && is_linked(descriptor.as_fd())? {
                        return Err(moved());
                    }
                }
            } else {
                self.go_to(parent, worker)?;
            }
            if parent.unfinished.fetch_sub(1, Ordering::AcqRel) != 1 {
                break;
            }
            emptied = Arc::clone(parent);
        }
        Ok(())
    }
}

/// `None` for an entry that something else has removed already.
fn unless_gone<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        result => result.map(Some),
    }
}

/// Unlinks `names[range]` and returns the ones that turned out to be directories.
fn unlink_all(parent: BorrowedFd<'_>, names: &Names, range: Range<usize>) -> io::Result<Vec<Box<CStr>>> {
    let mut directories = Vec::new();
    for index in range {
        let name = names.get(index);
        match retry_errno(|| rustix::fs::unlinkat(parent, name, AtFlags::empty())) {
            Ok(()) | Err(Errno::NOENT) => {}
            // Linux reports EISDIR for a directory and macOS EPERM, which also means "not allowed".
            Err(error @ (Errno::ISDIR | Errno::PERM)) => {
                let stat = retry(|| rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW));
                let Some(stat) = unless_gone(stat)? else { continue };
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

/// Whether an open directory still exists, under whatever name.
fn is_linked(directory: BorrowedFd<'_>) -> io::Result<bool> {
    let stat = rustix::fs::fstat(directory)?;
    #[cfg(target_os = "macos")]
    if inode_is_gone(directory, stat.st_ino)? {
        return Ok(false);
    }
    Ok(stat.st_nlink != 0 && open_directory(directory, c"..")?.is_some())
}

/// Whether the filesystem says that it has no such inode. APFS leaves the link count and the `..` of
/// a removed directory as they were. Any other failure, such as a filesystem that cannot look up an
/// inode, does not show that the directory is gone.
#[cfg(target_os = "macos")]
fn inode_is_gone(directory: BorrowedFd<'_>, inode: u64) -> io::Result<bool> {
    unsafe extern "C" {
        fn fsgetpath(path: *mut libc::c_char, size: libc::size_t, filesystem: *const libc::fsid_t, object: u64) -> libc::ssize_t;
    }
    let filesystem = retry(|| rustix::fs::fstatfs(directory))?;
    let mut path = [0; libc::PATH_MAX as usize];
    // SAFETY: `path` is writable for the size passed with it, and the filesystem id outlives the call.
    let length = unsafe { fsgetpath(path.as_mut_ptr(), path.len(), &raw const filesystem.f_fsid, inode) };
    Ok(length == -1 && io::Error::last_os_error().raw_os_error() == Some(libc::ENOENT))
}

fn moved() -> io::Error {
    io::Error::other("directory tree changed while it was being removed")
}

fn open_directory(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Option<(OwnedFd, Stat)>> {
    let descriptor = retry(|| rustix::fs::openat(parent, name, DIRECTORY_FLAGS, Mode::empty()));
    let Some(descriptor) = unless_gone(descriptor)? else { return Ok(None) };
    let stat = rustix::fs::fstat(&descriptor)?;
    Ok(Some((descriptor, stat)))
}

fn reopen(from: BorrowedFd<'_>, name: &CStr, expected: &Directory) -> io::Result<Option<OwnedFd>> {
    let Some((descriptor, stat)) = open_directory(from, name)? else { return Ok(None) };
    if Identity::of(&stat) == expected.identity { Ok(Some(descriptor)) } else { Err(moved()) }
}

const OWNER_ACCESS: RawMode = 0o700;

fn enter(parent: BorrowedFd<'_>, name: &CStr, access: Access) -> io::Result<Option<(OwnedFd, Identity)>> {
    match open_directory(parent, name) {
        Ok(None) => Ok(None),
        Ok(Some((descriptor, stat))) => {
            if access == Access::GrantOwner && stat.st_mode & OWNER_ACCESS != OWNER_ACCESS {
                rustix::fs::fchmod(&descriptor, Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS))?;
            }
            Ok(Some((descriptor, Identity::of(&stat))))
        }
        Err(error) if access == Access::GrantOwner && error.raw_os_error() == Some(Errno::ACCESS.raw_os_error()) => {
            let Some(granted) = grant_owner_by_name(parent, name)? else { return Ok(None) };
            let Some((descriptor, stat)) = open_directory(parent, name)? else { return Ok(None) };
            let identity = Identity::of(&stat);
            if identity == granted { Ok(Some((descriptor, identity))) } else { Err(moved()) }
        }
        Err(error) => Err(error),
    }
}

/// Linux's `fchmodat` rejects `AT_SYMLINK_NOFOLLOW`, so this pins the directory with a path-only
/// descriptor and changes it through `/proc`.
#[cfg(target_os = "linux")]
fn grant_owner_by_name(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Option<Identity>> {
    use rustix::fs::OFlags;
    use std::os::fd::AsRawFd;
    let pinned = retry(|| rustix::fs::openat(parent, name, DIRECTORY_FLAGS | OFlags::PATH, Mode::empty()));
    let Some(pinned) = unless_gone(pinned)? else { return Ok(None) };
    let stat = rustix::fs::fstat(&pinned)?;
    let mode = Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS);
    rustix::fs::chmod(format!("/proc/self/fd/{}", pinned.as_raw_fd()), mode)?;
    Ok(Some(Identity::of(&stat)))
}

#[cfg(target_os = "macos")]
fn grant_owner_by_name(parent: BorrowedFd<'_>, name: &CStr) -> io::Result<Option<Identity>> {
    let stat = retry(|| rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW));
    let Some(stat) = unless_gone(stat)? else { return Ok(None) };
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return Err(Errno::ACCESS.into());
    }
    let mode = Mode::from_raw_mode(stat.st_mode | OWNER_ACCESS);
    let granted = retry(|| rustix::fs::chmodat(parent, name, mode, AtFlags::SYMLINK_NOFOLLOW));
    Ok(unless_gone(granted)?.map(|()| Identity::of(&stat)))
}

#[cfg(test)]
mod tests {
    use super::{Access, Task, Walk, Work, Worker};
    use std::fs;
    use std::io::{self, ErrorKind};
    use std::path::{Path, PathBuf};

    fn tree(root: &Path) -> PathBuf {
        let tree = root.join("tree");
        fs::create_dir_all(tree.join("outer/inner")).unwrap();
        fs::write(tree.join("outer/inner/file"), b"x").unwrap();
        tree
    }

    fn begin(tree: &Path) -> (Walk, Worker) {
        Walk::begin(fs::File::open(tree).unwrap().into(), Access::AsFound).unwrap()
    }

    /// Performs the worker's only task, which is to enter a directory and list it.
    fn enter_next(walk: &Walk, worker: &mut Worker) {
        let task = worker.tasks.pop().unwrap();
        assert!(matches!(task, Task { work: Work::Enter(_), .. }) && worker.tasks.is_empty());
        walk.perform(task, worker).unwrap();
    }

    fn is_empty(directory: &Path) -> bool {
        fs::read_dir(directory).unwrap().next().is_none()
    }

    #[test]
    fn files_removed_after_they_are_listed_count_as_removed() {
        let temp = tempfile::tempdir().unwrap();
        for name in 0..super::NAMES_PER_TASK + 10 {
            fs::write(temp.path().join(format!("{name}")), b"x").unwrap();
        }
        let (walk, worker) = begin(temp.path());
        for name in (0..super::NAMES_PER_TASK + 10).step_by(3) {
            fs::remove_file(temp.path().join(format!("{name}"))).unwrap();
        }
        walk.run(worker).unwrap();
        assert!(is_empty(temp.path()));
    }

    #[test]
    fn a_directory_removed_before_it_is_entered_counts_as_removed() {
        for access in [Access::AsFound, Access::GrantOwner] {
            let temp = tempfile::tempdir().unwrap();
            let tree = tree(temp.path());
            let (walk, worker) = Walk::begin(fs::File::open(&tree).unwrap().into(), access).unwrap();
            fs::remove_dir_all(tree.join("outer")).unwrap();
            walk.run(worker).unwrap();
            assert!(is_empty(&tree));
        }
    }

    #[test]
    fn a_directory_removed_while_the_walk_is_inside_it_counts_as_removed() {
        let temp = tempfile::tempdir().unwrap();
        let tree = tree(temp.path());
        let (walk, mut worker) = begin(&tree);
        enter_next(&walk, &mut worker);
        fs::remove_dir_all(tree.join("outer")).unwrap();
        walk.run(worker).unwrap();
        assert!(is_empty(&tree));
    }

    #[test]
    fn a_worker_that_takes_a_task_in_a_removed_directory_finishes_the_rest() {
        let temp = tempfile::tempdir().unwrap();
        let tree = tree(temp.path());
        fs::create_dir_all(tree.join("outer/inner/deep/deeper")).unwrap();
        for removed in ["outer/inner/deep", "outer/inner", "outer"] {
            fs::create_dir_all(tree.join("outer/inner/deep/deeper")).unwrap();
            let (walk, mut worker) = begin(&tree);
            for _ in 0..3 {
                enter_next(&walk, &mut worker);
            }
            fs::remove_dir_all(tree.join(removed)).unwrap();
            walk.run(Worker { tasks: worker.tasks, ..Worker::new() }).unwrap();
            assert!(is_empty(&tree), "{removed}");
        }
    }

    fn error_after(change: impl FnOnce(&Path), fresh_worker: bool) -> (tempfile::TempDir, io::Error) {
        let temp = tempfile::tempdir().unwrap();
        let tree = tree(temp.path());
        let (walk, mut worker) = begin(&tree);
        enter_next(&walk, &mut worker);
        change(&tree);
        let worker = if fresh_worker { Worker { tasks: worker.tasks, ..Worker::new() } } else { worker };
        let error = walk.run(worker).unwrap_err();
        (temp, error)
    }

    #[test]
    fn a_directory_moved_or_replaced_during_the_walk_is_still_an_error() {
        let changed = super::moved().to_string();
        for away in ["../away", "away"] {
            let (_, error) = error_after(|tree| fs::rename(tree.join("outer"), tree.join(away)).unwrap(), false);
            assert_eq!(error.to_string(), changed, "{away}");
        }
        let (temp, error) = error_after(
            |tree| {
                fs::rename(tree.join("outer"), tree.join("../away")).unwrap();
                fs::create_dir_all(tree.join("outer/inner")).unwrap();
                fs::write(tree.join("outer/inner/new"), b"x").unwrap();
            },
            true,
        );
        assert_eq!(error.to_string(), changed);
        assert!(temp.path().join("tree/outer/inner/new").exists());
        assert!(temp.path().join("away/inner/file").exists());
    }

    #[test]
    fn an_entry_added_after_the_listing_is_kept_and_reported() {
        let (temp, error) = error_after(|tree| fs::write(tree.join("outer/new"), b"x").unwrap(), false);
        assert_eq!(error.kind(), ErrorKind::DirectoryNotEmpty);
        assert!(temp.path().join("tree/outer/new").exists());
    }
}
