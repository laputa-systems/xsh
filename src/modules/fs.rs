pub(crate) mod watch;

use crate::runtime::process::path_bytes;
use crate::runtime::value::{
    FsEntryValue, LiveStream, PathValue, RecordMap, RecordShape, RuntimeError, StreamItem,
    StreamValue, Value,
};
use crate::source::Span;
use rustc_hash::FxHashSet;
use rustix::fs::{
    self as rfs, AtFlags, CWD, FlockOperation, Gid, StatVfs, StatVfsMountFlags, Timespec,
    Timestamps, UTIME_NOW,
};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering as AtomicOrdering};
use std::sync::{Arc, LazyLock, Mutex};
use xsh_registry::errors::ErrorFacet;

static K_PATH: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("path"));
static K_NAME: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("name"));
static K_NAME_BYTES: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("name_bytes"));
static K_EXT: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("ext"));
static K_KIND: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("kind"));
static K_SIZE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("size"));
static K_MODE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("mode"));
static K_UID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("uid"));
static K_GID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("gid"));
static K_MODIFIED: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("modified"));
static K_ACCESSED: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("accessed"));
static K_BLOCKS_512: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("blocks_512"));
static K_DATA: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("data"));
static K_DEV: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("dev"));
static K_INO: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("ino"));
static K_NLINK: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("nlink"));
static K_EXECUTABLE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("executable"));
static K_GROUP_EXECUTABLE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("group_executable"));
static K_OTHER_EXECUTABLE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("other_executable"));
static K_OWNER_EXECUTABLE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("owner_executable"));
static K_SETGID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("setgid"));
static K_SETUID: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("setuid"));
static K_STICKY: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("sticky"));
static K_WORLD_WRITABLE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("world_writable"));
static V_KIND_DIR: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("dir"));
static V_KIND_FILE: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("file"));
static V_KIND_SYMLINK: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("symlink"));
static V_KIND_OTHER: LazyLock<Arc<str>> = LazyLock::new(|| Arc::from("other"));
static FS_ENTRY_SHAPE: LazyLock<RecordShape> = LazyLock::new(|| {
    RecordShape::new(vec![
        K_ACCESSED.clone(),
        K_BLOCKS_512.clone(),
        K_EXECUTABLE.clone(),
        K_EXT.clone(),
        K_GID.clone(),
        K_GROUP_EXECUTABLE.clone(),
        K_KIND.clone(),
        K_MODE.clone(),
        K_MODIFIED.clone(),
        K_NAME.clone(),
        K_NAME_BYTES.clone(),
        K_OTHER_EXECUTABLE.clone(),
        K_OWNER_EXECUTABLE.clone(),
        K_PATH.clone(),
        K_SETGID.clone(),
        K_SETUID.clone(),
        K_SIZE.clone(),
        K_STICKY.clone(),
        K_UID.clone(),
        K_WORLD_WRITABLE.clone(),
    ])
});
use std::ffi::{CString, OsStr, OsString};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use xsh_fs::remove::{Access, empty_directory};
use xsh_root::staging::{atomic_temp_builder, atomic_temp_file, atomic_temp_prefix, create_temp};
use xsh_root::{OpenOptions as RootOpenOptions, Root};

mod prims;
pub(crate) use prims::{canceled_signal, open_fifo_reader, opens_a_duplicate, restore_blocking, wait_fifo_peer};
mod control;
mod meta;
mod discover;
mod scan;
mod stale;
mod transfer;
mod xattr;
pub(crate) use discover::{Search, discover_filesystem};
pub use scan::FsTreeValue;
pub(crate) use scan::{remove_scanned, scan_filesystem};
pub(crate) use stale::tree_is_stale;
pub(crate) use control::{access, path_limits, rename_exchange, sync_path};
pub(crate) use xattr::{xattr_get, xattr_list, xattr_remove, xattr_set};
pub(crate) use prims::chmod as chmod_path;
pub(crate) use prims::{
    CopyFile, Policy, SetTimes, TimeRequest, copy_file as copy_file_with, data_ranges, dev_major, dev_minor,
    fd_stat, file_kind, link, makedev, mknod, path_kind, rename_noreplace, set_owner, set_times, stat, stat_root as rooted_stat, stat_root_entry,
    statvfs_record, umask,
};

#[derive(Default)]
pub(crate) struct CopyTreeStats {
    files: i64,
    dirs: i64,
    symlinks: i64,
}

#[derive(Default)]
pub(crate) struct RemoveManifestStats {
    removed: i64,
    missing: i64,
    pruned_dirs: i64,
}

pub(crate) struct FilesystemStats {
    pub(crate) blocks_1k: u64,
    pub(crate) used_1k: u64,
    pub(crate) available_1k: u64,
    pub(crate) capacity_percent: u64,
}

pub(crate) struct FsMount {
    pub(crate) filesystem: String,
    pub(crate) mounted_on: PathBuf,
    pub(crate) fstype: String,
    pub(crate) device: u64,
    pub(crate) blocks_1k: u64,
    pub(crate) used_1k: u64,
    pub(crate) available_1k: u64,
    pub(crate) capacity_percent: u64,
    pub(crate) files: u64,
    pub(crate) files_used: u64,
    pub(crate) files_free: u64,
    pub(crate) files_capacity_percent: u64,
    pub(crate) readonly: bool,
}

pub(crate) struct RootChildrenResult {
    pub(crate) state: &'static str,
    pub(crate) enumeration_succeeded: bool,
    pub(crate) children: Vec<PathBuf>,
    pub(crate) errno: Option<i64>,
    pub(crate) error_kind: Option<&'static str>,
}

pub(crate) struct RootReadResult {
    pub(crate) state: &'static str,
    pub(crate) data: Option<Vec<u8>>,
    pub(crate) errno: Option<i64>,
    pub(crate) error_kind: Option<&'static str>,
    pub(crate) truncated: bool,
}

pub(crate) struct RootReadlinkResult {
    pub(crate) state: &'static str,
    pub(crate) target: Option<PathBuf>,
    pub(crate) errno: Option<i64>,
    pub(crate) error_kind: Option<&'static str>,
}

pub(crate) struct RootFilesystemStats {
    pub(crate) state: &'static str,
    pub(crate) total_bytes: Option<i64>,
    pub(crate) used_bytes: Option<i64>,
    pub(crate) available_bytes: Option<i64>,
    pub(crate) block_size_bytes: Option<i64>,
    pub(crate) errno: Option<i64>,
    pub(crate) error_kind: Option<&'static str>,
}

pub(crate) struct RootedInstallOptions {
    pub(crate) mode: i64,
    pub(crate) parents: bool,
    pub(crate) overwrite: bool,
    pub(crate) span: Span,
}

pub(crate) fn mode_executable(mode: i64) -> bool {
    mode & 0o111 != 0
}

pub(crate) fn mode_world_writable(mode: i64) -> bool {
    mode & 0o002 != 0
}

pub(crate) fn mode_sticky(mode: i64) -> bool {
    mode & 0o1000 != 0
}

pub(crate) fn mode_setuid(mode: i64) -> bool {
    mode & 0o4000 != 0
}

pub(crate) fn mode_setgid(mode: i64) -> bool {
    mode & 0o2000 != 0
}

pub(crate) fn mode_owner_executable(mode: i64) -> bool {
    mode & 0o100 != 0
}

pub(crate) fn mode_group_executable(mode: i64) -> bool {
    mode & 0o010 != 0
}

pub(crate) fn mode_other_executable(mode: i64) -> bool {
    mode & 0o001 != 0
}

pub(crate) fn open_root(path: PathBuf, span: Span) -> Result<Root, RuntimeError> {
    Root::open(&path).map_err(|error| RuntimeError::host("fs-root", &error).with_span(span))
}

pub(crate) fn rooted_open_root(root: &Root, path: &Path, span: Span) -> Result<Root, RuntimeError> {
    root.open_dir(path)
        .map_err(|error| RuntimeError::host("fs-root", &error).with_span(span))
}

pub(crate) fn rooted_children(
    root: &Root,
    path: &Path,
    max_entries: i64,
    ordered: bool,
    span: Span,
) -> Result<RootChildrenResult, RuntimeError> {
    const MAX_ROOT_CHILDREN: usize = 65_536;

    if !(0..=MAX_ROOT_CHILDREN as i64).contains(&max_entries) {
        return Err(RuntimeError::new(
            "fs-root-children",
            format!("max_entries must be between 0 and {MAX_ROOT_CHILDREN}"),
        )
        .with_span(span));
    }
    let max_entries = usize::try_from(max_entries).map_err(|_| {
        RuntimeError::new(
            "fs-root-children",
            "max_entries is outside the supported integer range",
        )
        .with_span(span)
    })?;

    // Directory iteration needs a readable descriptor; Linux roots use O_PATH.
    let directory = match root.open_readable_dir(path) {
        Ok(directory) => directory,
        Err(error) => return Ok(root_children_failure(error, Vec::new(), ordered)),
    };
    let mut entries = match RootDirectoryEntries::open(&directory) {
        Ok(entries) => entries,
        Err(error) => return Ok(root_children_failure(error, Vec::new(), ordered)),
    };
    let mut children = Vec::new();
    let mut hard_limit_reached = false;

    while let Some(entry) = entries.read() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return Ok(root_children_failure(error, children, ordered)),
        };
        let name = entry.as_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        if children.len() == MAX_ROOT_CHILDREN {
            hard_limit_reached = true;
            break;
        }

        let mut child = if path == Path::new(".") {
            PathBuf::new()
        } else {
            path.to_path_buf()
        };
        child.push(entry);
        children.push(child);
    }

    if ordered {
        sort_root_children(&mut children);
    }
    let truncated = hard_limit_reached || children.len() > max_entries;
    if children.len() > max_entries {
        children.truncate(max_entries);
    }
    if truncated {
        return Ok(RootChildrenResult {
            state: "truncated",
            enumeration_succeeded: false,
            children,
            errno: None,
            error_kind: None,
        });
    }

    Ok(RootChildrenResult {
        state: "complete",
        enumeration_succeeded: true,
        children,
        errno: None,
        error_kind: None,
    })
}

enum RootDirectoryEntries {
    Rustix(rfs::Dir),
    #[cfg(target_os = "linux")]
    Standard(std::fs::ReadDir),
}

impl RootDirectoryEntries {
    fn open(directory: &std::fs::File) -> std::io::Result<Self> {
        match rfs::Dir::read_from(directory) {
            Ok(entries) => Ok(Self::Rustix(entries)),
            Err(error) => {
                let error: std::io::Error = error.into();
                if error.kind() != ErrorKind::PermissionDenied {
                    return Err(error);
                }
                // rustix opens "." through the directory descriptor to get an
                // independent cursor, which requires search permission. A
                // descriptor path refers to the already-confined directory
                // and lets std's fdopendir-based iterator use read permission.
                #[cfg(target_os = "linux")]
                return std::fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd())).map(Self::Standard);
                // Darwin's /dev/fd entries are not directories, so the
                // listing reads a duplicate of this listing-only descriptor.
                #[cfg(target_os = "macos")]
                return rfs::Dir::new(std::os::fd::OwnedFd::from(directory.try_clone()?)).map(Self::Rustix).map_err(Into::into);
            }
        }
    }

    fn read(&mut self) -> Option<std::io::Result<OsString>> {
        match self {
            Self::Rustix(entries) => entries.read().map(|entry| {
                entry
                    .map(|entry| OsString::from_vec(entry.file_name().to_bytes().to_vec()))
                    .map_err(Into::into)
            }),
            #[cfg(target_os = "linux")]
            Self::Standard(entries) => entries
                .next()
                .map(|entry| entry.map(|entry| entry.file_name())),
        }
    }
}

fn root_children_failure(
    error: std::io::Error,
    children: Vec<PathBuf>,
    ordered: bool,
) -> RootChildrenResult {
    let (state, error_kind) = match error.kind() {
        ErrorKind::NotFound => ("absent", "not_found"),
        ErrorKind::PermissionDenied => ("permission_denied", "permission_denied"),
        ErrorKind::Interrupted => ("read_failure", "interrupted"),
        ErrorKind::WouldBlock => ("read_failure", "would_block"),
        ErrorKind::TimedOut => ("read_failure", "timed_out"),
        ErrorKind::InvalidInput => ("read_failure", "invalid_input"),
        ErrorKind::InvalidData => ("read_failure", "invalid_data"),
        ErrorKind::UnexpectedEof => ("read_failure", "unexpected_eof"),
        ErrorKind::OutOfMemory => ("read_failure", "out_of_memory"),
        _ => ("read_failure", "other"),
    };
    let mut children = children;
    if ordered {
        sort_root_children(&mut children);
    }
    RootChildrenResult {
        state,
        enumeration_succeeded: false,
        children,
        errno: error.raw_os_error().map(i64::from),
        error_kind: Some(error_kind),
    }
}

fn sort_root_children(children: &mut [PathBuf]) {
    children.sort_by(|left, right| {
        left.as_os_str()
            .as_bytes()
            .cmp(right.as_os_str().as_bytes())
    });
}

pub(crate) fn rooted_read_result(
    root: &Root,
    path: &Path,
    max_bytes: i64,
    span: Span,
) -> Result<RootReadResult, RuntimeError> {
    const HARD_MAX_BYTES: i64 = 16_777_216;

    if !(0..=HARD_MAX_BYTES).contains(&max_bytes) {
        return Err(RuntimeError::new(
            "fs-root-read-result",
            format!("max_bytes must be between 0 and {HARD_MAX_BYTES}"),
        )
        .with_span(span));
    }
    let max_bytes = usize::try_from(max_bytes).map_err(|_| {
        RuntimeError::new(
            "fs-root-read-result",
            "max_bytes is outside the supported integer range",
        )
        .with_span(span)
    })?;

    let file = match root.open_with(path, RootOpenOptions::new().read(true).non_blocking(true)) {
        Ok(file) => file,
        Err(error) => return Ok(root_read_failure(error, None)),
    };
    refuse_special_file(&file, "FsRoot.read_result", "fs-root-read-result", span)?;
    let read_limit = u64::try_from(max_bytes)
        .ok()
        .and_then(|limit| limit.checked_add(1))
        .ok_or_else(|| {
            RuntimeError::new("fs-root-read-result", "max_bytes cannot be incremented")
                .with_span(span)
        })?;
    let mut data = Vec::with_capacity(max_bytes.saturating_add(1));
    let read_result = file.take(read_limit).read_to_end(&mut data);
    if let Err(error) = read_result {
        return Ok(root_read_failure(error, (!data.is_empty()).then_some(data)));
    }

    let truncated = data.len() > max_bytes;
    if truncated {
        data.truncate(max_bytes);
    }
    Ok(RootReadResult {
        state: "observed",
        data: Some(data),
        errno: None,
        error_kind: None,
        truncated,
    })
}

pub(crate) fn rooted_read_regular(
    root: &Root,
    path: &Path,
    max_bytes: i64,
    span: Span,
) -> Result<Value, RuntimeError> {
    const KIND: &str = "fs-root-read-regular";
    const HARD_MAX_BYTES: i64 = 16_777_216;

    if !(0..=HARD_MAX_BYTES).contains(&max_bytes) {
        return Err(RuntimeError::new(
            KIND,
            format!("max_bytes must be between 0 and {HARD_MAX_BYTES}"),
        )
        .with_span(span));
    }
    let max_bytes = usize::try_from(max_bytes).map_err(|_| {
        RuntimeError::new(KIND, "max_bytes is outside the supported integer range").with_span(span)
    })?;

    let file = root
        .open_with(
            path,
            RootOpenOptions::new()
                .read(true)
                .no_symlinks(true)
                .non_blocking(true),
        )
        .map_err(|error| RuntimeError::host(KIND, &error).with_span(span))?;
    let metadata = file
        .metadata()
        .map_err(|error| RuntimeError::host(KIND, &error).with_span(span))?;
    if !metadata.is_file() {
        return Err(RuntimeError::new(
            "not-regular-file",
            "FsRoot.read_regular path must name a regular file",
        )
        .with_span(span));
    }

    let read_limit = u64::try_from(max_bytes)
        .ok()
        .and_then(|limit| limit.checked_add(1))
        .ok_or_else(|| {
            RuntimeError::new(KIND, "max_bytes cannot be incremented").with_span(span)
        })?;
    let capacity = usize::try_from(metadata.len())
        .map_or(max_bytes, |len| len.min(max_bytes))
        .saturating_add(1);
    let mut data = Vec::with_capacity(capacity);
    file.take(read_limit)
        .read_to_end(&mut data)
        .map_err(|error| RuntimeError::host(KIND, &error).with_span(span))?;
    if data.len() > max_bytes {
        return Err(RuntimeError::new(
            "oversize",
            format!("file exceeds max_bytes of {max_bytes} bytes"),
        )
        .with_span(span));
    }

    Ok(Value::Record(RecordMap::from([
        (K_DATA.clone(), Value::Bytes(data)),
        (K_KIND.clone(), Value::Str(V_KIND_FILE.clone())),
        (K_MODE.clone(), Value::Int(i64::from(metadata.mode()))),
        (K_SIZE.clone(), Value::Int(metadata.len() as i64)),
        (K_UID.clone(), Value::Int(i64::from(metadata.uid()))),
        (K_GID.clone(), Value::Int(i64::from(metadata.gid()))),
        (K_NLINK.clone(), Value::Int(metadata.nlink() as i64)),
        (K_DEV.clone(), Value::Int(metadata.dev() as i64)),
        (K_INO.clone(), Value::Int(metadata.ino() as i64)),
    ])))
}

pub(crate) fn rooted_filesystem_stats(
    root: &Root,
    path: &Path,
    span: Span,
) -> Result<RootFilesystemStats, RuntimeError> {
    rooted_check_path(path, "fs-root-filesystem-stats", span)?;
    let target = match root.open_stat_target(path) {
        Ok(target) => target,
        Err(error) => return Ok(root_filesystem_stats_failure(error)),
    };
    let stats = match rfs::fstatvfs(&target) {
        Ok(stats) => stats,
        Err(error) => return Ok(root_filesystem_stats_failure(error.into())),
    };
    let block_size = if stats.f_frsize == 0 {
        stats.f_bsize
    } else {
        stats.f_frsize
    };
    if block_size == 0 {
        return Ok(root_filesystem_stats_malformed("invalid_block_size"));
    }
    let Some(total_bytes) = stats.f_blocks.checked_mul(block_size) else {
        return Ok(root_filesystem_stats_range_failure());
    };
    let Some(free_bytes) = stats.f_bfree.checked_mul(block_size) else {
        return Ok(root_filesystem_stats_range_failure());
    };
    let Some(available_bytes) = stats.f_bavail.checked_mul(block_size) else {
        return Ok(root_filesystem_stats_range_failure());
    };
    let Some(used_bytes) = total_bytes.checked_sub(free_bytes) else {
        return Ok(root_filesystem_stats_malformed(
            "free_blocks_exceed_total_blocks",
        ));
    };
    let (Ok(total_bytes), Ok(used_bytes), Ok(available_bytes), Ok(block_size_bytes)) = (
        i64::try_from(total_bytes),
        i64::try_from(used_bytes),
        i64::try_from(available_bytes),
        i64::try_from(block_size),
    ) else {
        return Ok(root_filesystem_stats_range_failure());
    };
    Ok(RootFilesystemStats {
        state: "observed",
        total_bytes: Some(total_bytes),
        used_bytes: Some(used_bytes),
        available_bytes: Some(available_bytes),
        block_size_bytes: Some(block_size_bytes),
        errno: None,
        error_kind: None,
    })
}

fn root_filesystem_stats_failure(error: std::io::Error) -> RootFilesystemStats {
    let (state, error_kind) = match error.kind() {
        ErrorKind::NotFound => ("absent", "not_found"),
        ErrorKind::PermissionDenied => ("permission_denied", "permission_denied"),
        ErrorKind::Interrupted => ("read_failure", "interrupted"),
        ErrorKind::WouldBlock => ("read_failure", "would_block"),
        ErrorKind::TimedOut => ("read_failure", "timed_out"),
        ErrorKind::InvalidInput => ("read_failure", "invalid_input"),
        ErrorKind::InvalidData => ("read_failure", "invalid_data"),
        ErrorKind::UnexpectedEof => ("read_failure", "unexpected_eof"),
        ErrorKind::OutOfMemory => ("read_failure", "out_of_memory"),
        _ => ("read_failure", "other"),
    };
    RootFilesystemStats {
        state,
        total_bytes: None,
        used_bytes: None,
        available_bytes: None,
        block_size_bytes: None,
        errno: error.raw_os_error().map(i64::from),
        error_kind: Some(error_kind),
    }
}

fn root_filesystem_stats_range_failure() -> RootFilesystemStats {
    RootFilesystemStats {
        state: "range_failure",
        total_bytes: None,
        used_bytes: None,
        available_bytes: None,
        block_size_bytes: None,
        errno: None,
        error_kind: Some("counter_out_of_range"),
    }
}

fn root_filesystem_stats_malformed(error_kind: &'static str) -> RootFilesystemStats {
    RootFilesystemStats {
        state: "malformed",
        total_bytes: None,
        used_bytes: None,
        available_bytes: None,
        block_size_bytes: None,
        errno: None,
        error_kind: Some(error_kind),
    }
}

fn root_read_failure(error: std::io::Error, data: Option<Vec<u8>>) -> RootReadResult {
    let (state, error_kind) = match error.kind() {
        ErrorKind::NotFound => ("absent", "not_found"),
        ErrorKind::PermissionDenied => ("permission_denied", "permission_denied"),
        ErrorKind::Interrupted => ("read_failure", "interrupted"),
        ErrorKind::WouldBlock => ("read_failure", "would_block"),
        ErrorKind::TimedOut => ("read_failure", "timed_out"),
        ErrorKind::InvalidInput => ("read_failure", "invalid_input"),
        ErrorKind::InvalidData => ("read_failure", "invalid_data"),
        ErrorKind::UnexpectedEof => ("read_failure", "unexpected_eof"),
        ErrorKind::OutOfMemory => ("read_failure", "out_of_memory"),
        _ => ("read_failure", "other"),
    };
    RootReadResult {
        state,
        data,
        errno: error.raw_os_error().map(i64::from),
        error_kind: Some(error_kind),
        truncated: false,
    }
}

pub(crate) fn rooted_read(root: &Root, path: &Path, span: Span) -> Result<Vec<u8>, RuntimeError> {
    let mut file = rooted_open_file(root, path, RootedOpenMode::Read, "fs-root-read", span)?;
    refuse_special_file(&file, "FsRoot read", "fs-root-read", span)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| RuntimeError::host("fs-root-read", &error).with_span(span))?;
    Ok(bytes)
}

const ROOT_CHUNK_BYTES: usize = 64 * 1024;

pub(crate) fn rooted_read_chunks(
    root: &Root,
    path: &Path,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    let file = root
        .open_with(path, RootOpenOptions::new().read(true).non_blocking(true))
        .map_err(|error| RuntimeError::host("fs-root-read", &error).with_span(span))?;
    let metadata = file
        .metadata()
        .map_err(|error| RuntimeError::host("fs-root-read", &error).with_span(span))?;
    if !metadata.is_file() {
        return Err(RuntimeError::new(
            "not-regular-file",
            "FsRoot.read_chunks path must name a regular file",
        )
        .with_span(span));
    }
    Ok(StreamValue::from_live("FsRoot.read_chunks", RootFileChunks { file }))
}

struct RootFileChunks {
    file: std::fs::File,
}

impl LiveStream for RootFileChunks {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        let mut chunk = vec![0; ROOT_CHUNK_BYTES];
        loop {
            match self.file.read(&mut chunk) {
                Ok(0) => return Ok(None),
                Ok(count) => {
                    chunk.truncate(count);
                    return Ok(Some(Value::Bytes(chunk)));
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    return Err(RuntimeError::host("fs-root-read", &error).with_span(span));
                }
            }
        }
    }
}

pub(crate) fn rooted_write(
    root: &Root,
    path: &Path,
    data: &[u8],
    span: Span,
) -> Result<(), RuntimeError> {
    let file = rooted_open_file(
        root,
        path,
        RootedOpenMode::WriteTruncate,
        "fs-root-write",
        span,
    )?;
    write_whole_file(&file, data, "fs-root-write", span)
}

/// Names the path an I/O failure happened at; `std::io::Error` messages do not.
fn name_error_path<T>(shown: &str, result: Result<T, RuntimeError>) -> Result<T, RuntimeError> {
    result.map_err(|mut error| {
        if error.kind.starts_with("fs-") && !error.message.contains(shown) {
            error.message = format!("{shown}: {}", error.message);
        }
        error
    })
}

pub(crate) fn write_path(path: PathBuf, data: &[u8], span: Span) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, write_path_unnamed(path, data, span))
}

pub(crate) fn create_path(path: PathBuf, data: &[u8], span: Span) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, (|| {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)
            .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
        file.write_all(data).map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))
    })())
}

fn write_whole_file(
    file: &std::fs::File,
    data: &[u8],
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    let metadata = file.metadata().map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    if metadata.is_file() {
        refuse_truncation_below_map(file, data.len() as u64, kind, span)?;
    }
    let mut handle = file;
    handle.write_all(data).map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    if metadata.is_file() {
        truncate_checked(file, data.len() as u64, kind, span)?;
    }
    Ok(())
}

fn truncate_regular_to(
    file: &std::fs::File,
    size: u64,
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    let metadata = file.metadata().map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    if metadata.is_file() {
        truncate_checked(file, size, kind, span)
    } else {
        Ok(())
    }
}

fn write_path_unnamed(path: PathBuf, data: &[u8], span: Span) -> Result<(), RuntimeError> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .open(path)
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    write_whole_file(&file, data, "fs-write", span)
}

/// Writes `data` to a file whose permission bits are exactly `mode` before
/// any of the data is in it.
pub(crate) fn write_path_with_mode(
    path: PathBuf,
    data: &[u8],
    mode: i64,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, write_path_with_mode_unnamed(path, data, mode, span))
}

fn write_path_with_mode_unnamed(
    path: PathBuf,
    data: &[u8],
    mode: i64,
    span: Span,
) -> Result<(), RuntimeError> {
    use std::os::unix::fs::OpenOptionsExt;

    let mode = permission_bits(mode, span)?;
    // A new file is created with the mode narrowed by the umask, so it is
    // never wider than asked. The open does not truncate: an existing file
    // keeps its contents until its bits are set, so a failure to set them
    // changes nothing.
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .mode(mode)
        .open(path)
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    // Set on the open file, so the bits land on the file that is written
    // even if the path is renamed meanwhile; this also undoes the umask and
    // replaces an existing file's bits.
    file.set_permissions(std::fs::Permissions::from_mode(mode))
        .map_err(|error| RuntimeError::host("fs-chmod", &error).with_span(span))?;
    write_whole_file(&file, data, "fs-write", span)?;
    // Truncating or writing a file as an unprivileged process clears its
    // set-user-ID and set-group-ID bits, so a mode that has either is set a
    // second time once the data is in. The first set stays: it is what keeps
    // the file closed to anyone the mode excludes while the data is written,
    // and the bits a write clears never widen who may open the file.
    if mode & WRITE_CLEARED_MODE_BITS != 0 {
        file.set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(|error| RuntimeError::host("fs-chmod", &error).with_span(span))?;
    }
    Ok(())
}

/// The set-user-ID and set-group-ID bits, which the system clears from a file
/// when an unprivileged process changes its contents.
const WRITE_CLEARED_MODE_BITS: u32 = 0o6000;

/// The permission bits of a mode argument, which must be `0..=0o7777`.
fn permission_bits(mode: i64, span: Span) -> Result<u32, RuntimeError> {
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-chmod", "mode is out of range").with_span(span));
    }
    Ok(mode as u32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Durability {
    Barrier,
    Full,
}

impl Durability {
    pub(crate) fn from_variant(name: &str) -> Option<Self> {
        match name {
            "Barrier" => Some(Self::Barrier),
            "Full" => Some(Self::Full),
            _ => None,
        }
    }

    pub(crate) fn sync(self, file: &std::fs::File) -> std::io::Result<()> {
        loop {
            match self.sync_once(file) {
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_once(self, file: &std::fs::File) -> std::io::Result<()> {
        let command = match self {
            Self::Barrier => libc::F_BARRIERFSYNC,
            Self::Full => libc::F_FULLFSYNC,
        };
        let descriptor = file.as_raw_fd();
        // SAFETY: F_BARRIERFSYNC and F_FULLFSYNC take no third argument and
        // act only on the descriptor, which `file` keeps open for the call.
        let result = unsafe { libc::fcntl(descriptor, command) };
        if result == -1 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn sync_once(self, file: &std::fs::File) -> std::io::Result<()> {
        match self {
            Self::Barrier | Self::Full => rfs::fsync(file).map_err(std::io::Error::from),
        }
    }
}

/// What `rooted_write_atomic` may replace at its destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AtomicReplace {
    Any,
    RegularOrAbsent,
}

impl AtomicReplace {
    pub(crate) fn parse(text: &str, span: Span) -> Result<Self, RuntimeError> {
        match text {
            "any" => Ok(Self::Any),
            "regular_or_absent" => Ok(Self::RegularOrAbsent),
            other => Err(RuntimeError::new(
                "fs-root-write",
                format!("replace must be \"any\" or \"regular_or_absent\", found \"{other}\""),
            )
            .with_span(span)),
        }
    }
}

enum AtomicDestination {
    Absent,
    Present,
}

fn atomic_destination(
    parent: &Root,
    leaf: &std::ffi::OsStr,
    replace: AtomicReplace,
    span: Span,
) -> Result<AtomicDestination, RuntimeError> {
    let observed = match rfs::statat(parent, leaf, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Some(rfs::FileType::from_raw_mode(stat.st_mode)),
        Err(rustix::io::Errno::NOENT) => None,
        Err(error) => {
            return Err(
                RuntimeError::host("fs-root-write", &std::io::Error::from(error)).with_span(span)
            );
        }
    };
    let (kind, errno) = match observed {
        None => return Ok(AtomicDestination::Absent),
        Some(rfs::FileType::RegularFile) => return Ok(AtomicDestination::Present),
        _ if replace == AtomicReplace::Any => return Ok(AtomicDestination::Present),
        Some(rfs::FileType::Symlink) => ("a symlink", libc::ELOOP),
        Some(rfs::FileType::Directory) => ("a directory", libc::EISDIR),
        Some(_) => ("a special file", libc::EEXIST),
    };
    let error = std::io::Error::from_raw_os_error(errno);
    Err(RuntimeError::new(
        "fs-root-write",
        format!("destination is {kind}, not a regular file: {error}"),
    )
    .with_host_facet(&error)
    .with_span(span))
}

/// Creates the staged file of an atomic write in `parent` under a fresh name of
/// the form `atomic_temp_builder` draws, which is drawn again while it is taken.
fn rooted_create_temp(
    parent: &Root,
    prefix: &OsStr,
    options: &RootOpenOptions,
) -> std::io::Result<(std::fs::File, OsString)> {
    let mut builder = atomic_temp_builder(prefix);
    // The caller removes the file itself when its write fails.
    builder.disable_cleanup(true);
    let staged = create_temp(&builder, Path::new("."), |candidate| {
        let name = candidate.file_name().expect("a generated path has a final component");
        parent.open_with(Path::new(name), options)
    })?;
    let name = staged.path().file_name().expect("a generated path has a final component").to_os_string();
    Ok((staged.into_parts().0, name))
}

/// Replaces `path` below `root` with `data` through a temporary beside it.
///
/// The data and the temporary's metadata reach the disk before the rename, and
/// the parent directory is synchronized after it, so a crash leaves the old
/// content or the new and a stray temporary at worst. `mode`, when given, is
/// the exact permission set of the result. `RegularOrAbsent` refuses a
/// destination that is a symlink, directory or special file; the check and
/// the rename are separate steps, so a concurrent writer to the directory can
/// still swap the destination in between unless the caller serializes writers.
pub(crate) fn rooted_write_atomic(
    root: &Root,
    path: &Path,
    data: &[u8],
    mode: Option<u32>,
    replace: AtomicReplace,
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    let (parent, leaf) = rooted_parent_root_and_leaf(root, path, "fs-root-write", span)?;
    let mut options = RootOpenOptions::new();
    options.write(true).create_new(true);
    if let Some(mode) = mode {
        options.mode(mode);
    }
    let prefix = atomic_temp_prefix(&leaf);
    let (mut temp, temp_name) = rooted_create_temp(&parent, &prefix, &options)
        .map_err(|error| RuntimeError::host("fs-root-write", &error).with_span(span))?;
    let discard = |error: RuntimeError| {
        let _ = rooted_remove_at(&parent, &temp_name, false);
        error
    };
    let host = |error: std::io::Error| discard(RuntimeError::host("fs-root-write", &error).with_span(span));
    temp.write_all(data).map_err(host)?;
    if let Some(mode) = mode {
        rooted_set_mode_file(&temp, mode).map_err(host)?;
    }
    durability.sync(&temp).map_err(host)?;
    drop(temp);
    let destination = atomic_destination(&parent, &leaf, replace, span).map_err(discard)?;
    let renamed = match (destination, replace) {
        #[cfg(target_os = "linux")]
        (AtomicDestination::Absent, AtomicReplace::RegularOrAbsent) => {
            rfs::renameat_with(&parent, &temp_name, &parent, &leaf, rfs::RenameFlags::NOREPLACE)
                .map_err(std::io::Error::from)
        }
        _ => rooted_rename_at(&parent, &temp_name, &parent, &leaf),
    };
    renamed.map_err(host)?;
    parent
        .open_file(Path::new("."))
        .and_then(|directory| durability.sync(&directory))
        .map_err(|error| RuntimeError::host("fs-root-write", &error).with_span(span))
}

pub(crate) fn rooted_metadata(root: &Root, path: &Path, span: Span) -> Result<Value, RuntimeError> {
    let file = rooted_open_file(root, path, RootedOpenMode::Read, "fs-root-stat", span)?;
    let metadata = file
        .metadata()
        .map_err(|error| RuntimeError::host("fs-root-stat", &error).with_span(span))?;
    fs_entry_record(path, &metadata).map_err(|error| error.with_span(span))
}

pub(crate) fn rooted_exists(
    root: &Root,
    path: &Path,
    follow_symlinks: bool,
    span: Span,
) -> Result<bool, RuntimeError> {
    let looked_up = if follow_symlinks {
        root.open_stat_target(path).map(drop)
    } else {
        stat_root_entry(root, path, false).map(drop)
    };
    match looked_up {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(RuntimeError::host("fs-root-exists", &error).with_span(span)),
    }
}

pub(crate) fn rooted_mkdir(
    root: &Root,
    path: &Path,
    mode: Option<i64>,
    parents: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    if let Some(mode) = mode
        && !(0..=0o7777).contains(&mode)
    {
        return Err(RuntimeError::new("fs-root-mkdir", "mode is out of range").with_span(span));
    }
    let mode = mode.map(|mode| mode as u32);
    if parents {
        return rooted_create_dir_all(root, path, mode, "fs-root-mkdir", span);
    }
    let (parent, leaf) = rooted_parent_root_and_leaf(root, path, "fs-root-mkdir", span)?;
    rooted_mkdir_at(&parent, &leaf, mode.unwrap_or(DEFAULT_DIRECTORY_MODE))
        .map_err(|error| RuntimeError::host("fs-root-mkdir", &error).with_span(span))?;
    let Some(mode) = mode else {
        return Ok(());
    };
    let created = parent
        .open_dir(Path::new(&leaf))
        .map_err(|error| RuntimeError::host("fs-root-mkdir", &error).with_span(span))?;
    rooted_set_mode(&created, mode)
        .map_err(|error| RuntimeError::host("fs-root-mkdir", &error).with_span(span))
}

/// The mode a directory is created with when the caller gives none; the
/// process umask narrows it, as it does for `mkdir(2)`.
const DEFAULT_DIRECTORY_MODE: u32 = 0o777;

pub(crate) fn rooted_readlink(
    root: &Root,
    path: &Path,
    span: Span,
) -> Result<PathBuf, RuntimeError> {
    let (parent, leaf) = rooted_parent_root_and_leaf(root, path, "fs-root-readlink", span)?;
    rooted_readlink_at(&parent, &leaf)
        .map_err(|error| RuntimeError::host("fs-root-readlink", &error).with_span(span))
}

pub(crate) fn rooted_readlink_result(
    root: &Root,
    path: &Path,
    span: Span,
) -> Result<RootReadlinkResult, RuntimeError> {
    rooted_check_path(path, "fs-root-readlink-result", span)?;
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::ParentDir if depth == 0 => {
                return Err(RuntimeError::new(
                    "fs-root-readlink-result",
                    "rooted path cannot escape the root",
                )
                .with_span(span));
            }
            Component::ParentDir => depth -= 1,
            _ => {}
        }
    }
    let Some(leaf) = path.file_name() else {
        return Err(RuntimeError::new(
            "fs-root-readlink-result",
            "path must name an entry below the root",
        )
        .with_span(span));
    };
    let parent = match root.open_dir(rooted_parent_path(path)) {
        Ok(parent) => parent,
        Err(error) => return Ok(root_readlink_failure(error)),
    };
    match rooted_readlink_at(&parent, leaf) {
        Ok(target) => Ok(RootReadlinkResult {
            state: "observed",
            target: Some(target),
            errno: None,
            error_kind: None,
        }),
        Err(error) => Ok(root_readlink_failure(error)),
    }
}

fn root_readlink_failure(error: std::io::Error) -> RootReadlinkResult {
    let (state, error_kind) = match error.kind() {
        ErrorKind::NotFound => ("absent", "not_found"),
        ErrorKind::PermissionDenied => ("permission_denied", "permission_denied"),
        ErrorKind::Interrupted => ("read_failure", "interrupted"),
        ErrorKind::WouldBlock => ("read_failure", "would_block"),
        ErrorKind::TimedOut => ("read_failure", "timed_out"),
        ErrorKind::InvalidInput => ("read_failure", "invalid_input"),
        ErrorKind::InvalidData => ("read_failure", "invalid_data"),
        ErrorKind::UnexpectedEof => ("read_failure", "unexpected_eof"),
        ErrorKind::OutOfMemory => ("read_failure", "out_of_memory"),
        _ => ("read_failure", "other"),
    };
    RootReadlinkResult {
        state,
        target: None,
        errno: error.raw_os_error().map(i64::from),
        error_kind: Some(error_kind),
    }
}

pub(crate) fn rooted_symlink(
    root: &Root,
    target: &Path,
    path: &Path,
    parents: bool,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let parent_path = rooted_parent_path(path);
    if parents {
        rooted_create_dir_all(root, parent_path, None, "fs-root-symlink", span)?;
    }
    let (parent, leaf) = rooted_parent_root_and_leaf(root, path, "fs-root-symlink", span)?;
    if overwrite {
        let _ = rooted_remove_at(&parent, &leaf, false);
    }
    match rooted_symlink_at(&parent, target, &leaf) {
        Ok(()) => Ok(()),
        Err(error) => {
            // Idempotent re-install: a prior install already created this
            // symlink pointing at the same target. Treat that as success so
            // package re-installs don't require callers to pre-clear every
            // symlink. Any other EEXIST (different target, or a non-symlink
            // entry) still surfaces as the original error below.
            if error.kind() == std::io::ErrorKind::AlreadyExists
                && rooted_readlink_at(&parent, &leaf).ok() == Some(target.to_path_buf())
            {
                Ok(())
            } else {
                Err(RuntimeError::host("fs-root-symlink", &error).with_span(span))
            }
        }
    }
}

pub(crate) fn rooted_chmod(
    root: &Root,
    path: &Path,
    mode: i64,
    span: Span,
) -> Result<(), RuntimeError> {
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-root-chmod", "mode is out of range").with_span(span));
    }
    let file = rooted_open_file(root, path, RootedOpenMode::Read, "fs-root-chmod", span)?;
    rooted_set_mode_file(&file, mode as u32)
        .map_err(|error| RuntimeError::host("fs-root-chmod", &error).with_span(span))
}

pub(crate) fn rooted_rename(
    root: &Root,
    from: &Path,
    to: &Path,
    replace: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    rooted_check_path(from, "fs-root-rename", span)?;
    rooted_check_path(to, "fs-root-rename", span)?;
    let mode = if replace {
        xsh_root::RenameMode::Replace
    } else {
        xsh_root::RenameMode::NoReplace
    };
    root.rename(from, to, mode)
        .map_err(|error| RuntimeError::host("fs-root-rename", &error).with_span(span))
}

pub(crate) fn rooted_fsync(
    root: &Root,
    path: &Path,
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    let host = |error: std::io::Error| RuntimeError::host("fs-root-fsync", &error).with_span(span);
    let path = if path.as_os_str() == "." { path } else { rooted_check_path(path, "fs-root-fsync", span).map(|()| path)? };
    match root.metadata(path).map_err(host)?.kind {
        xsh_root::FileKind::Directory => {
            root.open_directory_handle(path)
                .and_then(|directory| directory.open_readable_dir("."))
                .and_then(|directory| durability.sync(&directory))
                .map_err(host)
        }
        xsh_root::FileKind::File => root
            .open_with(
                path,
                RootOpenOptions::new().read(true).no_symlinks(true).non_blocking(true),
            )
            .and_then(|file| durability.sync(&file))
            .map_err(host),
        _ => Err(RuntimeError::new("fs-root-fsync", "only a regular file or directory can be synchronized")
            .with_span(span)),
    }
}

pub(crate) fn rooted_syncfs(root: &Root, span: Span) -> Result<(), RuntimeError> {
    let host = |error: std::io::Error| RuntimeError::host("fs-root-syncfs", &error).with_span(span);
    let directory = root.open_readable_dir(".").map_err(host)?;
    #[cfg(target_os = "linux")]
    {
        rfs::syncfs(&directory).map_err(|error| host(error.into()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = directory;
        Err(host(rustix::io::Errno::NOTSUP.into()))
    }
}

pub(crate) fn rooted_command_executable(
    root: &Root,
    path: &Path,
    span: Span,
) -> Result<crate::runtime::process::RootedExecutable, RuntimeError> {
    const KIND: &str = "fs-root-command";
    rooted_check_path(path, KIND, span)?;
    #[cfg(target_os = "linux")]
    {
        let host = |error: std::io::Error| RuntimeError::host(KIND, &error).with_span(span);
        let target = root.open_stat_target(path).map_err(host)?;
        let metadata = target.metadata().map_err(host)?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err(RuntimeError::new(
                "not-executable",
                "FsRoot.command path must name an executable regular file",
            )
            .with_span(span));
        }
        let contents = std::fs::File::open(format!("/proc/self/fd/{}", target.as_raw_fd()))
            .map_err(host)?;
        let mut magic = [0_u8; 2];
        match std::os::unix::fs::FileExt::read_exact_at(&contents, &mut magic, 0) {
            Ok(()) if magic == *b"#!" => {
                return Err(RuntimeError::new(
                    "interpreted-executable",
                    "FsRoot.command refuses an interpreter script, whose interpreter the kernel would resolve by host path",
                )
                .with_span(span));
            }
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => {}
            Err(error) => return Err(host(error)),
        }
        let above_standard_streams =
            rustix::io::fcntl_dupfd_cloexec(&target, 3).map_err(|error| host(error.into()))?;
        Ok(crate::runtime::process::RootedExecutable::new(above_standard_streams))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = root;
        Err(RuntimeError::new(
            "unsupported-platform",
            "FsRoot.command is only available on Linux",
        )
        .with_span(span))
    }
}

pub(crate) fn rooted_install_file(
    source_root: &Root,
    source: &Path,
    dest_root: &Root,
    dest: &Path,
    options: RootedInstallOptions,
) -> Result<(), RuntimeError> {
    rooted_install(source_root, source, dest_root, dest, options, None)
}

pub(crate) fn rooted_install_file_sha256(
    source_root: &Root,
    source: &Path,
    dest_root: &Root,
    dest: &Path,
    options: RootedInstallOptions,
) -> Result<crate::runtime::value::DigestValue, RuntimeError> {
    let mut digest = sha2::Sha256::default();
    rooted_install(source_root, source, dest_root, dest, options, Some(&mut digest))?;
    Ok(crate::modules::hash::digest_value(
        crate::modules::hash::HashAlgorithm::Sha256,
        sha2::Digest::finalize(digest).as_slice(),
    ))
}

struct DigestingWriter<'a, W> {
    inner: W,
    digest: Option<&'a mut sha2::Sha256>,
}

impl<W: Write> Write for DigestingWriter<'_, W> {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buffer)?;
        if let Some(digest) = self.digest.as_deref_mut() {
            sha2::Digest::update(digest, &buffer[..written]);
        }
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn rooted_install(
    source_root: &Root,
    source: &Path,
    dest_root: &Root,
    dest: &Path,
    options: RootedInstallOptions,
    digest: Option<&mut sha2::Sha256>,
) -> Result<(), RuntimeError> {
    let RootedInstallOptions {
        mode,
        parents,
        overwrite,
        span,
    } = options;
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-root-install", "mode is out of range").with_span(span));
    }
    let mut input = rooted_open_file(
        source_root,
        source,
        RootedOpenMode::Read,
        "fs-root-install",
        span,
    )?;
    refuse_special_file(&input, "fs.root_install_file source", "fs-root-install", span)?;
    let parent_path = rooted_parent_path(dest);
    if parents {
        rooted_create_dir_all(dest_root, parent_path, None, "fs-root-install", span)?;
    }
    let (parent, leaf) = rooted_parent_root_and_leaf(dest_root, dest, "fs-root-install", span)?;
    let host = |error: std::io::Error| RuntimeError::host("fs-root-install", &error).with_span(span);
    let mut stage_options = RootOpenOptions::new();
    stage_options.write(true).create_new(true).no_symlinks(true).mode(0o600);
    let prefix = atomic_temp_prefix(&leaf);
    let (mut output, staged) = rooted_create_temp(&parent, &prefix, &stage_options).map_err(host)?;
    let published = std::io::copy(&mut input, &mut DigestingWriter { inner: &mut output, digest })
        .and_then(|_| rooted_set_mode_file(&output, mode as u32))
        .and_then(|()| {
            parent.rename(
                Path::new(&staged),
                Path::new(&leaf),
                if overwrite {
                    xsh_root::RenameMode::Replace
                } else {
                    xsh_root::RenameMode::NoReplace
                },
            )
        });
    published.map_err(|error| {
        let _ = rooted_remove_at(&parent, &staged, false);
        host(error)
    })
}

pub(crate) fn rooted_remove(
    root: &Root,
    path: &Path,
    dir: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let (parent, leaf) = rooted_parent_root_and_leaf(root, path, "fs-root-remove", span)?;
    rooted_remove_at(&parent, &leaf, dir)
        .map_err(|error| RuntimeError::host("fs-root-remove", &error).with_span(span))
}

enum RootedOpenMode {
    Read,
    WriteTruncate,
}

fn refuse_special_file(
    file: &std::fs::File,
    operation: &str,
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    let file_type = file
        .metadata()
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?
        .file_type();
    if file_type.is_file() || file_type.is_dir() {
        return Ok(());
    }
    Err(RuntimeError::new(
        "not-regular-file",
        format!("{operation} path must name a regular file"),
    )
    .with_span(span))
}

fn rooted_open_file(
    root: &Root,
    path: &Path,
    mode: RootedOpenMode,
    kind: &'static str,
    span: Span,
) -> Result<std::fs::File, RuntimeError> {
    let mut options = RootOpenOptions::new();
    match mode {
        RootedOpenMode::Read => {
            options.read(true).non_blocking(true);
        }
        RootedOpenMode::WriteTruncate => {
            options.write(true).create(true);
        }
    }
    root.open_with(path, &options)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}

fn rooted_check_path(path: &Path, kind: &'static str, span: Span) -> Result<(), RuntimeError> {
    if path.as_os_str().is_empty() {
        return Err(RuntimeError::new(kind, "rooted path cannot be empty").with_span(span));
    }
    if path.is_absolute() {
        return Err(RuntimeError::new(kind, "rooted path cannot be absolute").with_span(span));
    }
    CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        RuntimeError::new(kind, "rooted path cannot contain an embedded NUL byte").with_span(span)
    })?;
    Ok(())
}

fn rooted_parent_root_and_leaf(
    root: &Root,
    path: &Path,
    kind: &'static str,
    span: Span,
) -> Result<(Root, OsString), RuntimeError> {
    rooted_check_path(path, kind, span)?;
    let Some(leaf) = path.file_name() else {
        return Err(
            RuntimeError::new(kind, "path must name an entry below the root").with_span(span),
        );
    };
    let parent_path = rooted_parent_path(path);
    let parent = root
        .open_dir(parent_path)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    Ok((parent, leaf.to_os_string()))
}

fn rooted_parent_path(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn rooted_create_dir_all(
    root: &Root,
    path: &Path,
    mode: Option<u32>,
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    rooted_check_path(path, kind, span)?;
    let mut prefix = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => continue,
            Component::ParentDir => prefix.push(component.as_os_str()),
            Component::Normal(name) => prefix.push(name),
            Component::RootDir | Component::Prefix(_) => {
                unreachable!("absolute paths were rejected")
            }
        }
        match root.open_dir(&prefix) {
            Ok(_) => continue,
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(RuntimeError::host(kind, &error).with_span(span)),
        }
        let parent_path = rooted_parent_path(&prefix);
        let parent = root
            .open_dir(parent_path)
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
        let leaf = prefix
            .file_name()
            .expect("normal component has a file name");
        match rooted_mkdir_at(&parent, leaf, mode.unwrap_or(DEFAULT_DIRECTORY_MODE)) {
            Ok(()) => {}
            // Another process created the name first. A directory is accepted
            // as one that was there from the start; anything else is refused.
            Err(error) if error.kind() == ErrorKind::AlreadyExists && root.open_dir(&prefix).is_ok() => continue,
            Err(error) => return Err(RuntimeError::host(kind, &error).with_span(span)),
        }
        let Some(mode) = mode else {
            continue;
        };
        let created = parent
            .open_dir(leaf)
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
        rooted_set_mode(&created, mode)
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    }
    Ok(())
}

fn rooted_mkdir_at(parent: &Root, leaf: &std::ffi::OsStr, mode: u32) -> std::io::Result<()> {
    rfs::mkdirat(parent, leaf, rfs::Mode::from_raw_mode(mode as rfs::RawMode))
        .map_err(std::io::Error::from)
}

fn rooted_remove_at(parent: &Root, leaf: &std::ffi::OsStr, dir: bool) -> std::io::Result<()> {
    let flags = if dir {
        AtFlags::REMOVEDIR
    } else {
        AtFlags::empty()
    };
    rfs::unlinkat(parent, leaf, flags).map_err(std::io::Error::from)
}

fn rooted_rename_at(
    old_parent: &Root,
    old_leaf: &std::ffi::OsStr,
    new_parent: &Root,
    new_leaf: &std::ffi::OsStr,
) -> std::io::Result<()> {
    rfs::renameat(old_parent, old_leaf, new_parent, new_leaf).map_err(std::io::Error::from)
}

fn rooted_readlink_at(parent: &Root, leaf: &std::ffi::OsStr) -> std::io::Result<PathBuf> {
    let target = rfs::readlinkat(parent, leaf, Vec::new()).map_err(std::io::Error::from)?;
    Ok(PathBuf::from(OsString::from_vec(target.into_bytes())))
}

fn rooted_symlink_at(parent: &Root, target: &Path, leaf: &std::ffi::OsStr) -> std::io::Result<()> {
    rfs::symlinkat(target, parent, leaf).map_err(std::io::Error::from)
}

fn rooted_set_mode(root: &Root, mode: u32) -> std::io::Result<()> {
    // Linux roots are O_PATH handles. Reopen the already confined directory
    // through its own handle so fchmod gets a readable fd without a name race.
    let directory = root.open_file(Path::new("."))?;
    rooted_set_mode_file(&directory, mode)
}

fn rooted_set_mode_file(file: &std::fs::File, mode: u32) -> std::io::Result<()> {
    rfs::fchmod(file, rfs::Mode::from_raw_mode(mode as rfs::RawMode)).map_err(std::io::Error::from)
}

fn unix_time_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

#[derive(Clone)]
struct MountSource {
    filesystem: String,
    mounted_on: PathBuf,
    fstype: String,
    /// The `st_dev` of files on this mount.
    device: u64,
    #[cfg(target_os = "linux")]
    mount_id: Option<u64>,
}

fn df_capacity_percent(used_1k: u64, available_1k: u64) -> u64 {
    let denominator = used_1k.saturating_add(available_1k);
    if denominator == 0 {
        return 0;
    }

    used_1k.saturating_mul(100).saturating_add(denominator - 1) / denominator
}

/// Which entry kinds `fs.walk`/`fs.files`/`fs.dirs` emit. Every kind is still
/// *traversed* (directories are descended regardless); this only gates which
/// records leave the producer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WalkEmit {
    All,
    Files,
    Dirs,
}

#[derive(Clone)]
struct WalkExtFilter {
    exts: WalkExts,
    include_no_ext: bool,
}

#[derive(Clone)]
enum WalkExts {
    Linear(Arc<Vec<Vec<u8>>>),
    Hashed(Arc<FxHashSet<Vec<u8>>>),
}

impl WalkExtFilter {
    fn new(exts: Vec<String>) -> Option<Self> {
        if exts.is_empty() {
            return None;
        }
        let include_no_ext = exts.iter().any(String::is_empty);
        let exts = exts
            .into_iter()
            .filter(|ext| !ext.is_empty())
            .map(String::into_bytes)
            .collect::<Vec<_>>();
        let exts = if exts.len() > 8 {
            WalkExts::Hashed(Arc::new(exts.into_iter().collect()))
        } else {
            WalkExts::Linear(Arc::new(exts))
        };
        Some(Self {
            exts,
            include_no_ext,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        let Some(ext) = path.extension() else {
            return self.include_no_ext;
        };
        let ext = ext.as_bytes();
        match &self.exts {
            WalkExts::Linear(exts) => exts.iter().any(|candidate| candidate.as_slice() == ext),
            WalkExts::Hashed(exts) => exts.contains(ext),
        }
    }
}

fn walk_root_type(root: &Path) -> std::io::Result<std::fs::FileType> {
    std::fs::symlink_metadata(root).map(|metadata| metadata.file_type())
}

/// Walk `root` as a lazy [`LiveStream`]: one record is produced per `next()` so
/// a downstream `where`/`take` only pays for the entries it actually pulls.
/// Only the root `symlink_metadata` is eager — it is the one error that must
/// surface before any items are seen, matching the old behavior of failing fast
/// on a missing root.
pub(crate) fn walk_filesystem(
    root: PathBuf,
    gitignore: bool,
    stat: bool,
    hidden: bool,
    emit: WalkEmit,
    exts: Vec<String>,
    ignore_names: Option<Vec<String>>,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    if ignore_names.iter().flatten().any(|name| name.is_empty() || matches!(name.as_str(), "." | "..") || name.contains(['/', '\0'])) {
        return Err(RuntimeError::new("fs-walk", "expected ignore file basenames").with_span(span));
    }
    walk_root_type(&root)
        .map_err(|error| RuntimeError::host("fs-walk", &error).with_span(span))?;
    let ext_filter = WalkExtFilter::new(exts);
    let spec = WalkSpec {
        root,
        gitignore,
        stat,
        hidden,
        emit,
        ext_filter,
        ignore_names,
        span,
    };
    Ok(StreamValue::from_live(
        "fs.walk",
        IgnoreWalkStream::Pending(spec),
    ))
}

pub(crate) fn list_filesystem(
    root: PathBuf,
    stat: bool,
    ordered: bool,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    let shown = root.display().to_string();
    name_error_path(&shown, list_filesystem_unnamed(root, stat, ordered, span))
}

fn list_filesystem_unnamed(
    root: PathBuf,
    stat: bool,
    ordered: bool,
    span: Span,
) -> Result<StreamValue, RuntimeError> {
    let read_dir = std::fs::read_dir(&root)
        .map_err(|error| RuntimeError::host("fs-ls", &error).with_span(span))?;
    if !ordered {
        return Ok(StreamValue::from_live(
            "fs.children",
            DirectDirectoryStream {
                entries: read_dir,
                stat,
                span,
            },
        ));
    }
    let mut children = read_dir
        .map(|entry| entry.map(|entry| (entry.path(), entry)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| RuntimeError::host("fs-ls", &error).with_span(span))?;
    if ordered {
        children.sort_unstable_by(|(left, _), (right, _)| {
            left.as_os_str()
                .as_bytes()
                .cmp(right.as_os_str().as_bytes())
        });
    }
    let mut items = Vec::with_capacity(children.len());
    for (path, entry) in children {
        let Some(value) = direct_directory_entry_value(entry, path, stat, span)? else {
            continue;
        };
        items.push(StreamItem {
            value,
            index: items.len(),
            source_span: None,
        });
    }
    Ok(StreamValue::from_items(items))
}

struct DirectDirectoryStream {
    entries: std::fs::ReadDir,
    stat: bool,
    span: Span,
}

impl LiveStream for DirectDirectoryStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            let Some(entry) = self.entries.next() else {
                return Ok(None);
            };
            let entry =
                entry.map_err(|error| RuntimeError::host("fs-ls", &error).with_span(self.span))?;
            let path = entry.path();
            if let Some(value) = direct_directory_entry_value(entry, path, self.stat, self.span)? {
                return Ok(Some(value));
            }
        }
    }
}

/// The listed entry as a value, or `None` when it left the directory between
/// `readdir` and its own lookup; any other failure names the entry.
fn direct_directory_entry_value(
    entry: std::fs::DirEntry,
    path: PathBuf,
    stat: bool,
    span: Span,
) -> Result<Option<Value>, RuntimeError> {
    let entry_error = |path: &Path, error: std::io::Error| {
        let shown = path.display().to_string();
        let failure = Err(RuntimeError::host("fs-ls", &error).with_span(span));
        name_error_path::<()>(&shown, failure).unwrap_err()
    };
    if stat {
        return match std::fs::symlink_metadata(&path) {
            Ok(metadata) => fs_entry_record(&path, &metadata).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(entry_error(&path, error)),
        };
    }
    match entry.file_type() {
        Ok(file_type) => Ok(Some(Value::FsEntry(FsEntryValue::new(path, file_type)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(entry_error(&path, error)),
    }
}

pub(crate) fn disk_usage(path: PathBuf, span: Span) -> Result<i64, RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, disk_usage_unnamed(path, span))
}

fn disk_usage_unnamed(path: PathBuf, span: Span) -> Result<i64, RuntimeError> {
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|error| RuntimeError::host("fs-du", &error).with_span(span))?;
    let mut size = metadata.len() as i64;
    if metadata.file_type().is_dir() {
        let children = std::fs::read_dir(&path)
            .map_err(|error| RuntimeError::host("fs-du", &error).with_span(span))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| RuntimeError::host("fs-du", &error).with_span(span))?;
        for child in children {
            size += disk_usage(child, span)?;
        }
    }
    Ok(size)
}

pub(crate) fn metadata(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, metadata_unnamed(path, span))
}

fn metadata_unnamed(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let metadata = std::fs::symlink_metadata(&path)
        .map_err(|error| RuntimeError::host("fs-metadata", &error).with_span(span))?;
    fs_entry_record(&path, &metadata).map_err(|error| error.with_span(span))
}

/// The kinds a path can be asked about directly.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PathKind {
    Dir,
    File,
    Symlink,
}

/// Whether the path itself is of the kind: the answer `metadata` gives in
/// its `kind` field, from the same lookup and with the same failure, so a
/// symlink is not followed and a missing path is an error.
pub(crate) fn path_is_kind(
    path: PathBuf,
    kind: PathKind,
    span: Span,
) -> Result<bool, RuntimeError> {
    let shown = path.display().to_string();
    let found = std::fs::symlink_metadata(&path)
        .map(|metadata| {
            let file_type = metadata.file_type();
            match kind {
                PathKind::Dir => file_type.is_dir(),
                PathKind::File => file_type.is_file(),
                PathKind::Symlink => file_type.is_symlink(),
            }
        })
        .map_err(|error| RuntimeError::host("fs-metadata", &error).with_span(span));
    name_error_path(&shown, found)
}

/// A `cd` target follows symlinks, unlike the public `Path.metadata` entry.
pub(crate) fn cd_target_is_dir(path: &Path) -> std::io::Result<bool> {
    std::fs::metadata(path).map(|metadata| metadata.is_dir())
}

pub(crate) fn exists(
    path: PathBuf,
    follow_symlinks: bool,
    span: Span,
) -> Result<bool, RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, exists_unnamed(path, follow_symlinks, span))
}

fn exists_unnamed(path: PathBuf, follow_symlinks: bool, span: Span) -> Result<bool, RuntimeError> {
    let looked_up = if follow_symlinks {
        std::fs::metadata(&path)
    } else {
        std::fs::symlink_metadata(&path)
    };
    match looked_up {
        Ok(_) => Ok(true),
        Err(error)
            if error.kind() == ErrorKind::NotFound
                || (follow_symlinks && error.raw_os_error() == Some(libc::ELOOP)) =>
        {
            Ok(false)
        }
        Err(error) => Err(RuntimeError::host("fs-exists", &error).with_span(span)),
    }
}

pub(crate) fn resolve_path(path: PathBuf, span: Span) -> Result<PathValue, RuntimeError> {
    let resolved = std::fs::canonicalize(path)
        .map_err(|error| RuntimeError::host("path-resolve", &error).with_span(span))?;
    PathValue::new(path_bytes(&resolved)).map_err(|error| error.with_span(span))
}

// This is a convenience for a path planned for later creation, not an
// atomic filesystem or containment check. Do not infer missing from failures
// other than NotFound, or guess what an existing dangling symlink meant.
pub(crate) fn resolve_path_lenient(path: PathBuf, span: Span) -> Result<PathValue, RuntimeError> {
    let host_error = |error| RuntimeError::host("path-resolve", &error).with_span(span);
    let mut head = path.as_path();
    let mut suffix = Vec::new();
    loop {
        match std::fs::canonicalize(head) {
            Ok(mut base) => {
                for name in suffix.into_iter().rev() {
                    base.push(name);
                }
                return PathValue::new(path_bytes(&base)).map_err(|error| error.with_span(span));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                match std::fs::symlink_metadata(head) {
                    Ok(_) => return Err(host_error(error)),
                    Err(metadata) if metadata.kind() != ErrorKind::NotFound => {
                        return Err(host_error(metadata));
                    }
                    Err(_) => {}
                }
                let (Some(name), Some(parent)) = (head.file_name(), head.parent()) else {
                    return Err(host_error(error));
                };
                suffix.push(name);
                head = parent;
            }
            Err(error) => return Err(host_error(error)),
        }
    }
}

pub(crate) fn filesystem_stats(path: &Path, span: Span) -> Result<FilesystemStats, RuntimeError> {
    let stats = statvfs(path, "fs-statvfs", span)?;
    let block_size = if stats.f_frsize == 0 {
        stats.f_bsize
    } else {
        stats.f_frsize
    };
    let to_k = |blocks: u64| blocks.saturating_mul(block_size) / 1024;
    let blocks_1k = to_k(stats.f_blocks);
    let available_1k = to_k(stats.f_bavail);
    let free_1k = to_k(stats.f_bfree);
    let used_1k = blocks_1k.saturating_sub(free_1k);
    let capacity_percent = df_capacity_percent(used_1k, available_1k);
    Ok(FilesystemStats {
        blocks_1k,
        used_1k,
        available_1k,
        capacity_percent,
    })
}

pub(crate) fn mounts(span: Span) -> Result<StreamValue, RuntimeError> {
    Ok(StreamValue::from_live(
        "fs.mounts",
        FsMountStream {
            sources: mount_sources(span)?.into_iter(),
        },
    ))
}

struct FsMountStream {
    sources: std::vec::IntoIter<MountSource>,
}

impl LiveStream for FsMountStream {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError> {
        loop {
            let Some(source) = self.sources.next() else {
                return Ok(None);
            };
            let stats = match rfs::statvfs(&source.mounted_on) {
                Ok(stats) => stats,
                Err(errno) if mount_listing_skips(errno) => continue,
                Err(errno) => return Err(RuntimeError::host("fs-mount", &errno).with_span(span)),
            };
            return fs_mount_value(mount_record(source, &stats), span).map(Some);
        }
    }
}

fn fs_mount_value(mount: FsMount, span: Span) -> Result<Value, RuntimeError> {
    let mounted_on =
        PathValue::new(path_bytes(&mount.mounted_on)).map_err(|error| error.with_span(span))?;
    Ok(Value::Record(RecordMap::from([
        (Arc::from("filesystem"), Value::Str(mount.filesystem.into())),
        (Arc::from("mounted_on"), Value::Path(mounted_on)),
        (Arc::from("fstype"), Value::Str(mount.fstype.into())),
        (Arc::from("device"), Value::Int(mount.device as i64)),
        (Arc::from("blocks_1k"), Value::Int(mount.blocks_1k as i64)),
        (Arc::from("used_1k"), Value::Int(mount.used_1k as i64)),
        (
            Arc::from("available_1k"),
            Value::Int(mount.available_1k as i64),
        ),
        (
            Arc::from("capacity_percent"),
            Value::Int(mount.capacity_percent as i64),
        ),
        (Arc::from("files"), Value::Int(mount.files as i64)),
        (Arc::from("files_used"), Value::Int(mount.files_used as i64)),
        (Arc::from("files_free"), Value::Int(mount.files_free as i64)),
        (
            Arc::from("files_capacity_percent"),
            Value::Int(mount.files_capacity_percent as i64),
        ),
        (Arc::from("readonly"), Value::Bool(mount.readonly)),
    ])))
}

pub(crate) fn mount_for(path: &Path, span: Span) -> Result<FsMount, RuntimeError> {
    let Some(source) = selected_mount(path, mount_sources(span)?) else {
        return Err(RuntimeError::new("fs-mount", "mount not found").with_span(span));
    };
    // The caller named this mount, so a refusal is its answer, not a row to
    // leave out.
    let stats = statvfs(path, "fs-mount", span)?;
    Ok(mount_record(source, &stats))
}

fn selected_mount(target: &Path, sources: Vec<MountSource>) -> Option<MountSource> {
    // A macOS firmlink resolves to a different mount than the longest path
    // prefix suggests: `/private/...` belongs to `/System/Volumes/Data`, not
    // the sealed read-only `/`. The kernel names the mount that owns `target`.
    #[cfg(target_os = "macos")]
    if let Ok(stats) = rfs::statfs(target) {
        let mounted_on = PathBuf::from(c_char_array_to_string(&stats.f_mntonname));
        if let Some(found) = sources.iter().find(|mount| mount.mounted_on == mounted_on) {
            return Some(found.clone());
        }
    }
    // A mount hidden under a later mount on the same target still matches the
    // longest prefix; the kernel's mount ID names the visible one. An ID absent
    // from mountinfo is an internal mount (pipefs, memfd), which has no target.
    #[cfg(target_os = "linux")]
    if let Ok(stat) = rfs::statx(CWD, target, AtFlags::empty(), rfs::StatxFlags::MNT_ID)
        && stat.stx_mask & rfs::StatxFlags::MNT_ID.bits() != 0
    {
        return sources.into_iter().find(|mount| mount.mount_id == Some(stat.stx_mnt_id));
    }
    let target = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    sources
        .into_iter()
        .filter(|mount| target.starts_with(&mount.mounted_on))
        .max_by_key(|mount| mount.mounted_on.components().count())
}

/// Whether a listing of every mount leaves out a mount whose `statvfs` failed
/// with `errno`.
///
/// An unprivileged process is refused on mounts it cannot traverse (a
/// container runtime's network-namespace files and overlay roots), and one
/// such mount must not fail the whole listing: `df` leaves it out too. Only a
/// permission refusal is skipped. Any other failure still fails the listing,
/// and so does a refusal on a mount the caller named.
pub(crate) fn mount_listing_skips(errno: rustix::io::Errno) -> bool {
    errno == rustix::io::Errno::ACCESS || errno == rustix::io::Errno::PERM
}

fn mount_record(source: MountSource, stats: &StatVfs) -> FsMount {
    let block_size = if stats.f_frsize == 0 {
        stats.f_bsize
    } else {
        stats.f_frsize
    } as u128;
    let to_k = |blocks: u128| {
        blocks
            .saturating_mul(block_size)
            .saturating_div(1024)
            .min(u64::MAX as u128) as u64
    };
    let blocks_1k = to_k(stats.f_blocks as u128);
    let available_1k = to_k(stats.f_bavail as u128);
    let free_1k = to_k(stats.f_bfree as u128);
    let used_1k = blocks_1k.saturating_sub(free_1k);
    let files = (stats.f_files as u128).min(u64::MAX as u128) as u64;
    let files_free = (stats.f_ffree as u128).min(u64::MAX as u128) as u64;
    let files_used = files.saturating_sub(files_free);
    let files_capacity_percent = df_capacity_percent(files_used, files_free);
    FsMount {
        filesystem: source.filesystem,
        mounted_on: source.mounted_on,
        fstype: source.fstype,
        device: source.device,
        blocks_1k,
        used_1k,
        available_1k,
        capacity_percent: df_capacity_percent(used_1k, available_1k),
        files,
        files_used,
        files_free,
        files_capacity_percent,
        readonly: stats.f_flag.contains(StatVfsMountFlags::RDONLY),
    }
}

fn statvfs(path: &Path, kind: &str, span: Span) -> Result<StatVfs, RuntimeError> {
    rfs::statvfs(path).map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}

#[cfg(target_os = "linux")]
fn mount_sources(span: Span) -> Result<Vec<MountSource>, RuntimeError> {
    let data = std::fs::read("/proc/self/mountinfo")
        .map_err(|error| RuntimeError::host("fs-mount", &error).with_span(span))?;
    Ok(data.split(|byte| *byte == b'\n')
        .filter_map(parse_linux_mountinfo_line)
        .collect())
}

#[cfg(target_os = "linux")]
fn parse_linux_mountinfo_line(line: &[u8]) -> Option<MountSource> {
    let separator = line.windows(3).position(|window| window == b" - ")?;
    let left = line[..separator].split(|byte| *byte == b' ').collect::<Vec<_>>();
    let right = line[separator + 3..].split(|byte| *byte == b' ').collect::<Vec<_>>();
    if left.len() < 5 || right.len() < 2 {
        return None;
    }
    let device = std::str::from_utf8(left[2]).ok()?;
    let mount_id = std::str::from_utf8(left[0]).ok().and_then(|id| id.parse().ok());
    Some(MountSource {
        filesystem: String::from_utf8_lossy(&unescape_mount_bytes(right[1])).into_owned(),
        mounted_on: PathBuf::from(OsString::from_vec(unescape_mount_bytes(left[4]))),
        fstype: String::from_utf8_lossy(right[0]).into_owned(),
        device: device
            .split_once(':')
            .and_then(|(major, minor)| Some(rfs::makedev(major.parse().ok()?, minor.parse().ok()?)))
            .unwrap_or_default(),
        mount_id,
    })
}

#[cfg(target_os = "linux")]
fn unescape_mount_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            let octal = &bytes[index + 1..index + 4];
            if octal.iter().all(|byte| (b'0'..=b'7').contains(byte)) {
                let decoded = (octal[0] - b'0') as u16 * 64
                    + (octal[1] - b'0') as u16 * 8
                    + (octal[2] - b'0') as u16;
                if let Ok(decoded) = u8::try_from(decoded) {
                    result.push(decoded);
                    index += 4;
                    continue;
                }
            }
        }
        result.push(bytes[index]);
        index += 1;
    }
    result
}

#[cfg(target_os = "macos")]
fn mount_sources(span: Span) -> Result<Vec<MountSource>, RuntimeError> {
    let mut entries: *mut libc::statfs = std::ptr::null_mut();
    let count = unsafe { libc::getmntinfo(&mut entries, libc::MNT_NOWAIT) };
    if count <= 0 {
        return Err(
            RuntimeError::host("fs-mount", &std::io::Error::last_os_error())
                .with_span(span),
        );
    }
    if entries.is_null() {
        return Err(
            RuntimeError::new("fs-mount", "getmntinfo returned a null mount table").with_span(span),
        );
    }
    let entries = unsafe { std::slice::from_raw_parts(entries, count as usize) };
    Ok(entries
        .iter()
        .map(|entry| MountSource {
            filesystem: c_char_array_to_string(&entry.f_mntfromname),
            mounted_on: PathBuf::from(c_char_array_to_string(&entry.f_mntonname)),
            fstype: c_char_array_to_string(&entry.f_fstypename),
            device: std::fs::metadata(c_char_array_to_string(&entry.f_mntonname))
                .map(|metadata| metadata.dev())
                .unwrap_or_default(),
        })
        .collect())
}

#[cfg(target_os = "macos")]
fn c_char_array_to_string(chars: &[libc::c_char]) -> String {
    let bytes = chars
        .iter()
        .map(|ch| *ch as u8)
        .take_while(|byte| *byte != 0)
        .collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn mount_sources(span: Span) -> Result<Vec<MountSource>, RuntimeError> {
    Err(RuntimeError::new(
        "fs-mount",
        "mount discovery is unsupported on this platform",
    )
    .with_span(span))
}



pub fn gitroot(start: PathBuf, span: Span) -> Result<PathBuf, RuntimeError> {
    let mut current = start;
    loop {
        if current.join(".git").exists() {
            return Ok(current);
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => {
                return Err(
                    RuntimeError::new("not-a-git-repo", "not a git repository").with_span(span)
                );
            }
        }
    }
}

pub(crate) fn executable(path: PathBuf, span: Span) -> Result<bool, RuntimeError> {
    match std::fs::metadata(&path) {
        Ok(metadata) => Ok(metadata.is_file() && mode_executable(metadata.mode() as i64)),
        Err(error) if is_unresolvable_link(&path, &error) => Ok(false),
        Err(error) => Err(RuntimeError::host("fs-executable", &error).with_span(span)),
    }
}

fn is_unresolvable_link(path: &Path, error: &std::io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP)
    ) && std::fs::symlink_metadata(path).is_ok_and(|entry| entry.file_type().is_symlink())
}

pub(crate) fn copy_file(
    source: PathBuf,
    dest: PathBuf,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = format!("{} -> {}", source.display(), dest.display());
    name_error_path(&shown, copy_file_unnamed(source, dest, overwrite, span))
}

fn copy_file_unnamed(
    source: PathBuf,
    dest: PathBuf,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let source_metadata = std::fs::symlink_metadata(&source)
        .map_err(|error| RuntimeError::host("fs-copy", &error).with_span(span))?;
    if !source_metadata.file_type().is_file() {
        return Err(RuntimeError::new("fs-copy", "source is not a regular file").with_span(span));
    }
    if let Ok(dest_metadata) = std::fs::symlink_metadata(&dest) {
        if dest_metadata.file_type().is_symlink() {
            return Err(RuntimeError::new("fs-copy", "destination is a symlink").with_span(span));
        }
        if !overwrite {
            return Err(RuntimeError::new("fs-copy", "destination exists").with_span(span));
        }
    }

    let mut input = std::fs::File::open(&source)
        .map_err(|error| RuntimeError::host("fs-copy", &error).with_span(span))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .create_new(!overwrite)
        .mode(source_metadata.mode() & 0o777)
        .open(&dest)
        .map_err(|error| RuntimeError::host("fs-copy", &error).with_span(span))?;
    truncate_regular_to(&output, 0, "fs-copy", span)?;
    std::io::copy(&mut input, &mut output)
        .map(|_| ())
        .map_err(|error| RuntimeError::host("fs-copy", &error).with_span(span))
}

pub(crate) fn copy_tree(
    source: PathBuf,
    dest: PathBuf,
    overwrite: bool,
    parents: bool,
    follow_symlinks: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    let source_metadata = std::fs::symlink_metadata(&source)
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
    if !source_metadata.file_type().is_dir() {
        return Err(RuntimeError::new("fs-copy-tree", "source is not a directory").with_span(span));
    }
    match std::fs::symlink_metadata(&dest) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(
                RuntimeError::new("fs-copy-tree", "destination is a symlink").with_span(span),
            );
        }
        Ok(metadata) if !metadata.file_type().is_dir() => {
            return Err(
                RuntimeError::new("fs-copy-tree", "destination is not a directory").with_span(span),
            );
        }
        Ok(_) if !overwrite => {
            return Err(RuntimeError::new("fs-copy-tree", "destination exists").with_span(span));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if parents {
                let parent = dest.parent().unwrap_or_else(|| Path::new("."));
                std::fs::create_dir_all(parent)
                    .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
            }
        }
        Err(error) => {
            return Err(RuntimeError::host("fs-copy-tree", &error).with_span(span));
        }
    }

    let mut stats = CopyTreeStats::default();
    copy_tree_inner(&source, &dest, overwrite, follow_symlinks, span, &mut stats)?;
    Ok(copy_tree_record(stats))
}

pub(crate) fn rename_path(
    source: PathBuf,
    dest: PathBuf,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = format!("{} -> {}", source.display(), dest.display());
    name_error_path(&shown, rename_path_unnamed(source, dest, overwrite, span))
}

fn rename_path_unnamed(
    source: PathBuf,
    dest: PathBuf,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    match std::fs::symlink_metadata(&dest) {
        Ok(_) if !overwrite => {
            return Err(RuntimeError::new("fs-rename", "destination exists").with_span(span));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(RuntimeError::host("fs-rename", &error).with_span(span));
        }
    }
    std::fs::rename(source, dest)
        .map_err(|error| RuntimeError::host("fs-rename", &error).with_span(span))
}

pub(crate) fn remove_path(path: PathBuf, missing_ok: bool, span: Span) -> Result<(), RuntimeError> {
    remove_path_with_policy(path, true, missing_ok, span)
}

pub(crate) fn remove_path_with_policy(
    path: PathBuf,
    recursive: bool,
    missing_ok: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(
        &shown,
        remove_path_with_policy_unnamed(path, recursive, missing_ok, span),
    )
}

fn remove_path_with_policy_unnamed(
    path: PathBuf,
    recursive: bool,
    missing_ok: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let result = match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_dir() && recursive => xsh_fs::remove::remove_tree(&path),
        Ok(metadata) if metadata.is_dir() => std::fs::remove_dir(&path),
        Ok(_) => std::fs::remove_file(&path),
        Err(error) if missing_ok && error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    result.map_err(|error| RuntimeError::host("fs-remove", &error).with_span(span))
}

const OPEN_TREE_DIRECTORY: rfs::OFlags = rfs::OFlags::RDONLY
    .union(rfs::OFlags::DIRECTORY)
    .union(rfs::OFlags::NOFOLLOW)
    .union(rfs::OFlags::CLOEXEC);

fn file_identity(stat: &rfs::Stat) -> (u64, u64) {
    #[cfg(target_os = "linux")]
    let device = stat.st_dev;
    // Darwin's dev_t is a signed 32-bit integer.
    #[cfg(not(target_os = "linux"))]
    let device = u64::from(stat.st_dev.cast_unsigned());
    (device, stat.st_ino)
}

/// A temporary directory owned through the descriptor it was opened as.
/// Removal empties that directory and unlinks its name only while the name,
/// looked up under the saved parent path, still refers to it, so a tree later
/// placed at the old path is never removed; a moved directory is left in
/// place.
pub(crate) struct TempRoot {
    root: Root,
    parent: TempParent,
    name: OsString,
    removed: bool,
}

enum TempParent {
    Path(PathBuf),
    Root(Root),
}

impl TempRoot {
    pub(crate) fn adopt(path: PathBuf) -> std::io::Result<Self> {
        let name = path
            .file_name()
            .ok_or_else(|| std::io::Error::other("temporary directory has no name"))?
            .to_owned();
        let parent = path
            .parent()
            .ok_or_else(|| std::io::Error::other("temporary directory has no parent"))?
            .to_path_buf();
        let adopted =
            Self { root: Root::open(&path)?, parent: TempParent::Path(parent), name, removed: false };
        if adopted.named_parent()?.is_none() {
            return Err(std::io::Error::other(
                "temporary directory changed while it was opened",
            ));
        }
        Ok(adopted)
    }

    pub(crate) fn create_in(parent: &Root, prefix: &str) -> std::io::Result<Self> {
        if prefix.contains(['/', '\0']) {
            return Err(std::io::Error::new(
                ErrorKind::InvalidInput,
                "temporary directory prefix cannot contain a slash or NUL byte",
            ));
        }
        let mut attempt = 0_u32;
        let name = loop {
            let name = OsString::from(format!(
                "{prefix}{:x}{:x}{attempt:x}",
                std::process::id(),
                unix_time_nanos()
            ));
            match rooted_mkdir_at(parent, &name, 0o700) {
                Ok(()) => break name,
                Err(error) if error.kind() == ErrorKind::AlreadyExists && attempt < 64 => {
                    attempt += 1;
                }
                Err(error) => return Err(error),
            }
        };
        let created = Self {
            root: parent.open_dir(Path::new(&name))?,
            parent: TempParent::Root(parent.open_dir(".")?),
            name,
            removed: false,
        };
        if created.named_parent()?.is_none() {
            return Err(std::io::Error::other(
                "temporary directory changed while it was opened",
            ));
        }
        Ok(created)
    }

    pub(crate) fn root(&self) -> &Root {
        &self.root
    }

    pub(crate) fn remove(mut self) -> std::io::Result<()> {
        self.removed = true;
        self.remove_directory()
    }

    fn named_parent(&self) -> std::io::Result<Option<std::fs::File>> {
        let parent = match &self.parent {
            TempParent::Path(path) => {
                match rfs::openat(CWD, path, OPEN_TREE_DIRECTORY, rfs::Mode::empty()) {
                    Ok(parent) => std::fs::File::from(parent),
                    Err(rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR) => return Ok(None),
                    Err(error) => return Err(error.into()),
                }
            }
            TempParent::Root(root) => root.open_readable_dir(".")?,
        };
        let owned = file_identity(&rfs::fstat(&self.root).map_err(std::io::Error::from)?);
        match rfs::statat(&parent, &self.name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(named) if file_identity(&named) == owned => Ok(Some(parent)),
            Ok(_) | Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn remove_directory(&self) -> std::io::Result<()> {
        let Some(parent) = self.named_parent()? else {
            if self.temporary_root_unlinked()? {
                return Ok(());
            }
            return Err(std::io::Error::other(
                "temporary root was moved or replaced; its directory was left in place",
            ));
        };
        empty_directory(self.root.open_readable_dir(".")?.into(), Access::GrantOwner)?;
        rfs::unlinkat(&parent, &self.name, AtFlags::REMOVEDIR).map_err(std::io::Error::from)
    }

    fn temporary_root_unlinked(&self) -> std::io::Result<bool> {
        #[cfg(target_os = "linux")]
        {
            Ok(rfs::fstat(&self.root).map_err(std::io::Error::from)?.st_nlink == 0)
        }
        // APFS keeps the link count of an unlinked open directory, so ask the
        // kernel for the descriptor's current path and test that name.
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsFd;
            let mut path = [0u8; libc::PATH_MAX as usize];
            let result = unsafe {
                libc::fcntl(self.root.as_fd().as_raw_fd(), libc::F_GETPATH, path.as_mut_ptr())
            };
            if result == -1 {
                return Err(std::io::Error::last_os_error());
            }
            let name = std::ffi::CStr::from_bytes_until_nul(&path)
                .map_err(|_| std::io::Error::other("descriptor path was not NUL-terminated"))?;
            match rfs::stat(name) {
                Ok(_) => return Ok(false),
                Err(rustix::io::Errno::NOENT) => return Ok(true),
                Err(error) => return Err(std::io::Error::from(error)),
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            Ok(false)
        }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        if !self.removed {
            let _ = self.remove_directory();
        }
    }
}

pub(crate) fn mkdir_path(
    path: PathBuf,
    parents: bool,
    mode: Option<u32>,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, mkdir_path_unnamed(path, parents, mode, span))
}

fn mkdir_path_unnamed(
    path: PathBuf,
    parents: bool,
    mode: Option<u32>,
    span: Span,
) -> Result<(), RuntimeError> {
    if let Some(mode) = mode
        && mode > 0o7777
    {
        return Err(RuntimeError::new("fs-mkdir", "mode is out of range").with_span(span));
    }
    let result = if parents {
        std::fs::create_dir_all(&path)
    } else {
        std::fs::create_dir(&path)
    };
    result.map_err(|error| RuntimeError::host("fs-mkdir", &error).with_span(span))?;
    if let Some(mode) = mode {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
            .map_err(|error| RuntimeError::host("fs-mkdir", &error).with_span(span))?;
    }
    Ok(())
}

pub(crate) fn remove_manifest(
    root: PathBuf,
    manifest: Vec<PathValue>,
    missing_ok: bool,
    prune_dirs: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    let root_metadata = std::fs::symlink_metadata(&root)
        .map_err(|error| RuntimeError::host("fs-remove-manifest", &error).with_span(span))?;
    if !root_metadata.file_type().is_dir() {
        return Err(
            RuntimeError::new("fs-remove-manifest", "root is not a directory").with_span(span),
        );
    }
    let root = Root::open(&root)
        .map_err(|error| RuntimeError::host("fs-remove-manifest", &error).with_span(span))?;
    let mut stats = RemoveManifestStats::default();
    let mut parent_dirs = Vec::new();
    for entry in manifest {
        let relative = clean_relative_manifest_path(&pathbuf_from_path_value(&entry), span)?;
        match root.metadata(&relative) {
            Ok(metadata) if metadata.kind == xsh_root::FileKind::Directory => {
                root.remove_dir(&relative).map_err(|error| {
                    RuntimeError::host("fs-remove-manifest", &error).with_span(span)
                })?;
                stats.removed += 1;
                collect_manifest_parents(&relative, &mut parent_dirs);
            }
            Ok(_) => {
                root.remove_file(&relative).map_err(|error| {
                    RuntimeError::host("fs-remove-manifest", &error).with_span(span)
                })?;
                stats.removed += 1;
                collect_manifest_parents(&relative, &mut parent_dirs);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && missing_ok => {
                stats.missing += 1;
            }
            Err(error) => {
                return Err(RuntimeError::host("fs-remove-manifest", &error).with_span(span));
            }
        }
    }

    if prune_dirs {
        parent_dirs.sort_unstable_by(|left, right| {
            right
                .components()
                .count()
                .cmp(&left.components().count())
                .then_with(|| path_bytes(left).cmp(&path_bytes(right)))
        });
        parent_dirs.dedup();
        for relative in parent_dirs {
            match root.remove_dir(relative) {
                Ok(()) => stats.pruned_dirs += 1,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
                    ) => {}
                Err(error) => {
                    return Err(RuntimeError::host("fs-remove-manifest", &error).with_span(span));
                }
            }
        }
    }

    Ok(remove_manifest_record(stats))
}

pub(crate) fn remove_dir(path: PathBuf, span: Span) -> Result<(), RuntimeError> {
    std::fs::remove_dir(path)
        .map_err(|error| RuntimeError::host("fs-remove-dir", &error).with_span(span))
}

pub(crate) fn touch_path(path: PathBuf, create: bool, span: Span) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, touch_path_unnamed(path, create, span))
}

fn touch_path_unnamed(path: PathBuf, create: bool, span: Span) -> Result<(), RuntimeError> {
    std::fs::OpenOptions::new()
        .create(create)
        .append(true)
        .open(&path)
        .map_err(|error| RuntimeError::host("fs-touch", &error).with_span(span))?;
    rfs::utimensat(
        CWD,
        &path,
        &Timestamps {
            last_access: Timespec {
                tv_sec: 0,
                tv_nsec: UTIME_NOW as _,
            },
            last_modification: Timespec {
                tv_sec: 0,
                tv_nsec: UTIME_NOW as _,
            },
        },
        AtFlags::empty(),
    )
    .map_err(|error| RuntimeError::host("fs-touch", &error).with_span(span))
}

pub(crate) fn touch_path_from(
    path: PathBuf,
    reference: &Path,
    span: Span,
) -> Result<(), RuntimeError> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| RuntimeError::host("fs-touch", &error).with_span(span))?;
    let metadata = std::fs::metadata(reference)
        .map_err(|error| RuntimeError::host("fs-touch", &error).with_span(span))?;
    rfs::utimensat(
        CWD,
        &path,
        &Timestamps {
            last_access: Timespec {
                tv_sec: metadata.atime(),
                tv_nsec: metadata.atime_nsec() as _,
            },
            last_modification: Timespec {
                tv_sec: metadata.mtime(),
                tv_nsec: metadata.mtime_nsec() as _,
            },
        },
        AtFlags::empty(),
    )
    .map_err(|error| RuntimeError::host("fs-touch", &error).with_span(span))
}

pub(crate) fn truncate_path(path: PathBuf, size: i64, span: Span) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, truncate_path_unnamed(path, size, span))
}

fn truncate_path_unnamed(path: PathBuf, size: i64, span: Span) -> Result<(), RuntimeError> {
    use std::os::unix::fs::OpenOptionsExt;
    if size < 0 {
        return Err(RuntimeError::new("fs-truncate", "size cannot be negative").with_span(span));
    }
    // Opening a FIFO must not wait for a reader before truncation can fail.
    let file = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| RuntimeError::host("fs-truncate", &error).with_span(span))?;
    truncate_checked(&file, size as u64, "fs-truncate", span)
}

pub(crate) fn install_file(
    source: PathBuf,
    dest: PathBuf,
    mode: i64,
    parents: bool,
    overwrite: bool,
    owner_uid: Option<i64>,
    group_gid: Option<i64>,
    span: Span,
) -> Result<(), RuntimeError> {
    let source_metadata = std::fs::symlink_metadata(&source)
        .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    if !source_metadata.file_type().is_file() {
        return Err(
            RuntimeError::new("fs-install", "source is not a regular file").with_span(span),
        );
    }
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-install", "mode is out of range").with_span(span));
    }
    if let Ok(dest_metadata) = std::fs::symlink_metadata(&dest) {
        if dest_metadata.file_type().is_symlink() {
            return Err(RuntimeError::new("fs-install", "destination is a symlink").with_span(span));
        }
        if !overwrite {
            return Err(RuntimeError::new("fs-install", "destination exists").with_span(span));
        }
    }

    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    if parents {
        std::fs::create_dir_all(parent)
            .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    }

    let mut input = std::fs::File::open(&source)
        .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    let prefix = atomic_temp_prefix(dest.file_name().unwrap_or_default());
    let mut temp = atomic_temp_file(&prefix, parent, 0o600)
        .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    std::io::copy(&mut input, temp.as_file_mut())
        .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    temp.as_file()
        .set_permissions(std::fs::Permissions::from_mode(mode as u32))
        .map_err(|error| RuntimeError::host("fs-install", &error).with_span(span))?;
    if let Some(uid) = owner_uid {
        chown_path(temp.path().to_path_buf(), uid, true, span)?;
    }
    if let Some(gid) = group_gid {
        chgrp_path(temp.path().to_path_buf(), gid, true, span)?;
    }
    if overwrite {
        temp.persist(&dest).map(|_| ()).map_err(|error| {
            RuntimeError::host("fs-install", &error.error).with_span(span)
        })
    } else {
        temp.persist_noclobber(&dest).map(|_| ()).map_err(|error| {
            RuntimeError::host("fs-install", &error.error).with_span(span)
        })
    }
}

pub(crate) fn chown_path(
    path: PathBuf,
    uid: i64,
    follow_symlinks: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let uid = uid_value(uid, "fs-chown", span)?;
    let metadata = metadata_for_owner_policy(&path, follow_symlinks, "fs-chown", span)?;
    if metadata.uid() == uid {
        return Ok(());
    }
    let flags = if follow_symlinks {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    let owner = rustix::process::Uid::from_raw(uid);
    rfs::chownat(CWD, &path, Some(owner), None, flags)
        .map_err(|error| RuntimeError::host("fs-chown", &error).with_span(span))
}

pub(crate) fn chgrp_path(
    path: PathBuf,
    gid: i64,
    follow_symlinks: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let gid = gid_value(gid, "fs-chgrp", span)?;
    let metadata = metadata_for_owner_policy(&path, follow_symlinks, "fs-chgrp", span)?;
    if metadata.gid() == gid {
        return Ok(());
    }
    let flags = if follow_symlinks {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    let group = Gid::from_raw(gid);
    rfs::chownat(CWD, &path, None, Some(group), flags)
        .map_err(|error| RuntimeError::host("fs-chgrp", &error).with_span(span))
}

pub(crate) fn mkfifo_path(path: PathBuf, mode: i64, span: Span) -> Result<(), RuntimeError> {
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-mkfifo", "mode is out of range").with_span(span));
    }
    let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        RuntimeError::new("fs-mkfifo", "paths cannot contain NUL bytes").with_span(span)
    })?;
    // rustix's `mkfifoat` is `#[cfg(not(apple))]`, so there is no portable
    // rustix equivalent for this cross-platform path; stay on libc.
    let result = unsafe { libc::mkfifo(c_path.as_ptr(), mode as libc::mode_t) };
    if result == 0 {
        Ok(())
    } else {
        Err(RuntimeError::host("fs-mkfifo", &std::io::Error::last_os_error()).with_span(span))
    }
}

pub(crate) fn fsync_path(
    path: PathBuf,
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    let file = std::fs::File::open(path)
        .map_err(|error| RuntimeError::host("fs-fsync", &error).with_span(span))?;
    durability
        .sync(&file)
        .map_err(|error| RuntimeError::host("fs-fsync", &error).with_span(span))
}

pub(crate) fn sync_filesystems() {
    rustix::fs::sync();
}

pub(crate) fn hardlink(source: PathBuf, path: PathBuf, span: Span) -> Result<(), RuntimeError> {
    link(source, path, false, span)
}

pub(crate) fn symlink_path(target: PathBuf, path: PathBuf, span: Span) -> Result<(), RuntimeError> {
    std::os::unix::fs::symlink(target, path)
        .map_err(|error| RuntimeError::host("fs-symlink", &error).with_span(span))
}

pub(crate) fn unlink(path: PathBuf, span: Span) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, unlink_unnamed(path, span))
}

fn unlink_unnamed(path: PathBuf, span: Span) -> Result<(), RuntimeError> {
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_dir() => {
            Err(RuntimeError::new("fs-unlink", "path is a directory").with_span(span))
        }
        Ok(_) => std::fs::remove_file(path)
            .map_err(|error| RuntimeError::host("fs-unlink", &error).with_span(span)),
        Err(error) => Err(RuntimeError::host("fs-unlink", &error).with_span(span)),
    }
}

pub(crate) fn readlink(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, readlink_unnamed(path, span))
}

fn readlink_unnamed(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let target = std::fs::read_link(path)
        .map_err(|error| RuntimeError::host("fs-readlink", &error).with_span(span))?;
    Ok(Value::Path(
        PathValue::new(path_bytes(&target)).map_err(|error| error.with_span(span))?,
    ))
}

pub(crate) fn open_lock_file(path: PathBuf, mode: i64, span: Span) -> Result<std::fs::File, RuntimeError> {
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-lock", "mode is out of range").with_span(span));
    }
    let flags = rfs::OFlags::RDWR | rfs::OFlags::CREATE | rfs::OFlags::NOFOLLOW | rfs::OFlags::CLOEXEC;
    let opened = rfs::openat(CWD, &path, flags, rfs::Mode::from_raw_mode(mode as rfs::RawMode));
    let mut lock_path = path.as_path();
    let opened = if matches!(opened, Err(rustix::io::Errno::ISDIR)) {
        let bytes = path.as_os_str().as_bytes();
        if let Some(last) = bytes.iter().rposition(|&byte| byte != b'/') {
            lock_path = Path::new(std::ffi::OsStr::from_bytes(&bytes[..=last]));
        }
        let flags = rfs::OFlags::RDONLY | rfs::OFlags::DIRECTORY | rfs::OFlags::NOFOLLOW | rfs::OFlags::CLOEXEC;
        rfs::openat(CWD, lock_path, flags, rfs::Mode::empty())
    } else {
        opened
    };
    match opened {
        Ok(descriptor) => Ok(std::fs::File::from(descriptor)),
        Err(rustix::io::Errno::LOOP | rustix::io::Errno::NOTDIR)
            if std::fs::symlink_metadata(lock_path).is_ok_and(|entry| entry.file_type().is_symlink()) => {
            let error = std::io::Error::from(rustix::io::Errno::LOOP);
            Err(RuntimeError::new("fs-lock", format!("lock path is a symlink: {error}"))
                .with_host_facet(&error)
                .with_span(span))
        }
        Err(error) => Err(RuntimeError::host("fs-lock", &error).with_span(span)),
    }
}

/// Takes the lock on `file` unless another open file holds it, which is
/// `Ok(false)`.
pub(crate) fn try_lock_file(file: &impl std::os::fd::AsFd, shared: bool, span: Span) -> Result<bool, RuntimeError> {
    let operation = if shared {
        FlockOperation::NonBlockingLockShared
    } else {
        FlockOperation::NonBlockingLockExclusive
    };
    match rfs::flock(file, operation) {
        Ok(()) => Ok(true),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(false),
        Err(error) => Err(RuntimeError::host("fs-lock", &error).with_span(span)),
    }
}

pub(crate) fn lock_held_elsewhere(span: Span) -> RuntimeError {
    let mut failure = RuntimeError::host("fs-lock", &rustix::io::Errno::WOULDBLOCK).with_span(span);
    failure.facets.push(ErrorFacet::WouldBlock.name().to_string());
    failure
}

pub(crate) fn lock_identity(file: &std::fs::File, span: Span) -> Result<Value, RuntimeError> {
    let metadata = file.metadata().map_err(|error| RuntimeError::host("fs-lock", &error).with_span(span))?;
    Ok(Value::Record(RecordMap::from([
        (K_DEV.clone(), Value::Int(metadata.dev() as i64)),
        (K_INO.clone(), Value::Int(metadata.ino() as i64)),
    ])))
}

pub(crate) fn rewrite_locked_file(
    file: &std::fs::File, shared: bool, data: &[u8], span: Span,
) -> Result<(), RuntimeError> {
    use std::os::unix::fs::FileExt;
    let host_error = |error: std::io::Error| RuntimeError::host("fs-lock", &error).with_span(span);
    if shared || !file.metadata().map_err(host_error)?.is_file() {
        return Err(RuntimeError::new(
            "fs-lock",
            "rewrite requires an exclusive regular-file lock",
        )
        .with_span(span));
    }
    refuse_truncation_below_map(file, data.len() as u64, "fs-lock", span)?;
    file.write_all_at(data, 0).map_err(host_error)?;
    truncate_checked(file, data.len() as u64, "fs-lock", span)?;
    file.sync_all().map_err(host_error)
}

pub(crate) fn unlock_file(file: &std::fs::File, span: Span) -> Result<(), RuntimeError> {
    rfs::flock(file, FlockOperation::Unlock)
        .map_err(|error| RuntimeError::host("fs-lock", &error).with_span(span))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RangeMode {
    Shared,
    Exclusive,
    Unlocked,
}

impl RangeMode {
    pub(crate) fn from_variant(name: &str) -> Option<Self> {
        match name {
            "Shared" => Some(Self::Shared),
            "Exclusive" => Some(Self::Exclusive),
            "Unlocked" => Some(Self::Unlocked),
            _ => None,
        }
    }

    fn lock_type(self) -> libc::c_short {
        match self {
            Self::Shared => libc::F_RDLCK as libc::c_short,
            Self::Exclusive => libc::F_WRLCK as libc::c_short,
            Self::Unlocked => libc::F_UNLCK as libc::c_short,
        }
    }
}

fn file_error(error: &std::io::Error, span: Span) -> RuntimeError {
    RuntimeError::host("fs-file", error).with_span(span)
}

fn byte_count(value: u64, name: &str, span: Span) -> Result<i64, RuntimeError> {
    i64::try_from(value).map_err(|_| {
        RuntimeError::new("fs-file", format!("{name} must fit in a signed 64-bit byte count"))
            .with_span(span)
    })
}

pub(crate) fn open_file(
    path: PathBuf,
    writable: bool,
    create: bool,
    exclusive: bool,
    span: Span,
) -> Result<std::fs::File, RuntimeError> {
    if exclusive && !create {
        return Err(RuntimeError::new("fs-file", "exclusive requires create").with_span(span));
    }
    let access = if writable { rfs::OFlags::RDWR } else { rfs::OFlags::RDONLY };
    let mut flags = access | rfs::OFlags::NOFOLLOW | rfs::OFlags::CLOEXEC | rfs::OFlags::NONBLOCK;
    if create {
        flags |= rfs::OFlags::CREATE;
    }
    if exclusive {
        flags |= rfs::OFlags::EXCL;
    }
    let opened = rfs::openat(CWD, &path, flags, rfs::Mode::from_raw_mode(0o666 as rfs::RawMode));
    let file = match opened {
        Ok(descriptor) => std::fs::File::from(descriptor),
        Err(rustix::io::Errno::ISDIR) => {
            return Err(RuntimeError::new("fs-file", "open_file requires a regular file").with_span(span));
        }
        Err(rustix::io::Errno::LOOP | rustix::io::Errno::NOTDIR)
            if std::fs::symlink_metadata(&path).is_ok_and(|entry| entry.file_type().is_symlink()) =>
        {
            let error = std::io::Error::from(rustix::io::Errno::LOOP);
            return Err(RuntimeError::new("fs-file", format!("file path is a symlink: {error}"))
                .with_host_facet(&error)
                .with_span(span));
        }
        Err(error) => return Err(file_error(&std::io::Error::from(error), span)),
    };
    let metadata = file.metadata().map_err(|error| file_error(&error, span))?;
    if !metadata.is_file() {
        return Err(RuntimeError::new("fs-file", "open_file requires a regular file").with_span(span));
    }
    Ok(file)
}

pub(crate) fn read_at(
    file: &std::fs::File,
    offset: u64,
    length: u64,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let base = byte_count(offset, "offset", span)?;
    let length = byte_count(length, "length", span)? as u64;
    let mut output = Vec::new();
    let mut total = 0u64;
    while total < length {
        let Some(position) = base.checked_add(total as i64) else {
            return Err(RuntimeError::new("fs-file", "offset and length exceed the file offset range").with_span(span));
        };
        let request = (length - total).min(64 * 1024) as usize;
        let start = output.len();
        output.resize(start + request, 0);
        let read = match rustix::io::pread(file, &mut output[start..], position as u64) {
            Ok(read) => read,
            Err(rustix::io::Errno::INTR) => {
                output.truncate(start);
                continue;
            }
            Err(error) => {
                output.truncate(start);
                return Err(file_error(&std::io::Error::from(error), span));
            }
        };
        output.truncate(start + read);
        if read == 0 {
            break;
        }
        total += read as u64;
    }
    Ok(output)
}

pub(crate) fn write_at(
    file: &std::fs::File,
    offset: u64,
    data: &[u8],
    span: Span,
) -> Result<(), RuntimeError> {
    let base = byte_count(offset, "offset", span)?;
    if base.checked_add(i64::try_from(data.len()).map_err(|_| {
        RuntimeError::new("fs-file", "write length must fit in a signed 64-bit byte count").with_span(span)
    })?).is_none() {
        return Err(RuntimeError::new("fs-file", "offset and length exceed the file offset range").with_span(span));
    }
    let mut written = 0usize;
    while written < data.len() {
        let count = match rustix::io::pwrite(file, &data[written..], (base + written as i64) as u64) {
            Ok(count) => count,
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(file_error(&std::io::Error::from(error), span)),
        };
        if count == 0 {
            return Err(file_error(&std::io::Error::from_raw_os_error(libc::EIO), span));
        }
        written += count;
    }
    Ok(())
}

pub(crate) fn file_size(file: &std::fs::File, span: Span) -> Result<i64, RuntimeError> {
    let metadata = file.metadata().map_err(|error| file_error(&error, span))?;
    i64::try_from(metadata.len()).map_err(|_| {
        RuntimeError::new("fs-file", "file size exceeds a signed 64-bit byte count").with_span(span)
    })
}

pub(crate) fn fs_file_identity(file: &std::fs::File, span: Span) -> Result<Value, RuntimeError> {
    let metadata = file.metadata().map_err(|error| file_error(&error, span))?;
    Ok(Value::Record(RecordMap::from([
        (K_DEV.clone(), Value::Int(metadata.dev() as i64)),
        (K_INO.clone(), Value::Int(metadata.ino() as i64)),
    ])))
}

pub(crate) fn resize(file: &std::fs::File, size: u64, span: Span) -> Result<(), RuntimeError> {
    let size = byte_count(size, "size", span)?;
    truncate_checked(file, size as u64, "fs-file", span)
}

pub(crate) fn sync_file(
    file: &std::fs::File,
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    durability.sync(file).map_err(|error| file_error(&error, span))
}

pub(crate) fn sync_data(file: &std::fs::File, span: Span) -> Result<(), RuntimeError> {
    #[cfg(not(target_os = "macos"))]
    loop {
        match rustix::fs::fdatasync(file) {
            Ok(()) => return Ok(()),
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => return Err(file_error(&std::io::Error::from(error), span)),
        }
    }
    #[cfg(target_os = "macos")]
    loop {
        // SAFETY: the descriptor is open for the call and F_BARRIERFSYNC
        // takes no third argument.
        let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return Err(file_error(&error, span));
    }
}

pub(crate) fn close_file(file: std::fs::File, span: Span) -> Result<(), RuntimeError> {
    use std::os::fd::IntoRawFd;
    let descriptor = file.into_raw_fd();
    // SAFETY: `descriptor` was just taken from the owning File and is closed
    // exactly once here; closing also releases every open file description lock.
    match unsafe { rustix::io::try_close(descriptor) } {
        Ok(()) => Ok(()),
        Err(error) => Err(file_error(&std::io::Error::from(error), span)),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemoryOrder {
    Relaxed,
    Acquire,
    Release,
    AcqRel,
    SeqCst,
}

impl MemoryOrder {
    pub(crate) fn from_variant(name: &str) -> Option<Self> {
        match name {
            "Relaxed" => Some(Self::Relaxed),
            "Acquire" => Some(Self::Acquire),
            "Release" => Some(Self::Release),
            "AcqRel" => Some(Self::AcqRel),
            "SeqCst" => Some(Self::SeqCst),
            _ => None,
        }
    }

    fn load_ordering(self) -> Option<AtomicOrdering> {
        match self {
            Self::Relaxed => Some(AtomicOrdering::Relaxed),
            Self::Acquire => Some(AtomicOrdering::Acquire),
            Self::SeqCst => Some(AtomicOrdering::SeqCst),
            Self::Release | Self::AcqRel => None,
        }
    }

    fn store_ordering(self) -> Option<AtomicOrdering> {
        match self {
            Self::Relaxed => Some(AtomicOrdering::Relaxed),
            Self::Release => Some(AtomicOrdering::Release),
            Self::SeqCst => Some(AtomicOrdering::SeqCst),
            Self::Acquire | Self::AcqRel => None,
        }
    }

    fn fence_ordering(self) -> Option<AtomicOrdering> {
        match self {
            Self::Relaxed => None,
            Self::Acquire => Some(AtomicOrdering::Acquire),
            Self::Release => Some(AtomicOrdering::Release),
            Self::AcqRel => Some(AtomicOrdering::AcqRel),
            Self::SeqCst => Some(AtomicOrdering::SeqCst),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct LiveMapKey {
    dev: u64,
    ino: u64,
}

static LIVE_MAPS: LazyLock<Mutex<BTreeMap<LiveMapKey, Vec<u64>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn map_error(message: &'static str, span: Span) -> RuntimeError {
    RuntimeError::new("fs-map", message).with_span(span)
}

fn unregister_live_map(key: LiveMapKey, length: u64) {
    let mut live = LIVE_MAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(lengths) = live.get_mut(&key) {
        if let Some(position) = lengths.iter().position(|&candidate| candidate == length) {
            lengths.swap_remove(position);
        }
        if lengths.is_empty() {
            live.remove(&key);
        }
    }
}

fn truncation_blocked_by(live: &BTreeMap<LiveMapKey, Vec<u64>>, key: LiveMapKey, size: u64) -> bool {
    live.get(&key)
        .is_some_and(|lengths| lengths.iter().any(|&length| length > size))
}

fn refuse_truncation_below_map(
    file: &std::fs::File,
    size: u64,
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    let metadata = file.metadata().map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    let key = LiveMapKey {
        dev: metadata.dev(),
        ino: metadata.ino(),
    };
    let live = LIVE_MAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if truncation_blocked_by(&live, key, size) {
        return Err(map_error(
            "cannot truncate a file below a live shared mapping of it",
            span,
        ));
    }
    Ok(())
}

pub(crate) fn truncate_checked(
    file: &std::fs::File,
    size: u64,
    kind: &'static str,
    span: Span,
) -> Result<(), RuntimeError> {
    let metadata = file.metadata().map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    let key = LiveMapKey {
        dev: metadata.dev(),
        ino: metadata.ino(),
    };
    let live = LIVE_MAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if truncation_blocked_by(&live, key, size) {
        return Err(map_error(
            "cannot truncate a file below a live shared mapping of it",
            span,
        ));
    }
    loop {
        match rustix::fs::ftruncate(file, size) {
            Ok(()) => return Ok(()),
            Err(rustix::io::Errno::INTR) => continue,
            Err(error) => {
                return Err(RuntimeError::host(kind, &std::io::Error::from(error)).with_span(span));
            }
        }
    }
}

/// The mapped pages of a live shared mapping.
pub(crate) struct MappingMemory {
    address: usize,
    length: usize,
    /// The mapped file, or None for a device, which cannot be truncated.
    key: Option<LiveMapKey>,
    live: bool,
    /// The vCPU whose run page this is.
    #[cfg(target_os = "linux")]
    vcpu: Option<crate::modules::linux::kvm::Vcpu>,
}

impl MappingMemory {
    fn bytes(&self) -> *mut u8 {
        self.address as *mut u8
    }

    /// Unmaps the pages and releases their live-map entry once.
    pub(crate) fn unmap(&mut self, span: Span) -> Result<(), RuntimeError> {
        if !self.live {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        drop(self.vcpu.take());
        // SAFETY: address and length are the ones returned by mmap and are
        // unmapped once, after which `live` is cleared.
        match unsafe { rustix::mm::munmap(self.address as *mut c_void, self.length) } {
            Ok(()) => {
                self.live = false;
                if let Some(key) = self.key {
                    unregister_live_map(key, self.length as u64);
                }
                Ok(())
            }
            Err(error) => Err(RuntimeError::host("fs-map", &std::io::Error::from(error)).with_span(span)),
        }
    }
}

pub(crate) struct SharedMapping {
    id: crate::modules::guest_memory::MappingId,
    memory: Option<MappingMemory>,
}

impl SharedMapping {
    fn memory(&self) -> &MappingMemory {
        self.memory.as_ref().expect("a live shared mapping owns its memory")
    }

    fn bytes(&self) -> *mut u8 {
        self.memory().bytes()
    }

    fn range(&self, offset: u64, length: u64, span: Span) -> Result<(usize, usize), RuntimeError> {
        let Some(end) = offset.checked_add(length) else {
            return Err(map_error("offset and length overflow the map range", span));
        };
        if end > self.memory().length as u64 {
            return Err(map_error("range exceeds the mapped length", span));
        }
        let start = usize::try_from(offset).map_err(|_| map_error("offset exceeds the map range", span))?;
        let count = usize::try_from(length).map_err(|_| map_error("length exceeds the map range", span))?;
        Ok((start, count))
    }

    pub(crate) fn len(&self) -> u64 {
        self.memory().length as u64
    }

    #[cfg(any(target_os = "linux", all(target_os = "macos", target_arch = "aarch64"), test))]
    pub(crate) fn id(&self) -> crate::modules::guest_memory::MappingId {
        self.id
    }

    /// The host address and byte count of a range inside the live mapping.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    pub(crate) fn host_range(&self, offset: u64, length: u64, span: Span) -> Result<(usize, usize), RuntimeError> {
        let memory = self.memory();
        let (start, count) = self.range(offset, length, span)?;
        Ok((memory.address + start, count))
    }

    /// Registers a range as guest memory for one slot. The mapping then stays
    /// mapped until that slot's registration ends.
    #[cfg(target_os = "linux")]
    pub(crate) fn register(
        &self, vm: std::os::fd::RawFd, slot: &crate::modules::linux::kvm::Slot, offset: u64, span: Span,
    ) -> Result<(), RuntimeError> {
        let memory = self.memory();
        if memory.vcpu.is_some() {
            return Err(map_error("the run page of a vCPU cannot be guest memory", span));
        }
        let (start, length) = self.range(offset, slot.length, span)?;
        // SAFETY: the range is mapped now; the registration recorded below
        // keeps it mapped until the kernel slot ends.
        unsafe { crate::modules::linux::kvm::set_memory(vm, slot, memory.address + start) }
            .map_err(|error| RuntimeError::host("linux-kvm", &error).with_span(span))?;
        if length > 0 {
            crate::modules::guest_memory::register_slot(crate::modules::guest_memory::Owner::Fd(vm), slot.number, self.id, offset, length as u64);
        } else {
            crate::modules::guest_memory::drop_slot(crate::modules::guest_memory::Owner::Fd(vm), slot.number);
        }
        Ok(())
    }

    /// The vCPU whose run page this is.
    #[cfg(target_os = "linux")]
    pub(crate) fn vcpu(&self, span: Span) -> Result<&crate::modules::linux::kvm::Vcpu, RuntimeError> {
        self.memory().vcpu.as_ref().ok_or_else(|| map_error("the map is not the run page of a vCPU", span))
    }

    pub(crate) fn read_bytes(&self, offset: u64, length: u64, span: Span) -> Result<Vec<u8>, RuntimeError> {
        let (start, count) = self.range(offset, length, span)?;
        let mut output = vec![0u8; count];
        if count > 0 {
            // SAFETY: the mapping is live, the range was checked against its
            // length, and copying into a fresh Vec reads only the mapped bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(self.bytes().add(start), output.as_mut_ptr(), count);
            }
        }
        Ok(output)
    }

    pub(crate) fn write_bytes(&self, offset: u64, data: &[u8], span: Span) -> Result<(), RuntimeError> {
        let (start, count) = self.range(offset, data.len() as u64, span)?;
        if count > 0 {
            // SAFETY: the mapping is live and the checked range lies within it;
            // `copy` permits overlap, so `data` may be any valid byte slice.
            unsafe {
                std::ptr::copy(data.as_ptr(), self.bytes().add(start), count);
            }
        }
        Ok(())
    }

    pub(crate) fn load_u16(&self, offset: u64, order: MemoryOrder, span: Span) -> Result<u16, RuntimeError> {
        let ordering = order.load_ordering().ok_or_else(|| {
            map_error("load_u16 requires Relaxed, Acquire or SeqCst memory order", span)
        })?;
        if offset % 2 != 0 {
            return Err(map_error("load_u16 offset must be aligned to 2 bytes", span));
        }
        let (start, _) = self.range(offset, 2, span)?;
        // SAFETY: the mapping is live and 2-byte aligned at `start`; the checked
        // range guarantees the halfword lies within the mapping.
        let halfword = unsafe { AtomicU16::from_ptr(self.bytes().add(start).cast::<u16>()) };
        Ok(halfword.load(ordering))
    }

    pub(crate) fn store_u16(
        &self,
        offset: u64,
        value: u64,
        order: MemoryOrder,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let ordering = order.store_ordering().ok_or_else(|| {
            map_error("store_u16 requires Relaxed, Release or SeqCst memory order", span)
        })?;
        let halfword = u16::try_from(value)
            .map_err(|_| map_error("store_u16 value must fit in 16 bits", span))?;
        if offset % 2 != 0 {
            return Err(map_error("store_u16 offset must be aligned to 2 bytes", span));
        }
        let (start, _) = self.range(offset, 2, span)?;
        // SAFETY: the mapping is live and 2-byte aligned at `start`; the checked
        // range guarantees the halfword lies within the mapping.
        let target = unsafe { AtomicU16::from_ptr(self.bytes().add(start).cast::<u16>()) };
        target.store(halfword, ordering);
        Ok(())
    }

    pub(crate) fn load_u32(&self, offset: u64, order: MemoryOrder, span: Span) -> Result<u32, RuntimeError> {
        let ordering = order.load_ordering().ok_or_else(|| {
            map_error("load_u32 requires Relaxed, Acquire or SeqCst memory order", span)
        })?;
        if offset % 4 != 0 {
            return Err(map_error("load_u32 offset must be aligned to 4 bytes", span));
        }
        let (start, _) = self.range(offset, 4, span)?;
        // SAFETY: the mapping is live and 4-byte aligned at `start`; the checked
        // range guarantees the word lies within the mapping.
        let word = unsafe { AtomicU32::from_ptr(self.bytes().add(start).cast::<u32>()) };
        Ok(word.load(ordering))
    }

    pub(crate) fn store_u32(
        &self,
        offset: u64,
        value: u64,
        order: MemoryOrder,
        span: Span,
    ) -> Result<(), RuntimeError> {
        let ordering = order.store_ordering().ok_or_else(|| {
            map_error("store_u32 requires Relaxed, Release or SeqCst memory order", span)
        })?;
        let word = u32::try_from(value)
            .map_err(|_| map_error("store_u32 value must fit in 32 bits", span))?;
        if offset % 4 != 0 {
            return Err(map_error("store_u32 offset must be aligned to 4 bytes", span));
        }
        let (start, _) = self.range(offset, 4, span)?;
        // SAFETY: the mapping is live and 4-byte aligned at `start`; the checked
        // range guarantees the word lies within the mapping.
        let target = unsafe { AtomicU32::from_ptr(self.bytes().add(start).cast::<u32>()) };
        target.store(word, ordering);
        Ok(())
    }

    /// Unmaps the mapping. Fails while a KVM guest-memory slot names it; the
    /// mapping and the handle stay live until every slot ends.
    pub(crate) fn close(&mut self, span: Span) -> Result<(), RuntimeError> {
        let Some(memory) = self.memory.as_mut() else {
            return Ok(());
        };
        if !memory.live {
            return Ok(());
        }
        if crate::modules::guest_memory::is_pinned(self.id) {
            let message = if crate::modules::guest_memory::mapped_by_vm(self.id) {
                "the mapping holds guest memory mapped into a VM by darwin.hv_vm_map"
            } else {
                "the mapping holds guest memory registered by a KVM slot"
            };
            return Err(map_error(message, span));
        }
        memory.unmap(span)
    }
}

impl Drop for SharedMapping {
    fn drop(&mut self) {
        let Some(memory) = self.memory.take() else {
            return;
        };
        if !memory.live {
            return;
        }
        if let Some(mut memory) = crate::modules::guest_memory::defer_if_pinned(self.id, memory) {
            let _ = memory.unmap(Span::new(crate::source::SourceId::new(0), 0, 0));
        }
    }
}

pub(crate) fn fence_map(order: MemoryOrder, span: Span) -> Result<(), RuntimeError> {
    let ordering = order
        .fence_ordering()
        .ok_or_else(|| map_error("fence requires Acquire, Release, AcqRel or SeqCst memory order", span))?;
    std::sync::atomic::fence(ordering);
    Ok(())
}

pub(crate) fn map_shared(
    file: &std::fs::File,
    length: u64,
    span: Span,
) -> Result<SharedMapping, RuntimeError> {
    if length == 0 {
        return Err(map_error("mapping length must be greater than zero", span));
    }
    let flags = rustix::fs::fcntl_getfl(file)
        .map_err(|error| RuntimeError::host("fs-map", &std::io::Error::from(error)).with_span(span))?;
    if !flags.intersects(rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::RDWR) {
        return Err(map_error("mapping requires a writable file handle", span));
    }
    let len = usize::try_from(length).map_err(|_| map_error("mapping length exceeds the address space", span))?;
    let mut live = LIVE_MAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let metadata = file
        .metadata()
        .map_err(|error| RuntimeError::host("fs-map", &error).with_span(span))?;
    if !metadata.is_file() {
        return Err(map_error("mapping requires a regular file", span));
    }
    if length > metadata.len() {
        return Err(map_error("mapping length exceeds the current file size", span));
    }
    // SAFETY: a null address lets the kernel choose the address; `len` is a
    // non-zero length within the address space; `file` is an open regular-file
    // descriptor valid for the call; READ|WRITE with MAP_SHARED at offset 0 is
    // valid for that open handle.
    let address = unsafe {
        rustix::mm::mmap(
            std::ptr::null_mut(),
            len,
            rustix::mm::ProtFlags::READ | rustix::mm::ProtFlags::WRITE,
            rustix::mm::MapFlags::SHARED,
            file,
            0,
        )
    }
    .map_err(|error| RuntimeError::host("fs-map", &std::io::Error::from(error)).with_span(span))?;
    let key = LiveMapKey {
        dev: metadata.dev(),
        ino: metadata.ino(),
    };
    live.entry(key).or_default().push(length);
    Ok(SharedMapping {
        id: crate::modules::guest_memory::new_mapping_id(),
        memory: Some(MappingMemory {
            address: address as usize,
            length: len,
            key: Some(key),
            live: true,
            #[cfg(target_os = "linux")]
            vcpu: None,
        }),
    })
}

/// Maps the run page of a vCPU.
#[cfg(target_os = "linux")]
pub(crate) fn map_vcpu(kvm: std::os::fd::RawFd, vcpu: std::os::fd::RawFd, span: Span) -> Result<SharedMapping, RuntimeError> {
    let page = crate::modules::linux::kvm::map_run_page(kvm, vcpu)
        .map_err(|error| RuntimeError::host("linux-kvm", &error).with_span(span))?;
    Ok(SharedMapping {
        id: crate::modules::guest_memory::new_mapping_id(),
        memory: Some(MappingMemory {
            address: page.address,
            length: page.length,
            key: None,
            live: true,
            vcpu: Some(page.vcpu),
        }),
    })
}

pub(crate) fn close_map(mut mapping: SharedMapping, span: Span) -> Result<(), RuntimeError> {
    mapping.close(span)
}

fn range_extents(offset: i64, length: i64, span: Span) -> Result<(i64, i64), RuntimeError> {
    if offset < 0 || length < 0 {
        return Err(RuntimeError::new("fs-file", "range offset and length must not be negative")
            .with_span(span));
    }
    Ok((offset, length))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const F_OFD_SETLK: libc::c_int = libc::F_OFD_SETLK;
#[cfg(any(target_os = "linux", target_os = "macos"))]
const F_OFD_GETLK: libc::c_int = libc::F_OFD_GETLK;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const F_OFD_SETLK: libc::c_int = 0;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const F_OFD_GETLK: libc::c_int = 0;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn ofd_fcntl(
    file: &std::fs::File,
    command: libc::c_int,
    offset: i64,
    length: i64,
    lock_type: libc::c_short,
    span: Span,
) -> Result<libc::flock, RuntimeError> {
    let mut request: libc::flock = unsafe { std::mem::zeroed() };
    request.l_type = lock_type;
    request.l_whence = libc::SEEK_SET as libc::c_short;
    request.l_start = offset as libc::off_t;
    request.l_len = length as libc::off_t;
    request.l_pid = 0;
    let result = unsafe { libc::fcntl(file.as_raw_fd(), command, &mut request as *mut libc::flock) };
    if result < 0 {
        let error = std::io::Error::last_os_error();
        let mut failure = RuntimeError::host("fs-file", &error).with_span(span);
        if command == F_OFD_SETLK {
            let errno = error.raw_os_error().unwrap_or(0);
            if errno == libc::EAGAIN || errno == libc::EACCES {
                failure.facets.push(ErrorFacet::WouldBlock.name().to_string());
            }
        }
        Err(failure)
    } else {
        Ok(request)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn ofd_fcntl(
    _file: &std::fs::File,
    _command: libc::c_int,
    _offset: i64,
    _length: i64,
    _lock_type: libc::c_short,
    span: Span,
) -> Result<libc::flock, RuntimeError> {
    Err(RuntimeError::new("fs-file", "range locks are not supported on this platform").with_span(span))
}

pub(crate) fn set_range(
    file: &std::fs::File,
    offset: i64,
    length: i64,
    mode: RangeMode,
    span: Span,
) -> Result<(), RuntimeError> {
    let (offset, length) = range_extents(offset, length, span)?;
    ofd_fcntl(
        file,
        F_OFD_SETLK,
        offset,
        length,
        mode.lock_type(),
        span,
    )
    .map(|_| ())
}

pub(crate) fn range_blocked(
    file: &std::fs::File,
    offset: i64,
    length: i64,
    mode: RangeMode,
    span: Span,
) -> Result<bool, RuntimeError> {
    let (offset, length) = range_extents(offset, length, span)?;
    if mode == RangeMode::Unlocked {
        return Ok(false);
    }
    let request = ofd_fcntl(
        file,
        F_OFD_GETLK,
        offset,
        length,
        mode.lock_type(),
        span,
    )?;
    Ok(request.l_type != libc::F_UNLCK as libc::c_short)
}
/// The final component of a hidden temporary path beside `path`:
/// `.NAME.RANDOM.tmp`, where `NAME` is the final component of `path`.
///
/// The random part comes from the generator that names the temporary file of
/// `write_atomic`, which draws again when the name is taken. Nothing is
/// created: a producer that must make the path itself, a directory or a file
/// that may not exist yet, could not use a reserved one. The name is therefore
/// unused when this returns and not reserved afterwards.
pub(crate) fn temp_sibling_name(path: &Path, span: Span) -> Result<OsString, RuntimeError> {
    let shown = path.display().to_string();
    let failure = |error: &std::io::Error| {
        let error = RuntimeError::host("fs-temp-sibling", error).with_span(span);
        name_error_path(&shown, Err::<OsString, _>(error)).expect_err("an error stays an error")
    };
    let Some(name) = path.file_name() else {
        return Err(RuntimeError::new(
            "fs-temp-sibling",
            format!("{shown}: path has no final component"),
        )
        .with_span(span));
    };
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let prefix = atomic_temp_prefix(name);
    let mut builder = atomic_temp_builder(&prefix);
    // Nothing is created, so there is nothing to remove when this drops.
    builder.disable_cleanup(true);
    let unused = create_temp(&builder, parent, |candidate| {
        match std::fs::symlink_metadata(candidate) {
            Ok(_) => Err(std::io::ErrorKind::AlreadyExists.into()),
            // A missing directory is the rename's failure to report.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    })
    .map_err(|error| failure(&error))?;
    Ok(unused
        .path()
        .file_name()
        .expect("a generated path has a final component")
        .to_os_string())
}

pub(crate) fn write_atomic(
    path: PathBuf,
    data: &[u8],
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, write_atomic_unnamed(path, data, durability, span))
}

// The replacement gets the mode a plain write would leave: an existing
// file's mode, else 0666 under the umask. tempfile alone creates 0600, which
// would silently make every atomically written file private.
fn write_atomic_unnamed(
    path: PathBuf,
    data: &[u8],
    durability: Durability,
    span: Span,
) -> Result<(), RuntimeError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let existing_mode = match std::fs::metadata(&path) {
        Ok(metadata) => Some(metadata.permissions().mode() & 0o7777),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(RuntimeError::host("fs-write", &error).with_span(span)),
    };
    let prefix = atomic_temp_prefix(path.file_name().unwrap_or_default());
    let mut temp = atomic_temp_file(&prefix, parent, 0o666)
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    if let Some(mode) = existing_mode {
        temp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(mode))
            .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    }
    temp.as_file_mut()
        .write_all(data)
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    durability
        .sync(temp.as_file())
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))?;
    std::fs::rename(temp.path(), path)
        .map_err(|error| RuntimeError::host("fs-write", &error).with_span(span))
}

fn copy_tree_inner(
    source: &Path,
    dest: &Path,
    overwrite: bool,
    follow_symlinks: bool,
    span: Span,
    stats: &mut CopyTreeStats,
) -> Result<(), RuntimeError> {
    let metadata = if follow_symlinks {
        std::fs::metadata(source)
    } else {
        std::fs::symlink_metadata(source)
    }
    .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;

    if metadata.file_type().is_dir() {
        match std::fs::symlink_metadata(dest) {
            Ok(existing) if existing.file_type().is_symlink() => {
                return Err(
                    RuntimeError::new("fs-copy-tree", "destination is a symlink").with_span(span),
                );
            }
            Ok(existing) if !existing.file_type().is_dir() => {
                return Err(
                    RuntimeError::new("fs-copy-tree", "destination is not a directory")
                        .with_span(span),
                );
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(dest)
                    .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
                stats.dirs += 1;
            }
            Err(error) => {
                return Err(RuntimeError::host("fs-copy-tree", &error).with_span(span));
            }
        }
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(metadata.mode() | 0o700))
            .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
        let mut children = std::fs::read_dir(source)
            .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
        children.sort_unstable_by_key(|path| path_bytes(path));
        for child in children {
            let name = child.file_name().ok_or_else(|| {
                RuntimeError::new("fs-copy-tree", "source entry has no file name").with_span(span)
            })?;
            copy_tree_inner(
                &child,
                &dest.join(name),
                overwrite,
                follow_symlinks,
                span,
                stats,
            )?;
        }
        std::fs::set_permissions(dest, std::fs::Permissions::from_mode(metadata.mode()))
            .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
    } else if metadata.file_type().is_file() {
        copy_regular_file(source, dest, &metadata, overwrite, span)?;
        stats.files += 1;
    } else if metadata.file_type().is_symlink() {
        let target = std::fs::read_link(source)
            .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
        copy_symlink(&target, dest, overwrite, span)?;
        stats.symlinks += 1;
    } else {
        return Err(RuntimeError::new(
            "fs-copy-tree",
            format!(
                "source entry is not copyable: {} (mode {:o})",
                source.display(),
                metadata.mode()
            ),
        )
        .with_span(span));
    }
    Ok(())
}

fn copy_regular_file(
    source: &Path,
    dest: &Path,
    metadata: &std::fs::Metadata,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    if let Ok(existing) = std::fs::symlink_metadata(dest) {
        if existing.file_type().is_symlink() {
            return Err(
                RuntimeError::new("fs-copy-tree", "destination is a symlink").with_span(span),
            );
        }
        if existing.file_type().is_dir() {
            return Err(
                RuntimeError::new("fs-copy-tree", "destination is a directory").with_span(span),
            );
        }
        if !overwrite {
            return Err(RuntimeError::new("fs-copy-tree", "destination exists").with_span(span));
        }
    }
    let mut input = std::fs::File::open(source)
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .create_new(!overwrite)
        .open(dest)
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
    truncate_regular_to(&output, 0, "fs-copy-tree", span)?;
    std::io::copy(&mut input, &mut output)
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
    output
        .set_permissions(std::fs::Permissions::from_mode(metadata.mode()))
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))
}

fn copy_symlink(
    target: &Path,
    path: &Path,
    overwrite: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    match std::fs::symlink_metadata(path) {
        Ok(existing) if existing.file_type().is_dir() => {
            return Err(
                RuntimeError::new("fs-copy-tree", "destination is a directory").with_span(span),
            );
        }
        Ok(_) if !overwrite => {
            return Err(RuntimeError::new("fs-copy-tree", "destination exists").with_span(span));
        }
        Ok(_) => {
            std::fs::remove_file(path)
                .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(RuntimeError::host("fs-copy-tree", &error).with_span(span));
        }
    }
    std::os::unix::fs::symlink(target, path)
        .map_err(|error| RuntimeError::host("fs-copy-tree", &error).with_span(span))
}

fn copy_tree_record(stats: CopyTreeStats) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("files"), Value::Int(stats.files)),
        (Arc::from("dirs"), Value::Int(stats.dirs)),
        (Arc::from("symlinks"), Value::Int(stats.symlinks)),
    ]))
}

fn clean_relative_manifest_path(path: &Path, span: Span) -> Result<PathBuf, RuntimeError> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => clean.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(RuntimeError::new(
                    "fs-remove-manifest",
                    "manifest paths must be relative and cannot contain `..`",
                )
                .with_span(span));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(
            RuntimeError::new("fs-remove-manifest", "manifest path cannot be empty")
                .with_span(span),
        );
    }
    Ok(clean)
}

fn collect_manifest_parents(relative: &Path, parents: &mut Vec<PathBuf>) {
    let mut current = relative.parent();
    while let Some(parent) = current {
        if parent.as_os_str().is_empty() {
            break;
        }
        parents.push(parent.to_path_buf());
        current = parent.parent();
    }
}

fn remove_manifest_record(stats: RemoveManifestStats) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("removed"), Value::Int(stats.removed)),
        (Arc::from("missing"), Value::Int(stats.missing)),
        (Arc::from("pruned_dirs"), Value::Int(stats.pruned_dirs)),
    ]))
}

fn metadata_for_owner_policy(
    path: &Path,
    follow_symlinks: bool,
    kind: &'static str,
    span: Span,
) -> Result<std::fs::Metadata, RuntimeError> {
    let result = if follow_symlinks {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    result.map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}

fn uid_value(uid: i64, kind: &'static str, span: Span) -> Result<u32, RuntimeError> {
    u32::try_from(uid).map_err(|_| RuntimeError::new(kind, "uid is out of range").with_span(span))
}

fn gid_value(gid: i64, kind: &'static str, span: Span) -> Result<u32, RuntimeError> {
    u32::try_from(gid).map_err(|_| RuntimeError::new(kind, "gid is out of range").with_span(span))
}

/// An optional id for `chown(2)`: `None` leaves it unchanged, and the all-ones
/// value the kernel reads as "unchanged" is not a valid id.
fn uid_value_opt(
    uid: Option<i64>,
    kind: &'static str,
    span: Span,
) -> Result<Option<rustix::process::Uid>, RuntimeError> {
    id_value_opt(uid, "uid", kind, span).map(|id| id.map(rustix::process::Uid::from_raw))
}

fn gid_value_opt(
    gid: Option<i64>,
    kind: &'static str,
    span: Span,
) -> Result<Option<Gid>, RuntimeError> {
    id_value_opt(gid, "gid", kind, span).map(|id| id.map(Gid::from_raw))
}

fn id_value_opt(
    id: Option<i64>,
    what: &str,
    kind: &'static str,
    span: Span,
) -> Result<Option<u32>, RuntimeError> {
    id.map(|id| {
        u32::try_from(id)
            .ok()
            .filter(|id| *id != u32::MAX)
            .ok_or_else(|| {
                RuntimeError::new(kind, format!("{what} is out of range")).with_span(span)
            })
    })
    .transpose()
}

fn pathbuf_from_path_value(path: &PathValue) -> PathBuf {
    PathBuf::from(OsString::from_vec(path.bytes.clone()))
}

/// Everything needed to drive an ignore-backed recursive filesystem walk.
#[derive(Clone)]
pub(crate) struct WalkSpec {
    root: PathBuf,
    gitignore: bool,
    stat: bool,
    hidden: bool,
    emit: WalkEmit,
    ext_filter: Option<WalkExtFilter>,
    ignore_names: Option<Vec<String>>,
    span: Span,
}

impl WalkSpec {
    fn entry_matches(&self, path: &Path, file_type: std::fs::FileType) -> bool {
        match self.emit {
            WalkEmit::All => true,
            WalkEmit::Files => {
                file_type.is_file()
                    && self
                        .ext_filter
                        .as_ref()
                        .is_none_or(|filter| filter.matches(path))
            }
            WalkEmit::Dirs => file_type.is_dir(),
        }
    }
}

/// A `LiveStream` for an ignore-backed recursive walk. Lazy: traversal is not
/// started until the first `next()`.
pub(crate) enum IgnoreWalkStream {
    Pending(WalkSpec),
    Running {
        iter: Box<ignore::Walk>,
        spec: WalkSpec,
    },
}

impl LiveStream for IgnoreWalkStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        if let Self::Pending(spec) = self {
            let builder = ignore_walk_builder(&spec.root, spec.hidden, spec.gitignore, spec.gitignore, spec.ignore_names.as_deref());
            *self = Self::Running {
                iter: Box::new(builder.build()),
                spec: spec.clone(),
            };
        }
        let Self::Running { iter, spec } = self else {
            return Ok(None);
        };
        loop {
            let Some(result) = iter.next() else {
                return Ok(None);
            };
            let item = match result {
                Ok(entry) => match raw_walk_entry(spec, entry) {
                    Ok(Some(entry)) => entry,
                    Ok(None) => continue,
                    Err(error) => return Err(error),
                },
                Err(error) => {
                    return Err(RuntimeError::host("fs-walk", &error).with_span(spec.span));
                }
            };
            return item.record(spec.stat, spec.span).map(Some);
        }
    }
}

fn ignore_walk_builder(root: &Path, hidden: bool, ignore_files: bool, gitignore: bool, names: Option<&[String]>) -> ignore::WalkBuilder {
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(!hidden)
        .ignore(ignore_files)
        .parents(ignore_files || gitignore)
        .git_ignore(gitignore)
        .git_global(gitignore)
        .git_exclude(gitignore)
        .require_git(false);
    if ignore_files {
        if let Some(names) = names {
            for name in names { builder.add_custom_ignore_filename(name); }
        } else {
            builder.add_custom_ignore_filename(".fdignore");
        }
    }
    builder
}

struct RawWalkEntry {
    path: PathBuf,
    file_type: std::fs::FileType,
}

impl RawWalkEntry {
    fn record(self, stat: bool, span: Span) -> Result<Value, RuntimeError> {
        if stat {
            let metadata = std::fs::symlink_metadata(&self.path)
                .map_err(|error| RuntimeError::host("fs-walk", &error).with_span(span))?;
            fs_entry_record(&self.path, &metadata)
        } else {
            Ok(Value::FsEntry(FsEntryValue::new(self.path, self.file_type)))
        }
    }
}

fn raw_walk_entry(
    spec: &WalkSpec,
    entry: ignore::DirEntry,
) -> Result<Option<RawWalkEntry>, RuntimeError> {
    let Some(file_type) = entry.file_type() else {
        return Ok(None);
    };
    let path = entry.path();
    if !spec.entry_matches(path, file_type) {
        return Ok(None);
    }
    Ok(Some(RawWalkEntry {
        path: entry.into_path(),
        file_type,
    }))
}

pub(crate) fn fs_entry_record(
    path: &Path,
    metadata: &std::fs::Metadata,
) -> Result<Value, RuntimeError> {
    let mode = metadata.mode() as i64;
    Ok(Value::Record(RecordMap::shaped(
        &FS_ENTRY_SHAPE,
        vec![
            Value::Int(metadata.atime()),
            Value::Int(metadata.blocks() as i64),
            Value::Bool(mode_executable(mode)),
            Value::Str(
                path.extension()
                    .map(|name| Arc::<str>::from(name.to_string_lossy().as_ref()))
                    .unwrap_or_else(|| "".into()),
            ),
            Value::Int(metadata.gid() as i64),
            Value::Bool(mode_group_executable(mode)),
            Value::Str(if metadata.file_type().is_dir() {
                V_KIND_DIR.clone()
            } else if metadata.file_type().is_file() {
                V_KIND_FILE.clone()
            } else if metadata.file_type().is_symlink() {
                V_KIND_SYMLINK.clone()
            } else {
                V_KIND_OTHER.clone()
            }),
            Value::Int(mode),
            Value::Int(metadata.mtime()),
            Value::Str(
                path.file_name()
                    .map(|name| Arc::<str>::from(name.to_string_lossy().as_ref()))
                    .unwrap_or_else(|| "".into()),
            ),
            Value::Bytes(
                path.file_name()
                    .map(|name| name.as_bytes().to_vec())
                    .unwrap_or_default(),
            ),
            Value::Bool(mode_other_executable(mode)),
            Value::Bool(mode_owner_executable(mode)),
            Value::Path(crate::runtime::value::PathValue::new(path_bytes(path))?),
            Value::Bool(mode_setgid(mode)),
            Value::Bool(mode_setuid(mode)),
            Value::Int(metadata.len() as i64),
            Value::Bool(mode_sticky(mode)),
            Value::Int(metadata.uid() as i64),
            Value::Bool(mode_world_writable(mode)),
        ],
    )))
}

/// Whether `name` is `.LEAF.RANDOM.tmp` with six letters and digits.
#[cfg(test)]
pub(crate) fn is_temp_name_of(name: &OsStr, leaf: &str) -> bool {
    let name = name.to_string_lossy();
    let Some(random) = name
        .strip_prefix(&format!(".{leaf}."))
        .and_then(|rest| rest.strip_suffix(".tmp"))
    else {
        return false;
    };
    random.len() == 6 && random.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The names created in `directory` while `action` runs, as the kernel
/// reports them, so the name a write stages under is seen even though the
/// write removes or renames it before returning.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn names_created_during(directory: &Path, action: impl FnOnce()) -> Vec<OsString> {
    use rustix::fs::inotify;
    let events = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)
        .expect("create an inotify descriptor");
    inotify::add_watch(&events, directory, inotify::WatchFlags::CREATE).expect("watch the directory");
    action();
    let mut buffer = [std::mem::MaybeUninit::<u8>::uninit(); 16 * 1024];
    let mut reader = inotify::Reader::new(&events, &mut buffer);
    let mut names = Vec::new();
    loop {
        match reader.next() {
            Ok(event) => names.extend(event.file_name().map(|name| OsStr::from_bytes(name.to_bytes()).to_os_string())),
            Err(error) if error == rustix::io::Errno::AGAIN => return names,
            Err(error) => panic!("read inotify events: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AtomicReplace, Durability, df_capacity_percent, is_temp_name_of, list_filesystem, mount_for,
        mount_listing_skips, mounts, rooted_children, rooted_write_atomic,
    };
    #[cfg(target_os = "linux")]
    use super::names_created_during;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    use crate::runtime::value::Value;
    use crate::source::{SourceId, Span};
    use std::path::Path;
    use xsh_root::Root;

    fn test_span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    #[test]
    fn shared_map_u16_round_trips_across_mappings_and_orders() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("data");
        std::fs::write(&path, vec![0u8; 16]).unwrap();
        let file = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let other = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let first = super::map_shared(&file, 16, test_span()).unwrap();
        let second = super::map_shared(&other, 16, test_span()).unwrap();
        first
            .store_u16(0, 0x1234, super::MemoryOrder::Relaxed, test_span())
            .unwrap();
        assert_eq!(
            second.load_u16(0, super::MemoryOrder::Relaxed, test_span()).unwrap(),
            0x1234
        );
        assert_eq!(first.read_bytes(0, 2, test_span()).unwrap(), 0x1234u16.to_ne_bytes());
        second
            .store_u16(2, u64::from(u16::MAX), super::MemoryOrder::Release, test_span())
            .unwrap();
        assert_eq!(
            first.load_u16(2, super::MemoryOrder::Acquire, test_span()).unwrap(),
            u16::MAX
        );
        first
            .store_u16(14, 7, super::MemoryOrder::SeqCst, test_span())
            .unwrap();
        assert_eq!(
            second.load_u16(14, super::MemoryOrder::SeqCst, test_span()).unwrap(),
            7
        );
        first
            .store_u32(4, 0x1122_3344, super::MemoryOrder::Release, test_span())
            .unwrap();
        assert_eq!(
            second.load_u32(4, super::MemoryOrder::Acquire, test_span()).unwrap(),
            0x1122_3344
        );
        assert_eq!(
            first.read_bytes(4, 4, test_span()).unwrap(),
            0x1122_3344u32.to_ne_bytes()
        );
        assert_eq!(
            first.read_bytes(2, 2, test_span()).unwrap(),
            u16::MAX.to_ne_bytes()
        );
    }

    #[test]
    fn shared_map_u16_refuses_misaligned_out_of_range_value_and_orders() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("data");
        std::fs::write(&path, vec![0xABu8; 16]).unwrap();
        let file = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let mapping = super::map_shared(&file, 16, test_span()).unwrap();
        let before = mapping.read_bytes(0, 16, test_span()).unwrap();
        let span = test_span();
        let error = mapping.load_u16(1, super::MemoryOrder::SeqCst, span).unwrap_err();
        assert_eq!(error.kind, "fs-map");
        assert_eq!(error.message, "load_u16 offset must be aligned to 2 bytes");
        let error = mapping
            .store_u16(1, 0x0102, super::MemoryOrder::SeqCst, span)
            .unwrap_err();
        assert_eq!(error.kind, "fs-map");
        assert_eq!(error.message, "store_u16 offset must be aligned to 2 bytes");
        for offset in [16u64, 18] {
            let error = mapping.load_u16(offset, super::MemoryOrder::SeqCst, span).unwrap_err();
            assert_eq!(error.kind, "fs-map");
            assert_eq!(error.message, "range exceeds the mapped length");
            let error = mapping
                .store_u16(offset, 1, super::MemoryOrder::SeqCst, span)
                .unwrap_err();
            assert_eq!(error.kind, "fs-map");
            assert_eq!(error.message, "range exceeds the mapped length");
        }
        let error = mapping
            .store_u16(0, 65_536, super::MemoryOrder::SeqCst, span)
            .unwrap_err();
        assert_eq!(error.kind, "fs-map");
        assert_eq!(error.message, "store_u16 value must fit in 16 bits");
        for order in [super::MemoryOrder::Release, super::MemoryOrder::AcqRel] {
            let error = mapping.load_u16(0, order, span).unwrap_err();
            assert_eq!(error.kind, "fs-map");
            assert_eq!(
                error.message,
                "load_u16 requires Relaxed, Acquire or SeqCst memory order"
            );
        }
        for order in [super::MemoryOrder::Acquire, super::MemoryOrder::AcqRel] {
            let error = mapping.store_u16(0, 1, order, span).unwrap_err();
            assert_eq!(error.kind, "fs-map");
            assert_eq!(
                error.message,
                "store_u16 requires Relaxed, Release or SeqCst memory order"
            );
        }
        let error = mapping.load_u32(2, super::MemoryOrder::SeqCst, span).unwrap_err();
        assert_eq!(error.message, "load_u32 offset must be aligned to 4 bytes");
        let error = mapping
            .store_u32(2, 1, super::MemoryOrder::SeqCst, span)
            .unwrap_err();
        assert_eq!(error.message, "store_u32 offset must be aligned to 4 bytes");
        let error = mapping
            .store_u32(0, 1 << 32, super::MemoryOrder::SeqCst, span)
            .unwrap_err();
        assert_eq!(error.message, "store_u32 value must fit in 32 bits");
        for order in [super::MemoryOrder::Release, super::MemoryOrder::AcqRel] {
            let error = mapping.load_u32(0, order, span).unwrap_err();
            assert_eq!(
                error.message,
                "load_u32 requires Relaxed, Acquire or SeqCst memory order"
            );
        }
        assert_eq!(mapping.read_bytes(0, 16, span).unwrap(), before);
        mapping
            .store_u16(14, 0x0102, super::MemoryOrder::Relaxed, span)
            .unwrap();
        assert_eq!(
            mapping.load_u16(14, super::MemoryOrder::Relaxed, span).unwrap(),
            0x0102
        );
    }

    #[test]
    fn create_path_refuses_existing_files_and_leaf_symlinks() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("target");
        super::create_path(target.clone(), b"original", test_span()).unwrap();
        let error = super::create_path(target.clone(), b"replacement", test_span()).unwrap_err();
        assert_eq!(error.errno(), Some(i64::from(libc::EEXIST)));
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        let link = directory.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(super::create_path(link.clone(), b"replacement", test_span()).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
        std::fs::remove_file(&target).unwrap();
        assert!(super::create_path(link, b"replacement", test_span()).is_err());
        assert!(!target.exists());
    }

    #[test]
    fn rooted_mkdir_with_parents_accepts_directories_a_racing_caller_creates() {
        let directory = tempfile::tempdir().unwrap();
        let barrier = std::sync::Barrier::new(4);
        let failures = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let root = Root::open(directory.path()).unwrap();
                    for round in 0..500 {
                        barrier.wait();
                        if let Err(error) = super::rooted_mkdir(&root, Path::new(&format!("{round}/a/b/c")), None, true, test_span()) {
                            failures.lock().unwrap().push(error);
                        }
                    }
                });
            }
        });
        let failures = failures.into_inner().unwrap();
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn rooted_mkdir_with_parents_refuses_entries_that_are_no_directory_in_the_root() {
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("file"), b"").unwrap();
        std::os::unix::fs::symlink("missing", directory.path().join("dangling")).unwrap();
        std::os::unix::fs::symlink(outside.path(), directory.path().join("escape")).unwrap();
        let root = Root::open(directory.path()).unwrap();
        for name in ["file", "dangling", "escape"] {
            for path in [name.to_owned(), format!("{name}/below")] {
                assert!(super::rooted_mkdir(&root, Path::new(&path), None, true, test_span()).is_err(), "{path}");
            }
        }
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
        assert!(!directory.path().join("missing").exists());
    }

    #[test]
    fn create_path_has_exactly_one_concurrent_writer() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("target");
        let barrier = std::sync::Barrier::new(2);
        let results = std::thread::scope(|scope| {
            let workers = [b"first", b"other"].map(|data| {
                let target = target.clone();
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    (data, super::create_path(target, data, test_span()))
                })
            });
            workers.map(|worker| worker.join().unwrap())
        });
        let winners: Vec<_> = results.iter().filter(|(_, result)| result.is_ok()).collect();
        assert_eq!(winners.len(), 1);
        assert_eq!(std::fs::read(target).unwrap(), winners[0].0);
        let loser = results.iter().find_map(|(_, result)| result.as_ref().err()).unwrap();
        assert_eq!(loser.errno(), Some(i64::from(libc::EEXIST)));
    }

    fn install_options(overwrite: bool) -> super::RootedInstallOptions {
        super::RootedInstallOptions {
            mode: 0o640,
            parents: true,
            overwrite,
            span: test_span(),
        }
    }

    #[test]
    fn rooted_install_keeps_the_prior_file_when_the_copy_fails() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("out"), b"prior").unwrap();
        std::fs::create_dir(directory.path().join("unreadable")).unwrap();
        let root = Root::open(directory.path()).unwrap();
        let result = super::rooted_install_file(
            &root,
            Path::new("unreadable"),
            &root,
            Path::new("out"),
            install_options(true),
        );
        assert!(result.is_err());
        assert_eq!(std::fs::read(directory.path().join("out")).unwrap(), b"prior");
        let mut names: Vec<_> = std::fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["out", "unreadable"]);
    }

    #[test]
    fn rooted_install_refuses_to_replace_without_overwrite_and_never_shows_a_partial_file() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("src"), b"new").unwrap();
        std::fs::write(directory.path().join("out"), b"prior").unwrap();
        let root = Root::open(directory.path()).unwrap();
        let refused = super::rooted_install_file(
            &root,
            Path::new("src"),
            &root,
            Path::new("out"),
            install_options(false),
        );
        assert!(refused.is_err());
        assert_eq!(std::fs::read(directory.path().join("out")).unwrap(), b"prior");
        super::rooted_install_file(
            &root,
            Path::new("src"),
            &root,
            Path::new("nested/fresh"),
            install_options(false),
        )
        .unwrap();
        let installed = directory.path().join("nested/fresh");
        assert_eq!(std::fs::read(&installed).unwrap(), b"new");
        assert_eq!(std::fs::metadata(&installed).unwrap().permissions().mode() & 0o7777, 0o640);
        assert_eq!(std::fs::read_dir(directory.path().join("nested")).unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rooted_install_stages_its_file_under_the_atomic_name() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("src"), b"new").unwrap();
        let root = Root::open(directory.path()).unwrap();
        let created = names_created_during(directory.path(), || {
            super::rooted_install_file(&root, Path::new("src"), &root, Path::new("out"), install_options(false)).unwrap();
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "out"), "{created:?}");
        assert_eq!(std::fs::read(directory.path().join("out")).unwrap(), b"new");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn install_stages_its_file_under_the_atomic_name() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("src");
        let dest = directory.path().join("out");
        std::fs::write(&source, b"new").unwrap();
        let created = names_created_during(directory.path(), || {
            super::install_file(source.clone(), dest.clone(), 0o640, false, false, None, None, test_span()).unwrap();
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "out"), "{created:?}");
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    }

    fn atomic_fixture() -> (tempfile::TempDir, Root) {
        let directory = tempfile::tempdir().expect("create atomic write fixture");
        let root = Root::open(directory.path()).expect("open atomic write fixture");
        (directory, root)
    }

    fn write_atomic_for_test(
        root: &Root,
        name: &str,
        data: &[u8],
        mode: Option<u32>,
        replace: AtomicReplace,
    ) -> Result<(), crate::runtime::value::RuntimeError> {
        rooted_write_atomic(root, Path::new(name), data, mode, replace, Durability::Full, test_span())
    }

    fn stray_temporaries(directory: &Path) -> usize {
        std::fs::read_dir(directory)
            .expect("list fixture")
            .filter(|entry| {
                let name = entry.as_ref().expect("fixture entry").file_name();
                let name = name.to_string_lossy();
                name.starts_with('.') && name.ends_with(".tmp")
            })
            .count()
    }

    // Linux filesystems hold a name to 255 bytes and cannot store this one.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_atomic_write_reaches_a_name_whose_cut_would_split_a_character() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("é".repeat(200));
        super::write_atomic(path.clone(), b"first", Durability::Full, test_span()).unwrap();
        super::write_atomic(path.clone(), b"second", Durability::Full, test_span()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rooted_write_atomic_stages_its_file_as_a_hidden_tmp_sibling() {
        let (directory, root) = atomic_fixture();
        let created = names_created_during(directory.path(), || {
            write_atomic_for_test(&root, "target", b"data", None, AtomicReplace::Any).unwrap();
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "target"), "{created:?}");
        assert_eq!(std::fs::read(directory.path().join("target")).unwrap(), b"data");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_rooted_write_stages_under_the_same_form_and_removes_it() {
        let (directory, root) = atomic_fixture();
        std::fs::create_dir(directory.path().join("dir")).unwrap();
        let created = names_created_during(directory.path(), || {
            let error = write_atomic_for_test(&root, "dir", b"data", None, AtomicReplace::RegularOrAbsent)
                .unwrap_err();
            assert_eq!(error.errno(), Some(i64::from(libc::EISDIR)));
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "dir"), "{created:?}");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn path_write_atomic_stages_its_file_as_a_hidden_tmp_sibling() {
        let directory = tempfile::tempdir().expect("create atomic write fixture");
        let target = directory.path().join("target");
        let created = names_created_during(directory.path(), || {
            super::write_atomic(target.clone(), b"data", Durability::Full, test_span()).unwrap();
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "target"), "{created:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"data");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_path_write_atomic_stages_under_the_same_form_and_removes_it() {
        let directory = tempfile::tempdir().expect("create atomic write fixture");
        let target = directory.path().join("dir");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("child"), b"child").unwrap();
        let created = names_created_during(directory.path(), || {
            assert!(super::write_atomic(target.clone(), b"data", Durability::Full, test_span()).is_err());
        });
        assert_eq!(created.len(), 1, "{created:?}");
        assert!(is_temp_name_of(&created[0], "dir"), "{created:?}");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[test]
    fn temp_sibling_names_the_same_form_without_creating_it() {
        let directory = tempfile::tempdir().expect("create atomic write fixture");
        let target = directory.path().join("image.tar");
        let first = super::temp_sibling_name(&target, test_span()).unwrap();
        let second = super::temp_sibling_name(&target, test_span()).unwrap();
        assert!(is_temp_name_of(&first, "image.tar"), "{first:?}");
        assert!(is_temp_name_of(&second, "image.tar"), "{second:?}");
        assert_ne!(first, second);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn rooted_write_atomic_sets_the_requested_mode_regardless_of_umask() {
        let (directory, root) = atomic_fixture();
        write_atomic_for_test(&root, "public", b"data", Some(0o644), AtomicReplace::Any).unwrap();
        write_atomic_for_test(&root, "private", b"data", Some(0o600), AtomicReplace::Any).unwrap();
        let mode = |name: &str| {
            std::fs::metadata(directory.path().join(name)).unwrap().permissions().mode() & 0o7777
        };
        assert_eq!(mode("public"), 0o644);
        assert_eq!(mode("private"), 0o600);
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[test]
    fn regular_or_absent_replaces_a_regular_file_and_creates_an_absent_one() {
        let (directory, root) = atomic_fixture();
        write_atomic_for_test(&root, "file", b"one", None, AtomicReplace::RegularOrAbsent).unwrap();
        write_atomic_for_test(&root, "file", b"two", None, AtomicReplace::RegularOrAbsent).unwrap();
        assert_eq!(std::fs::read(directory.path().join("file")).unwrap(), b"two");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[test]
    fn regular_or_absent_refuses_a_symlink_directory_and_special_file_untouched() {
        let (directory, root) = atomic_fixture();
        let outside = directory.path().join("outside");
        std::fs::write(&outside, b"outside").unwrap();
        std::os::unix::fs::symlink(&outside, directory.path().join("link")).unwrap();
        std::os::unix::fs::symlink("missing", directory.path().join("dangling")).unwrap();
        std::fs::create_dir(directory.path().join("dir")).unwrap();
        let fifo = std::ffi::CString::new(directory.path().join("fifo").as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        for (name, errno) in [
            ("link", libc::ELOOP),
            ("dangling", libc::ELOOP),
            ("dir", libc::EISDIR),
            ("fifo", libc::EEXIST),
        ] {
            let error =
                write_atomic_for_test(&root, name, b"new", None, AtomicReplace::RegularOrAbsent)
                    .unwrap_err();
            assert_eq!(error.errno(), Some(i64::from(errno)), "{name}");
        }
        assert_eq!(std::fs::read(&outside).unwrap(), b"outside");
        assert_eq!(std::fs::read_link(directory.path().join("link")).unwrap(), outside);
        assert!(directory.path().join("dir").is_dir());
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[test]
    fn any_replaces_a_symlink_itself_and_not_its_target() {
        let (directory, root) = atomic_fixture();
        let outside = directory.path().join("outside");
        std::fs::write(&outside, b"outside").unwrap();
        std::os::unix::fs::symlink(&outside, directory.path().join("link")).unwrap();
        write_atomic_for_test(&root, "link", b"new", None, AtomicReplace::Any).unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"outside");
        assert_eq!(std::fs::read(directory.path().join("link")).unwrap(), b"new");
        assert!(!std::fs::symlink_metadata(directory.path().join("link")).unwrap().file_type().is_symlink());
    }

    #[test]
    fn a_failed_rename_keeps_the_old_content_and_removes_the_temporary() {
        let (directory, root) = atomic_fixture();
        std::fs::create_dir(directory.path().join("dir")).unwrap();
        std::fs::write(directory.path().join("dir/child"), b"child").unwrap();
        let error = write_atomic_for_test(&root, "dir", b"new", None, AtomicReplace::Any).unwrap_err();
        assert!(error.errno().is_some());
        assert_eq!(std::fs::read(directory.path().join("dir/child")).unwrap(), b"child");
        assert_eq!(stray_temporaries(directory.path()), 0);
    }

    #[test]
    fn replace_policy_names_are_a_closed_set() {
        assert!(AtomicReplace::parse("regular_or_absent", test_span()).is_ok());
        assert!(AtomicReplace::parse("regular", test_span()).is_err());
    }

    #[test]
    fn mount_listing_skips_only_a_permission_refusal() {
        use rustix::io::Errno;
        assert!(mount_listing_skips(Errno::ACCESS));
        assert!(mount_listing_skips(Errno::PERM));
        for errno in [Errno::NOENT, Errno::IO, Errno::NOTCONN, Errno::STALE] {
            assert!(!mount_listing_skips(errno), "{errno:?}");
        }
    }

    #[test]
    fn df_capacity_percent_matches_busybox_df() {
        assert_eq!(df_capacity_percent(74, 26), 74);
        assert_eq!(df_capacity_percent(741, 259), 75);
        assert_eq!(df_capacity_percent(0, 0), 0);
        assert_eq!(df_capacity_percent(74, 27), 74);
    }

    #[test]
    fn mounts_include_root_and_positive_counters() {
        let mounts = mounts(test_span()).expect("read mounts");
        let mut includes_root = false;
        while let Some(mount) = mounts.next_live(test_span()).expect("read mount") {
            if let Value::Record(record) = mount
                && record.get("mounted_on")
                    == Some(&Value::Path(
                        crate::runtime::value::PathValue::from_text("/").expect("root path"),
                    ))
            {
                includes_root = true;
                break;
            }
        }
        assert!(includes_root);
        let root = mount_for(Path::new("/"), test_span()).expect("root mount");
        assert_eq!(root.mounted_on, Path::new("/"));
        assert!(root.blocks_1k > 0);
    }

    #[test]
    fn unordered_directory_listing_is_lazy() {
        let root = tempfile::tempdir().expect("create directory listing fixture");
        std::fs::write(root.path().join("first.txt"), "first").expect("write first entry");
        std::fs::create_dir(root.path().join("nested")).expect("create nested entry");
        let listing = list_filesystem(root.path().to_path_buf(), false, false, test_span())
            .expect("list directory");

        assert!(listing.source.is_some());
        assert!(listing.items.is_empty());
    }

    #[test]
    fn listing_skips_an_entry_removed_after_readdir_returned_it() {
        let root = tempfile::tempdir().expect("create directory listing fixture");
        for name in ["a", "b", "c"] {
            std::fs::write(root.path().join(name), name).expect("write entry");
        }
        let listing = list_filesystem(root.path().to_path_buf(), true, false, test_span())
            .expect("list directory");
        let first = listing
            .next_live(test_span())
            .expect("pull first entry")
            .expect("first entry exists");
        assert!(matches!(first, Value::Record(_)));
        for name in ["a", "b", "c"] {
            let _ = std::fs::remove_file(root.path().join(name));
        }
        assert!(
            listing
                .next_live(test_span())
                .expect("a removed entry is skipped, not an error")
                .is_none()
        );
    }

    #[test]
    fn listing_a_removed_directory_still_fails() {
        let root = tempfile::tempdir().expect("create directory listing fixture");
        let gone = root.path().join("gone");
        std::fs::create_dir(&gone).expect("create directory");
        std::fs::remove_dir(&gone).expect("remove directory");
        for ordered in [false, true] {
            let error = list_filesystem(gone.clone(), true, ordered, test_span())
                .expect_err("a missing directory fails");
            assert_eq!(error.errno(), Some(i64::from(libc::ENOENT)));
            assert!(error.message.contains(&gone.display().to_string()));
        }
    }

    #[test]
    fn listing_error_names_the_entry_not_the_directory() {
        if rustix::process::geteuid().is_root() {
            return;
        }
        let root = tempfile::tempdir().expect("create directory listing fixture");
        std::fs::write(root.path().join("entry"), "x").expect("write entry");
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o444))
            .expect("drop search permission");
        let listing = list_filesystem(root.path().to_path_buf(), true, false, test_span())
            .expect("list directory");
        let outcome = listing.next_live(test_span());
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o755))
            .expect("restore permission");
        let error = outcome.expect_err("an unreadable entry is an error");
        assert_eq!(error.errno(), Some(i64::from(libc::EACCES)));
        assert!(
            error
                .message
                .starts_with(&root.path().join("entry").display().to_string()),
            "{}",
            error.message
        );
    }

    #[test]
    fn rooted_children_returns_relative_paths() {
        let directory = tempfile::tempdir().expect("create rooted children fixture");
        std::fs::create_dir(directory.path().join("nested")).expect("create nested directory");
        std::fs::write(directory.path().join("nested/file"), "data").expect("write child");
        let root = Root::open(directory.path()).expect("open rooted children fixture");
        let result = rooted_children(&root, Path::new("nested"), 65_536, true, test_span())
            .expect("list rooted children");

        assert_eq!(result.children, [Path::new("nested/file")]);
        assert!(result.children.iter().all(|path| {
            crate::sema::validated::is_rel_path(&crate::runtime::process::path_bytes(path))
        }));
    }
}
