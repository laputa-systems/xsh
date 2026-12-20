//! Whether a whole tree is old and ordinary enough to delete, decided without recording any of it.

use crate::discover::{Options, Verdict, discover_in};
use crate::scan::fsutil::open_directory_no_follow;
use rustix::fs::{Dev, FileType, Stat};
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// What every entry of a stale tree satisfies, the root included.
#[derive(Clone, Copy, Debug)]
pub struct Requirements {
    pub owner: u32,
    /// Nanoseconds since the Unix epoch. Both the modification and the change time must be earlier.
    pub before: i64,
}

impl Requirements {
    fn allow(&self, stat: &Stat, device: Dev) -> bool {
        let earlier = |seconds, nanoseconds| {
            i128::from(seconds) * 1_000_000_000 + i128::from(nanoseconds) < i128::from(self.before)
        };
        stat.st_dev == device
            && stat.st_uid == self.owner
            && earlier(stat.st_mtime, stat.st_mtime_nsec)
            && earlier(stat.st_ctime, stat.st_ctime_nsec)
            && matches!(
                FileType::from_raw_mode(stat.st_mode),
                FileType::Directory | FileType::RegularFile | FileType::Symlink
            )
    }
}

/// Whether the directory `root` and everything below it meets `requirements`, is a directory, a regular
/// file or a symbolic link on the root's filesystem, and has no name below the root that `rejected`
/// accepts.
///
/// The check stops at the first entry that fails. An entry that vanishes meanwhile fails. Symbolic links
/// are never followed, and neither is `root`.
///
/// # Errors
///
/// Returns an error when something could not be read and nothing was found to fail, or `Interrupted` once
/// `cancelled` returns true.
pub fn is_stale(
    root: &Path,
    requirements: Requirements,
    workers: NonZeroUsize,
    cancelled: impl Fn() -> bool + Sync,
    rejected: impl Fn(&[u8]) -> bool + Sync,
) -> io::Result<bool> {
    let root = open_directory_no_follow(root)?;
    let top = rustix::fs::fstat(&root)?;
    if !requirements.allow(&top, top.st_dev) {
        return Ok(false);
    }
    let failed = AtomicBool::new(false);
    let unread = Mutex::new(None);
    let walked = discover_in(
        root,
        Options { workers, one_file_system: true },
        || failed.load(Ordering::Relaxed) || cancelled(),
        |candidate| {
            if failed.load(Ordering::Relaxed) {
                return Verdict::Skip;
            }
            let allowed = !rejected(candidate.name)
                && match candidate.stat() {
                    Ok(stat) => {
                        FileType::from_raw_mode(stat.st_mode) == candidate.kind && requirements.allow(&stat, top.st_dev)
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                    Err(error) => {
                        unread.lock().expect("storing an error does not panic").get_or_insert(error);
                        return Verdict::Skip;
                    }
                };
            if allowed {
                return Verdict::Enter;
            }
            failed.store(true, Ordering::Relaxed);
            Verdict::Skip
        },
        |_| {},
    );
    if failed.into_inner() {
        return Ok(false);
    }
    let summary = walked?;
    if summary.vanished > 0 {
        return Ok(false);
    }
    let unread = unread.into_inner().expect("storing an error does not panic");
    match unread.or_else(|| summary.unread.into_iter().next().map(|unread| unread.error)) {
        Some(error) => Err(error),
        None => Ok(true),
    }
}
