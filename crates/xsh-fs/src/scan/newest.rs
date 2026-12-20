use std::ffi::CString;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::rc::Rc;

#[cfg(target_os = "linux")]
use super::linux::platform::{IndexedDirectoryStream, scan_hints, with_indexed_directory_buffer};
#[cfg(target_os = "macos")]
use super::macos::{IndexedDirectoryStream, scan_hints, with_indexed_directory_buffer};
use super::{fsutil, open_root_no_follow};
use crate::tree::EntryType;

/// Newest modification time in a tree and the number of entries examined.
///
/// The root's own time is included. Symlinks count with their own time and are
/// not followed, unreadable entries are skipped, and `entry_budget` bounds the
/// work; the newest time seen before it runs out is returned.
///
/// # Errors
///
/// Returns an error when `path` cannot be opened as a directory, or when a
/// directory stops being readable part way through.
pub fn newest_mtime_in_subtree(path: &Path, entry_budget: usize) -> io::Result<(i64, usize)> {
    let root = open_root_no_follow(path)?;
    let mut newest = root.modified_time().unix_seconds().unwrap_or(i64::MIN);
    let mut pending: Vec<(Rc<OwnedFd>, CString)> = Vec::new();
    let mut directory = Rc::new(root.try_clone_fd()?);
    let mut visited = 0;
    loop {
        let hints = scan_hints(directory.as_fd());
        with_indexed_directory_buffer(|buffer| {
            let mut stream = IndexedDirectoryStream::new(directory.as_fd(), buffer, hints);
            while visited < entry_budget
                && let Some(entry) = stream.next_entry()?
            {
                let name = entry.name();
                if name == c"." || name == c".." {
                    continue;
                }
                visited += 1;
                let (modified, kind) = match entry.bulk() {
                    Some(bulk) => (bulk.modified_time, bulk.entry_type),
                    None => match fsutil::stat_entry_at(directory.as_fd(), name) {
                        Ok(stat) => (stat.modified_time, stat.entry_type),
                        Err(_) => continue,
                    },
                };
                newest = newest.max(modified.unix_seconds().unwrap_or(i64::MIN));
                if kind == EntryType::Directory {
                    pending.push((Rc::clone(&directory), name.to_owned()));
                }
            }
            Ok::<(), io::Error>(())
        })?;
        directory = loop {
            if visited >= entry_budget {
                return Ok((newest, visited));
            }
            let Some((parent, name)) = pending.pop() else {
                return Ok((newest, visited));
            };
            if let Ok(child) = fsutil::open_directory_at(parent.as_fd(), &name) {
                break Rc::new(child);
            }
        };
    }
}
