use std::borrow::Cow;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crate::tree::{
    DirectoryToken, EntryBatch, FileIdentity, ModifiedTime, NodeId, NodeStatus, ScanEvent, Tree, finish_scan_directory,
    fold_entry_batch,
};
pub use exclusions::ScanExclusions;
pub use newest::newest_mtime_in_subtree;

pub(crate) mod fsutil;
mod exclusions;
mod indexed;
pub(crate) mod names;
mod newest;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[derive(Clone)]
pub struct RootAnchor {
    fd: Arc<OwnedFd>,
    pub name: Vec<u8>,
    pub identity: FileIdentity,
    modified_time: ModifiedTime,
    pub link_count: u64,
}

impl RootAnchor {
    pub fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    pub fn try_clone_fd(&self) -> io::Result<OwnedFd> {
        self.fd.try_clone()
    }

    pub fn modified_time(&self) -> ModifiedTime {
        self.modified_time
    }
}

pub fn open_root(path: &Path) -> io::Result<RootAnchor> {
    anchor_root(path, fsutil::open_directory(path)?)
}

pub fn open_root_no_follow(path: &Path) -> io::Result<RootAnchor> {
    let open_path = without_trailing_slashes(path);
    anchor_root(path, fsutil::open_directory_no_follow(open_path.as_ref())?)
}

fn anchor_root(path: &Path, fd: OwnedFd) -> io::Result<RootAnchor> {
    let (identity, link_count, modified_time) = fsutil::identity_link_count_and_modified_time(fd.as_fd())?;
    Ok(RootAnchor {
        fd: Arc::new(fd),
        name: path.as_os_str().as_bytes().to_vec(),
        identity,
        modified_time,
        link_count,
    })
}

fn without_trailing_slashes(path: &Path) -> Cow<'_, Path> {
    let bytes = path.as_os_str().as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    if end == bytes.len() || end == 0 {
        Cow::Borrowed(path)
    } else {
        Cow::Owned(Path::new(std::ffi::OsStr::from_bytes(&bytes[..end])).to_path_buf())
    }
}

/// A finished scan: the tree, and each read that failed with the entry it was for.
pub struct ScannedTree {
    pub tree: Tree,
    pub failures: Vec<(NodeId, String)>,
}

/// Scans everything below `root` and returns once the tree is complete.
///
/// # Errors
///
/// Returns an error when `cancelled` returned true, could not start, or found more entries or name
/// bytes than the index can address. A read failure below the root marks its ancestors incomplete
/// and is listed in `failures` instead.
pub fn scan_tree(root: RootAnchor, exclusions: ScanExclusions, cancelled: impl Fn() -> bool) -> io::Result<ScannedTree> {
    const QUEUED_EVENTS: usize = 512;
    const RECYCLED_BATCHES: usize = 8;
    let full = || io::Error::new(io::ErrorKind::FileTooLarge, "the tree exceeds the index");
    let mut tree = Tree::new(&root.name, root.identity, root.link_count).ok_or_else(full)?;
    tree.set_modified_time(tree.root(), root.modified_time);
    let mut directories = vec![Some(tree.root())];
    let mut failures = Vec::new();
    let mut outcome = Ok(());
    let (sender, events) = sync_channel(QUEUED_EVENTS);
    let (recycled, returned_batches) = sync_channel(RECYCLED_BATCHES);
    let stop = Arc::new(AtomicBool::new(false));
    let worker = start_indexed_scan(root, exclusions, sender, returned_batches, Arc::clone(&stop));
    for event in events {
        if cancelled() {
            stop.store(true, Ordering::Relaxed);
        }
        match event {
            ScanEvent::Entries(batch) => {
                let mut folded = fold_entry_batch(&mut tree, &mut directories, &batch);
                failures.append(&mut folded.failures);
                let _ = recycled.try_send(batch);
                if folded.exhausted {
                    outcome = Err(full());
                    break;
                }
            }
            ScanEvent::DirectoriesFinished(finished) => {
                for (directory, complete) in finished {
                    finish_scan_directory(&mut tree, &directories, directory, complete);
                }
            }
            ScanEvent::DirectoryExcluded { directory, reason } => {
                if let Some(node) = directories.get(directory.0 as usize).copied().flatten() {
                    tree.set_state(node, NodeStatus::Excluded(reason));
                }
            }
            ScanEvent::DirectoryFailed { directory, message } => {
                let node = directories.get(directory.0 as usize).copied().flatten();
                failures.push((node.unwrap_or_else(|| tree.root()), message));
            }
            ScanEvent::Failed { message } => outcome = Err(io::Error::other(message)),
            ScanEvent::Cancelled
            | ScanEvent::Started { .. }
            | ScanEvent::RootListed
            | ScanEvent::DirectoryWaiting { .. }
            | ScanEvent::Finished => {}
        }
    }
    worker.join().map_err(|_| io::Error::other("the scanner stopped unexpectedly"))?;
    outcome?;
    if stop.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(ScannedTree { tree, failures })
}

pub fn start_indexed_scan(
    root: RootAnchor,
    exclusions: ScanExclusions,
    sender: SyncSender<ScanEvent>,
    returned_batches: Receiver<EntryBatch>,
    cancelled: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || indexed::scan_indexed(&root, &exclusions, sender, returned_batches, cancelled))
}
