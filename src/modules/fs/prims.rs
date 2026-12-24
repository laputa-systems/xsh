//! Typed filesystem primitives for file utilities: complete metadata with
//! no-follow control, ownership, mode and nanosecond timestamps, device nodes,
//! raw statvfs, sparse and efficient copy, and atomic no-clobber rename.
//! Every failure is a host error that carries its errno.

use super::{gid_value_opt, name_error_path, uid_value_opt};
use crate::runtime::value::{RecordMap, RuntimeError, Value};
use crate::source::Span;
use rustix::fs::{self as rfs, AtFlags, CWD, Mode, StatVfsMountFlags, Timespec, Timestamps};
use rustix::fs::{UTIME_NOW, UTIME_OMIT};
use std::fs::File;
use std::io::{Read, Write};
#[cfg(target_os = "linux")]
use std::io::{Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xsh_root::Root;

const NANOS: i64 = 1_000_000_000;

fn key(name: &str) -> Arc<str> {
    Arc::from(name)
}

fn time_ns(seconds: i64, nanos: i64) -> Value {
    Value::Int(seconds.saturating_mul(NANOS).saturating_add(nanos))
}

fn kind_name(file_type: std::fs::FileType) -> &'static str {
    if file_type.is_dir() {
        "dir"
    } else if file_type.is_file() {
        "file"
    } else if file_type.is_symlink() {
        "symlink"
    } else if file_type.is_fifo() {
        "fifo"
    } else if file_type.is_socket() {
        "socket"
    } else if file_type.is_block_device() {
        "block"
    } else if file_type.is_char_device() {
        "char"
    } else {
        "other"
    }
}

pub(crate) fn stat(path: PathBuf, follow: bool, span: Span) -> Result<Value, RuntimeError> {
    let shown = path.display().to_string();
    name_error_path(&shown, stat_unnamed(path, follow, span))
}

fn lookup_metadata(path: &Path, follow: bool) -> std::io::Result<std::fs::Metadata> {
    if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    }
}

pub(crate) fn path_kind(
    path: &Path,
    follow: bool,
    span: Span,
) -> Result<Option<&'static str>, RuntimeError> {
    match lookup_metadata(path, follow) {
        Ok(metadata) => Ok(Some(kind_name(metadata.file_type()))),
        Err(error) if matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        ) => Ok(None),
        Err(error) => name_error_path(
            &path.display().to_string(),
            Err(RuntimeError::host("fs-stat", &error).with_span(span)),
        ),
    }
}

fn stat_unnamed(path: PathBuf, follow: bool, span: Span) -> Result<Value, RuntimeError> {
    let metadata = lookup_metadata(&path, follow)
        .map_err(|error| RuntimeError::host("fs-stat", &error).with_span(span))?;
    Ok(stat_from_metadata(&metadata))
}

fn stat_from_metadata(metadata: &std::fs::Metadata) -> Value {
    let birth = metadata
        .created()
        .ok()
        .and_then(|created| created.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(Value::Null, |since| {
            time_ns(since.as_secs() as i64, i64::from(since.subsec_nanos()))
        });
    Value::Record(RecordMap::from([
        (
            key("kind"),
            Value::Str(kind_name(metadata.file_type()).into()),
        ),
        (key("mode"), Value::Int(i64::from(metadata.mode()))),
        (key("size"), Value::Int(metadata.len() as i64)),
        (key("blocks_512"), Value::Int(metadata.blocks() as i64)),
        (key("blksize"), Value::Int(metadata.blksize() as i64)),
        (key("uid"), Value::Int(i64::from(metadata.uid()))),
        (key("gid"), Value::Int(i64::from(metadata.gid()))),
        (key("nlink"), Value::Int(metadata.nlink() as i64)),
        (key("dev"), Value::Int(metadata.dev() as i64)),
        (key("ino"), Value::Int(metadata.ino() as i64)),
        (key("rdev"), Value::Int(metadata.rdev() as i64)),
        (
            key("atime_ns"),
            time_ns(metadata.atime(), metadata.atime_nsec()),
        ),
        (
            key("mtime_ns"),
            time_ns(metadata.mtime(), metadata.mtime_nsec()),
        ),
        (
            key("ctime_ns"),
            time_ns(metadata.ctime(), metadata.ctime_nsec()),
        ),
        (key("birth_ns"), birth),
    ]))
}

/// The `fs.stat` record of an open descriptor, from fstat of the
/// descriptor rather than of a path that names it.
pub(crate) fn fd_stat(fd: std::os::fd::BorrowedFd<'_>) -> std::io::Result<Value> {
    // A duplicate shares the open file description, so its metadata is the
    // descriptor's; std reads it with statx on Linux, as fs.stat does.
    let file = File::from(fd.try_clone_to_owned()?);
    Ok(stat_from_metadata(&file.metadata()?))
}

/// Stats a rooted child relative to its open parent descriptor instead of
/// rebuilding a host pathname.
pub(crate) fn stat_root(
    root: &Root,
    path: &Path,
    follow_symlinks: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    stat_root_entry(root, path, follow_symlinks)
        .map_err(|error| RuntimeError::host("fs-root-stat", &error).with_span(span))
}

/// The rooted stat as the host error it failed with, so a caller that maps
/// some failures to an answer can look at the kind of error first.
pub(crate) fn stat_root_entry(
    root: &Root,
    path: &Path,
    follow_symlinks: bool,
) -> std::io::Result<Value> {
    let trailing_separator = path.as_os_str().as_bytes().last() == Some(&b'/');
    if follow_symlinks || trailing_separator || path.file_name().is_none() {
        let file = root.open_stat_target(path)?;
        return Ok(stat_from_metadata(&file.metadata()?));
    }

    let name = path.file_name().expect("checked rooted stat path");
    let parent_path = path.parent().unwrap_or_else(|| Path::new("."));
    if parent_path.as_os_str().is_empty() {
        let stat = rfs::statat(root, name, AtFlags::SYMLINK_NOFOLLOW)?;
        return Ok(stat_from_raw(&stat));
    }

    let parent = root.open_dir(parent_path)?;
    let stat = rfs::statat(&parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(stat_from_raw(&stat))
}

/// The `kind` vocabulary of `fs.stat` for a raw `st_mode`.
pub(crate) fn file_kind(mode: u32) -> &'static str {
    match rfs::FileType::from_raw_mode(mode as _) {
        rfs::FileType::Directory => "dir",
        rfs::FileType::RegularFile => "file",
        rfs::FileType::Symlink => "symlink",
        rfs::FileType::Fifo => "fifo",
        rfs::FileType::Socket => "socket",
        rfs::FileType::BlockDevice => "block",
        rfs::FileType::CharacterDevice => "char",
        rfs::FileType::Unknown => "other",
    }
}

fn stat_from_raw(stat: &rfs::Stat) -> Value {
    #[cfg(target_os = "macos")]
    let birth = time_ns(stat.st_birthtime, stat.st_birthtime_nsec as i64);
    #[cfg(not(target_os = "macos"))]
    let birth = Value::Null;
    #[cfg(target_os = "linux")]
    let mode = stat.st_mode;
    #[cfg(not(target_os = "linux"))]
    let mode = stat.st_mode as u32;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let size = stat.st_size;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let size = stat.st_size as i64;
    #[cfg(any(
        target_os = "macos",
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))
    ))]
    let blocks_512 = stat.st_blocks;
    #[cfg(not(any(
        target_os = "macos",
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))
    )))]
    let blocks_512 = stat.st_blocks as i64;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let blksize = stat.st_blksize;
    #[cfg(target_os = "macos")]
    let blksize = i64::from(stat.st_blksize);
    #[cfg(not(any(
        target_os = "macos",
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    let blksize = stat.st_blksize as i64;
    let kind = file_kind(mode);
    Value::Record(RecordMap::from([
        (key("kind"), Value::Str(kind.into())),
        (key("mode"), Value::Int(i64::from(mode))),
        (key("size"), Value::Int(size)),
        (key("blocks_512"), Value::Int(blocks_512)),
        (key("blksize"), Value::Int(blksize)),
        (key("uid"), Value::Int(i64::from(stat.st_uid))),
        (key("gid"), Value::Int(i64::from(stat.st_gid))),
        (key("nlink"), Value::Int(stat.st_nlink as i64)),
        (key("dev"), Value::Int(stat.st_dev as i64)),
        (key("ino"), Value::Int(stat.st_ino as i64)),
        (key("rdev"), Value::Int(stat.st_rdev as i64)),
        (key("atime_ns"), time_ns(stat.st_atime, stat.st_atime_nsec as i64)),
        (key("mtime_ns"), time_ns(stat.st_mtime, stat.st_mtime_nsec as i64)),
        (key("ctime_ns"), time_ns(stat.st_ctime, stat.st_ctime_nsec as i64)),
        (key("birth_ns"), birth),
    ]))
}

pub(crate) fn set_owner(
    path: PathBuf,
    uid: Option<i64>,
    gid: Option<i64>,
    follow_symlinks: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let uid = uid_value_opt(uid, "fs-set-owner", span)?;
    let gid = gid_value_opt(gid, "fs-set-owner", span)?;
    let flags = if follow_symlinks {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    let shown = path.display().to_string();
    name_error_path(
        &shown,
        rfs::chownat(CWD, &path, uid, gid, flags)
            .map_err(|error| RuntimeError::host("fs-set-owner", &error).with_span(span)),
    )
}

/// `chmod` that can refuse to follow a final symlink. Linux cannot change a
/// symlink's mode, so the nofollow form fails on one with `EOPNOTSUPP`.
pub(crate) fn chmod(
    path: PathBuf,
    mode: i64,
    follow_symlinks: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    if !(0..=0o7777).contains(&mode) {
        return Err(RuntimeError::new("fs-chmod", "mode is out of range").with_span(span));
    }
    let shown = path.display().to_string();
    let result = if follow_symlinks {
        std::fs::set_permissions(
            &path,
            std::os::unix::fs::PermissionsExt::from_mode(mode as u32),
        )
        .map_err(|error| RuntimeError::host("fs-chmod", &error).with_span(span))
    } else {
        chmod_nofollow(&path, Mode::from_raw_mode(mode as _))
            .map_err(|error| RuntimeError::host("fs-chmod", &error).with_span(span))
    };
    name_error_path(&shown, result)
}

/// The kernel has no no-follow `chmod`: pin the final component with an
/// `O_PATH` descriptor, refuse a symlink as glibc does, and chmod through
/// the descriptor so the check and the change see the same file.
#[cfg(target_os = "linux")]
fn chmod_nofollow(path: &std::path::Path, mode: Mode) -> rustix::io::Result<()> {
    use rustix::fs::OFlags;
    use std::os::fd::AsRawFd;
    let pinned = rfs::openat(
        CWD,
        path,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    if rfs::FileType::from_raw_mode(rfs::fstat(&pinned)?.st_mode as _) == rfs::FileType::Symlink {
        return Err(rustix::io::Errno::OPNOTSUPP);
    }
    rfs::chmod(format!("/proc/self/fd/{}", pinned.as_raw_fd()), mode)
}

#[cfg(not(target_os = "linux"))]
fn chmod_nofollow(path: &std::path::Path, mode: Mode) -> rustix::io::Result<()> {
    rfs::chmodat(CWD, path, mode, AtFlags::SYMLINK_NOFOLLOW)
}

/// One timestamp's request: the nanosecond count since the epoch, a whole
/// second count with its own nanosecond part, the kernel's current time, or
/// nothing (left unchanged). The seconds form exists because the signed
/// nanosecond count cannot reach years far from 1970 that `utimensat` accepts.
pub(crate) struct TimeRequest {
    pub(crate) ns: Option<i64>,
    pub(crate) sec: Option<i64>,
    pub(crate) nsec: Option<i64>,
    pub(crate) now: bool,
}

fn timespec(request: &TimeRequest, field: &str, span: Span) -> Result<Timespec, RuntimeError> {
    let fail = |message: String| RuntimeError::new("fs-set-times", message).with_span(span);
    let TimeRequest { ns, sec, nsec, now } = *request;
    let sources =
        usize::from(ns.is_some()) + usize::from(sec.is_some()) + usize::from(now);
    if sources > 1 {
        return Err(fail(format!(
            "{field}_ns, {field}_sec and {field}_now are mutually exclusive"
        )));
    }
    if nsec.is_some() && sec.is_none() {
        return Err(fail(format!("{field}_nsec requires {field}_sec")));
    }
    match (ns, sec, now) {
        (_, _, true) => Ok(Timespec {
            tv_sec: 0,
            tv_nsec: UTIME_NOW as _,
        }),
        (Some(ns), _, _) => Ok(Timespec {
            tv_sec: ns.div_euclid(NANOS) as _,
            tv_nsec: ns.rem_euclid(NANOS) as _,
        }),
        (None, Some(sec), _) => {
            let nsec = nsec.unwrap_or(0);
            if !(0..NANOS).contains(&nsec) {
                return Err(fail(format!(
                    "{field}_nsec must be between 0 and 999999999"
                )));
            }
            Ok(Timespec {
                tv_sec: sec as _,
                tv_nsec: nsec as _,
            })
        }
        (None, None, false) => Ok(Timespec {
            tv_sec: 0,
            tv_nsec: UTIME_OMIT as _,
        }),
    }
}

pub(crate) struct SetTimes {
    pub(crate) atime: TimeRequest,
    pub(crate) mtime: TimeRequest,
    pub(crate) follow_symlinks: bool,
}

pub(crate) fn set_times(path: PathBuf, times: SetTimes, span: Span) -> Result<(), RuntimeError> {
    let timestamps = Timestamps {
        last_access: timespec(&times.atime, "atime", span)?,
        last_modification: timespec(&times.mtime, "mtime", span)?,
    };
    let flags = if times.follow_symlinks {
        AtFlags::empty()
    } else {
        AtFlags::SYMLINK_NOFOLLOW
    };
    let shown = path.display().to_string();
    name_error_path(
        &shown,
        rfs::utimensat(CWD, &path, &timestamps, flags)
            .map_err(|error| RuntimeError::host("fs-set-times", &error).with_span(span)),
    )
}

pub(crate) fn mknod(
    path: PathBuf,
    kind: &str,
    mode: i64,
    major: i64,
    minor: i64,
    span: Span,
) -> Result<(), RuntimeError> {
    let fail = |message: &str| RuntimeError::new("fs-mknod", message).with_span(span);
    if !(0..=0o7777).contains(&mode) {
        return Err(fail("mode is out of range"));
    }
    let (file_type, device) = match kind {
        "file" => (rfs::FileType::RegularFile, false),
        "fifo" => (rfs::FileType::Fifo, false),
        "socket" => (rfs::FileType::Socket, false),
        "char" => (rfs::FileType::CharacterDevice, true),
        "block" => (rfs::FileType::BlockDevice, true),
        _ => {
            return Err(fail(
                "kind must be `file`, `fifo`, `socket`, `char`, or `block`",
            ));
        }
    };
    if !(0..=i64::from(u32::MAX)).contains(&major) || !(0..=i64::from(u32::MAX)).contains(&minor) {
        return Err(fail("major and minor must be between 0 and 4294967295"));
    }
    if !device && (major != 0 || minor != 0) {
        return Err(fail("major and minor apply only to `char` and `block`"));
    }
    let dev = rfs::makedev(major as u32, minor as u32);
    let shown = path.display().to_string();
    // Only Linux exposes `mknodat` here. macOS has `mknod` for FIFOs and
    // device nodes but not regular files or sockets, so each kind takes the
    // call the host supports.
    #[cfg(target_os = "linux")]
    let made = rfs::mknodat(CWD, &path, file_type, Mode::from_raw_mode(mode as _), dev);
    #[cfg(target_os = "macos")]
    let made: rustix::io::Result<()> = {
        let _ = file_type;
        macos_mknod(&path, kind, mode, dev)
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let made: rustix::io::Result<()> = {
        let _ = (file_type, dev, mode);
        Err(rustix::io::Errno::NOTSUP)
    };
    name_error_path(
        &shown,
        made.map_err(|error| RuntimeError::host("fs-mknod", &error).with_span(span)),
    )
}

#[cfg(target_os = "macos")]
fn macos_mknod(path: &Path, kind: &str, mode: i64, dev: rfs::Dev) -> rustix::io::Result<()> {
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| rustix::io::Errno::INVAL)?;
    let mode = mode as libc::mode_t;
    let status = match kind {
        "file" => {
            let file = rfs::openat(
                CWD,
                path,
                rfs::OFlags::CREATE | rfs::OFlags::EXCL | rfs::OFlags::WRONLY | rfs::OFlags::CLOEXEC,
                Mode::from_raw_mode(mode as _),
            )?;
            drop(file);
            return Ok(());
        }
        "fifo" => unsafe { libc::mkfifo(c_path.as_ptr(), mode) },
        "char" => unsafe { libc::mknod(c_path.as_ptr(), mode | libc::S_IFCHR, dev as libc::dev_t) },
        "block" => unsafe { libc::mknod(c_path.as_ptr(), mode | libc::S_IFBLK, dev as libc::dev_t) },
        _ => return Err(rustix::io::Errno::NOTSUP),
    };
    if status == 0 {
        Ok(())
    } else {
        let errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
        Err(rustix::io::Errno::from_raw_os_error(errno))
    }
}

pub(crate) fn makedev(major: i64, minor: i64) -> i64 {
    rfs::makedev(major as u32, minor as u32) as i64
}

pub(crate) fn dev_major(dev: i64) -> i64 {
    i64::from(rfs::major(dev as rfs::Dev))
}

pub(crate) fn dev_minor(dev: i64) -> i64 {
    i64::from(rfs::minor(dev as rfs::Dev))
}

pub(crate) fn link(
    source: PathBuf,
    dest: PathBuf,
    follow_symlinks: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let flags = if follow_symlinks {
        AtFlags::SYMLINK_FOLLOW
    } else {
        AtFlags::empty()
    };
    rfs::linkat(CWD, &source, CWD, &dest, flags)
        .map_err(|error| RuntimeError::host("fs-hardlink", &error).with_span(span))
}

/// The current process umask, read without changing it where the host exposes
/// it. The fallback briefly sets the mask to zero.
pub(crate) fn umask() -> i64 {
    #[cfg(target_os = "linux")]
    if let Ok(status) = std::fs::read_to_string("/proc/self/status")
        && let Some(mask) = status
            .lines()
            .find_map(|line| line.strip_prefix("Umask:"))
            .and_then(|mask| i64::from_str_radix(mask.trim(), 8).ok())
    {
        return mask;
    }
    let previous = rustix::process::umask(Mode::empty());
    rustix::process::umask(previous);
    i64::from(previous.bits())
}

pub(crate) fn statvfs_record(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let shown = path.display().to_string();
    let stats = name_error_path(
        &shown,
        rfs::statvfs(&path)
            .map_err(|error| RuntimeError::host("fs-statvfs", &error).with_span(span)),
    )?;
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
    let type_magic = rfs::statfs(&path).map_or(Value::Null, |fs| {
        // Raw Rustix returns the kernel's signed word; libc may expose it
        // unsigned. Keep the same filesystem magic bits in the XSH Int.
        Value::Int(i64::from_ne_bytes(fs.f_type.to_ne_bytes()))
    });
    #[cfg(all(target_os = "linux", not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
    let type_magic = rfs::statfs(&path).map_or(Value::Null, |fs| Value::Int(fs.f_type as i64));
    #[cfg(not(target_os = "linux"))]
    let type_magic = Value::Null;
    let flag = |flag: StatVfsMountFlags| Value::Bool(stats.f_flag.contains(flag));
    Ok(Value::Record(RecordMap::from([
        (key("block_size"), Value::Int(stats.f_bsize as i64)),
        (key("fragment_size"), Value::Int(stats.f_frsize as i64)),
        (key("blocks"), Value::Int(stats.f_blocks as i64)),
        (key("blocks_free"), Value::Int(stats.f_bfree as i64)),
        (key("blocks_available"), Value::Int(stats.f_bavail as i64)),
        (key("files"), Value::Int(stats.f_files as i64)),
        (key("files_free"), Value::Int(stats.f_ffree as i64)),
        (key("files_available"), Value::Int(stats.f_favail as i64)),
        (key("fsid"), Value::Int(stats.f_fsid as i64)),
        (key("name_max"), Value::Int(stats.f_namemax as i64)),
        (key("type_magic"), type_magic),
        (key("flags"), Value::Int(stats.f_flag.bits() as i64)),
        (key("readonly"), flag(StatVfsMountFlags::RDONLY)),
        (key("nosuid"), flag(StatVfsMountFlags::NOSUID)),
        // `statvfs` reports these two only on Linux.
        #[cfg(target_os = "linux")]
        (key("nodev"), flag(StatVfsMountFlags::NODEV)),
        #[cfg(target_os = "linux")]
        (key("noexec"), flag(StatVfsMountFlags::NOEXEC)),
        #[cfg(not(target_os = "linux"))]
        (key("nodev"), Value::Bool(false)),
        #[cfg(not(target_os = "linux"))]
        (key("noexec"), Value::Bool(false)),
    ])))
}

/// Atomically renames without replacing an existing destination
/// (`RENAME_NOREPLACE`). A filesystem that cannot do this fails with its
/// errno instead of falling back to a racy check.
pub(crate) fn rename_noreplace(
    source: PathBuf,
    dest: PathBuf,
    span: Span,
) -> Result<(), RuntimeError> {
    let shown = format!("{} -> {}", source.display(), dest.display());
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let result = rfs::renameat_with(CWD, &source, CWD, &dest, rfs::RenameFlags::NOREPLACE)
        .map_err(|error| RuntimeError::host("fs-rename", &error).with_span(span));
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let result = Err(RuntimeError::new(
        "fs-rename",
        "rename_noreplace is unsupported on this platform",
    )
    .with_span(span));
    name_error_path(&shown, result)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn data_extents(file: &File, len: u64) -> std::io::Result<Vec<(u64, u64)>> {
    use rustix::io::Errno;
    let mut extents = Vec::new();
    let mut position = 0;
    while position < len {
        let start = match rfs::seek(file, rfs::SeekFrom::Data(position)) {
            Ok(start) => start,
            Err(Errno::NXIO) => break,
            Err(Errno::INVAL | Errno::OPNOTSUPP | Errno::NOSYS) if extents.is_empty() => {
                return Ok(vec![(0, len)]);
            }
            Err(error) => return Err(error.into()),
        };
        let end = rfs::seek(file, rfs::SeekFrom::Hole(start))?.min(len);
        if start >= len {
            break;
        }
        extents.push((start, end - start));
        position = end;
    }
    Ok(extents)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn data_extents(_file: &File, len: u64) -> std::io::Result<Vec<(u64, u64)>> {
    Ok(if len == 0 { Vec::new() } else { vec![(0, len)] })
}

/// The data extents of a file as `{offset, length}` records; everything else
/// up to `size` is a hole. A filesystem without hole reporting is one extent.
pub(crate) fn data_ranges(path: PathBuf, span: Span) -> Result<Value, RuntimeError> {
    let shown = path.display().to_string();
    let result = (|| {
        let file = File::open(&path)?;
        let len = file.metadata()?.len();
        data_extents(&file, len)
    })();
    let extents = name_error_path(
        &shown,
        result.map_err(|error| RuntimeError::host("fs-data-ranges", &error).with_span(span)),
    )?;
    Ok(Value::List(
        extents
            .into_iter()
            .map(|(offset, length)| {
                Value::Record(RecordMap::from([
                    (key("offset"), Value::Int(offset as i64)),
                    (key("length"), Value::Int(length as i64)),
                ]))
            })
            .collect(),
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Policy {
    Auto,
    Always,
    Never,
}

impl Policy {
    pub(crate) fn parse(text: &str, option: &str, span: Span) -> Result<Self, RuntimeError> {
        match text {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            _ => Err(RuntimeError::new(
                "fs-copy",
                format!("{option} must be `auto`, `always`, or `never`"),
            )
            .with_span(span)),
        }
    }
}

pub(crate) struct CopyFile {
    pub(crate) sparse: Policy,
    pub(crate) reflink: Policy,
    pub(crate) overwrite: bool,
    pub(crate) mode: Option<i64>,
    pub(crate) force: bool,
}

#[derive(Default)]
struct CopyAttemptErrors {
    reflink: Option<std::io::Error>,
    offload: Option<std::io::Error>,
}

/// How bytes reached the destination, strongest first.
const METHOD_CLONE: &str = "clone";
const METHOD_KERNEL: &str = "copy_file_range";
const METHOD_USER: &str = "read_write";

/// `canceled` answers, while a FIFO or device is read, which recorded signal
/// ends the copy now, if any.
pub(crate) fn copy_file(
    source: PathBuf,
    dest: PathBuf,
    options: CopyFile,
    canceled: &mut dyn FnMut() -> Option<i32>,
    span: Span,
) -> Result<Value, RuntimeError> {
    let shown = format!("{} -> {}", source.display(), dest.display());
    name_error_path(&shown, copy_file_unnamed(source, dest, options, canceled, span))
}

// A FIFO writer cannot poll a descriptor before open succeeds. A reader can
// poll, but gets no event when an idle writer connects. Bound those two
// probes by the signal wake pipe instead of sleeping through cancellation.
pub(crate) fn wait_fifo_peer<T>(
    canceled: &mut dyn FnMut() -> Option<i32>,
    mut probe: impl FnMut() -> std::io::Result<Option<T>>,
) -> std::io::Result<T> {
    use rustix::event::{PollFd, PollFlags, poll};
    let wake = crate::runtime::process::signal_wake_reader()?;
    let slice = rustix::time::Timespec { tv_sec: 0, tv_nsec: 10_000_000 };
    loop {
        stop_if_canceled(canceled)?;
        match probe() {
            Ok(Some(peer)) => return Ok(peer),
            Ok(None) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        let mut descriptors = [PollFd::new(&wake, PollFlags::IN)];
        match poll(&mut descriptors, Some(&slice)) {
            Ok(0) | Err(rustix::io::Errno::INTR) => {}
            Ok(_) => crate::runtime::process::drain_signal_wake(),
            Err(error) => return Err(error.into()),
        }
    }
}

/// Whether `metadata` names a file under `/dev/fd` where opening one duplicates
/// the descriptor, as on Darwin. Such an open never waits for a peer, a pipe
/// opened there has another identity than its path, and status flags set on it
/// reach every holder of the descriptor. Linux reopens the file instead.
pub(crate) fn opens_a_duplicate(metadata: &std::fs::Metadata) -> bool {
    !cfg!(target_os = "linux")
        && std::fs::metadata("/dev/fd").is_ok_and(|descriptors| descriptors.dev() == metadata.dev())
}

/// Opens a FIFO for reading as a blocking open does: it returns once a writer
/// has connected, also one that has closed again without writing. `check`
/// judges what was opened, and `canceled` ends the wait.
#[cfg(target_os = "linux")]
pub(crate) fn open_fifo_reader(
    path: &Path,
    check: impl Fn(&std::fs::Metadata) -> std::io::Result<()>,
    canceled: &mut dyn FnMut() -> Option<i32>,
) -> std::io::Result<File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    check(&metadata)?;
    if metadata.file_type().is_fifo() {
        wait_fifo_writer(&file, canceled)?;
    }
    restore_blocking(&file)?;
    Ok(file)
}

// On Darwin only a blocking open sees every writer: once a nonblocking read has
// returned zero, neither select, poll nor kqueue reports a writer that opened
// and closed the FIFO without writing (seen on macOS 27.3). The open therefore
// blocks on its own thread, and cancellation ends it by connecting a writer.
#[cfg(not(target_os = "linux"))]
pub(crate) fn open_fifo_reader(
    path: &Path,
    check: impl Fn(&std::fs::Metadata) -> std::io::Result<()>,
    canceled: &mut dyn FnMut() -> Option<i32>,
) -> std::io::Result<File> {
    let target = path.to_owned();
    let opening = std::thread::Builder::new().name("fifo-open".to_owned()).spawn(move || {
        std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOCTTY).open(target)
    })?;
    if let Err(error) = wait_fifo_peer(canceled, || Ok(opening.is_finished().then_some(()))) {
        release_fifo_reader(path, &opening);
        return Err(error);
    }
    let file = opening.join().map_err(|_| std::io::Error::other("the FIFO open thread panicked"))??;
    check(&file.metadata()?)?;
    Ok(file)
}

/// Ends a blocked read-side open by connecting a writer. A FIFO that was
/// unlinked or that this process may not write cannot be released: its thread
/// keeps waiting and closes the descriptor when a writer comes.
#[cfg(not(target_os = "linux"))]
fn release_fifo_reader(path: &Path, opening: &std::thread::JoinHandle<std::io::Result<File>>) {
    while !opening.is_finished() {
        if !std::fs::metadata(path).is_ok_and(|metadata| metadata.file_type().is_fifo()) {
            return;
        }
        let writer = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path);
        match writer {
            Ok(writer) => drop(writer),
            Err(error) if matches!(error.raw_os_error(), Some(libc::ENXIO | libc::EINTR)) => {}
            Err(_) => return,
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(target_os = "linux")]
fn wait_fifo_writer(input: &File, canceled: &mut dyn FnMut() -> Option<i32>) -> std::io::Result<()> {
    use rustix::event::{PollFd, PollFlags, poll};
    use rustix::pipe::{PipeFlags, SpliceFlags, pipe_with, tee};
    // Probe without consuming any source bytes. An idle writer returns
    // EAGAIN, a writer with data duplicates a byte, and no writer returns
    // zero. POLLHUP distinguishes an empty completed stream from no peer yet.
    let (_reader, probe) = pipe_with(PipeFlags::CLOEXEC)?;
    wait_fifo_peer(canceled, || match tee(input, &probe, 1, SpliceFlags::NONBLOCK) {
        Ok(0) => {
            let mut descriptors = [PollFd::new(input, PollFlags::IN)];
            poll(&mut descriptors, Some(&rustix::time::Timespec::default()))?;
            Ok((!descriptors[0].revents().is_empty()).then_some(()))
        }
        Ok(_) | Err(rustix::io::Errno::AGAIN) => Ok(Some(())),
        Err(error) => Err(error.into()),
    })
}

pub(crate) fn restore_blocking(file: &File) -> std::io::Result<()> {
    rfs::fcntl_setfl(file, rfs::fcntl_getfl(file)? - rfs::OFlags::NONBLOCK)?;
    Ok(())
}

fn copy_file_unnamed(
    source: PathBuf,
    dest: PathBuf,
    options: CopyFile,
    canceled: &mut dyn FnMut() -> Option<i32>,
    span: Span,
) -> Result<Value, RuntimeError> {
    let host = |error: std::io::Error| RuntimeError::host("fs-copy", &error).with_span(span);
    let fail = |message: &str| RuntimeError::new("fs-copy", message).with_span(span);
    if let Some(mode) = options.mode
        && !(0..=0o7777).contains(&mode)
    {
        return Err(fail("mode is out of range"));
    }
    // Check identity before a blocking FIFO open, and again on opened files
    // before truncation so a destination replacement cannot clobber the source.
    let source_metadata = std::fs::metadata(&source).map_err(host)?;
    let kind = source_metadata.file_type();
    if !(kind.is_file() || kind.is_fifo() || kind.is_char_device() || kind.is_block_device()) {
        return Err(fail("source is not a regular file, FIFO, or device"));
    }
    let mut destination_fifo = None;
    let mut existed = match std::fs::metadata(&dest) {
        Ok(existing) => {
            if existing.dev() == source_metadata.dev() && existing.ino() == source_metadata.ino() {
                return Err(fail("source and destination are the same file"));
            }
            let kind = existing.file_type();
            destination_fifo = kind.is_fifo().then_some((existing.dev(), existing.ino()));
            if !(kind.is_file() || kind.is_fifo() || kind.is_char_device() || kind.is_block_device()) {
                return Err(fail("destination is not a regular file, FIFO, or device"));
            }
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => match std::fs::symlink_metadata(&dest) {
            Ok(_) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(host(error)),
        },
        Err(error) if error.raw_os_error() == Some(libc::ELOOP) && options.force && options.overwrite => {
            // lstat can prove the final link even when following it loops;
            // an ancestor loop also prevents lstat and remains an error.
            if !std::fs::symlink_metadata(&dest).map_err(host)?.file_type().is_symlink() {
                return Err(host(error));
            }
            true
        }
        Err(error) => return Err(host(error)),
    };
    // A clone request never transfers bytes, so opening a FIFO must not wait
    // for its peer: the kernel's refusal (or ENXIO without a reader) is the
    // answer.
    let open_flags = |fifo| if options.reflink == Policy::Always || (cfg!(target_os = "linux") && fifo) {
        libc::O_NONBLOCK
    } else {
        0
    };
    let input = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(open_flags(kind.is_fifo()))
        .open(&source)
        .map_err(host)?;
    let metadata = input.metadata().map_err(host)?;
    let opened_kind = metadata.file_type();
    if !(opened_kind.is_file() || opened_kind.is_fifo() || opened_kind.is_char_device() || opened_kind.is_block_device()) {
        return Err(fail("source is not a regular file, FIFO, or device"));
    }
    #[cfg(target_os = "linux")]
    if opened_kind.is_fifo() && options.reflink != Policy::Always {
        wait_fifo_writer(&input, canceled)
            .and_then(|()| restore_blocking(&input))
            .map_err(|error| canceled_copy(&error).unwrap_or_else(|| host(error)).with_span(span))?;
    }
    let len = metadata.len();
    let mode = options
        .mode
        .map_or(metadata.mode() & 0o777, |mode| mode as u32);
    let open_destination = || {
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .create_new(!options.overwrite)
            .truncate(false)
            .mode(mode)
            .custom_flags(open_flags(destination_fifo.is_some()))
            .open(&dest)
    };
    let mut destination_replaced = false;
    let opened = open_destination();
    #[cfg(target_os = "linux")]
    let opened = if let Some(identity) = destination_fifo
        && options.reflink != Policy::Always
        && opened.as_ref().is_err_and(|error| error.raw_os_error() == Some(libc::ENXIO))
    {
        // No reader is not an open failure that force should turn into an
        // unlink. Neither is a canceled wait. Only retry the same FIFO.
        let file = wait_fifo_peer(canceled, || {
            let current = std::fs::metadata(&dest)?;
            if (current.dev(), current.ino()) != identity || !current.file_type().is_fifo() {
                return Err(std::io::Error::other("destination FIFO changed while waiting"));
            }
            match std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&dest) {
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) => Ok(None),
                Ok(file) => {
                    let pinned = file.metadata()?;
                    if (pinned.dev(), pinned.ino()) != identity || !pinned.file_type().is_fifo() {
                        return Err(std::io::Error::other("destination FIFO changed while waiting"));
                    }
                    Ok(Some(file))
                }
                Err(error) => Err(error),
            }
        }).map_err(|error| canceled_copy(&error).unwrap_or_else(|| host(error)).with_span(span))?;
        Ok(file)
    } else {
        opened
    };
    let output = match opened {
        Ok(output) => output,
        Err(_) if options.force && options.overwrite && existed => {
            // The source is already open, so its read failure cannot delete a
            // destination. Recheck identity against that pinned source before
            // replacing a destination whose open failed; never retry transfer
            // failures or override exclusive creation.
            match std::fs::metadata(&dest) {
                Ok(existing) if existing.dev() == metadata.dev() && existing.ino() == metadata.ino() => {
                    return Err(fail("source and destination are the same file"));
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
                    if !std::fs::symlink_metadata(&dest).map_err(host)?.file_type().is_symlink() {
                        return Err(host(error));
                    }
                }
                Err(error) => return Err(host(error)),
            }
            std::fs::remove_file(&dest).map_err(host)?;
            existed = false;
            let output = open_destination().map_err(host)?;
            destination_replaced = true;
            output
        }
        Err(error) => return Err(host(error)),
    };
    let destination_metadata = output.metadata().map_err(host)?;
    if destination_metadata.dev() == metadata.dev() && destination_metadata.ino() == metadata.ino() {
        return Err(fail("source and destination are the same file"));
    }
    let destination_kind = destination_metadata.file_type();
    if !(destination_kind.is_file() || destination_kind.is_fifo() || destination_kind.is_char_device() || destination_kind.is_block_device()) {
        return Err(fail("destination is not a regular file, FIFO, or device"));
    }
    let cancellable_fifo_input = cfg!(target_os = "linux")
        && opened_kind.is_fifo()
        && destination_kind.is_fifo()
        && options.reflink != Policy::Always;
    #[cfg(target_os = "linux")]
    if cancellable_fifo_input {
        rfs::fcntl_getfl(&input)
            .and_then(|flags| rfs::fcntl_setfl(&input, flags | rfs::OFlags::NONBLOCK))
            .map_err(|error| host(error.into()))?;
    }
    #[cfg(target_os = "linux")]
    if destination_kind.is_fifo() && options.reflink != Policy::Always {
        rfs::fcntl_getfl(&output)
            .and_then(|flags| rfs::fcntl_setfl(&output, flags | rfs::OFlags::NONBLOCK))
            .map_err(|error| host(error.into()))?;
    }
    let mut attempts = CopyAttemptErrors::default();
    let new_destination = !existed;
    let outcome = if destination_kind.is_file() {
        output.set_len(0).map_err(host)?;
        transfer(&input, &output, &dest, &metadata, len, &options, &mut attempts, canceled, span, new_destination)
    } else if options.reflink == Policy::Always {
        // The kernel names why a non-regular destination cannot be a clone
        // (EINVAL on a device, EXDEV across mounts); the call reports that
        // errno rather than a generic refusal chosen here.
        clone_always(&input, &output, &dest, false, len, span)
    } else {
        copy_special_destination(&input, &output, cancellable_fifo_input, canceled, |output, bytes, canceled| {
            #[cfg(target_os = "linux")]
            if destination_kind.is_fifo() {
                return write_copy_fifo(output, bytes, canceled);
            }
            let mut output = output;
            output.write_all(bytes)
        })
        .map(|bytes| (METHOD_USER, bytes, 0))
        .map_err(|error| canceled_copy(&error).unwrap_or_else(|| host(error)).with_span(span))
    };
    if outcome.is_err() && !existed {
        let _ = std::fs::remove_file(&dest);
    }
    let (method, bytes, hole_bytes) = outcome?;
    Ok(Value::Record(RecordMap::from([
        (key("bytes"), Value::Int(bytes as i64)),
        (key("hole_bytes"), Value::Int(hole_bytes as i64)),
        (key("method"), Value::Str(method.into())),
        (key("destination_replaced"), Value::Bool(destination_replaced)),
        (
            key("reflink_error"),
            attempts.reflink.map_or(Value::Null, |error| Value::Error(Box::new(host(error)))),
        ),
        (
            key("offload_error"),
            attempts.offload.map_or(Value::Null, |error| Value::Error(Box::new(host(error)))),
        ),
    ])))
}

/// Clones `input` over the open destination, or fails with the kernel's errno.
/// `regular` says the destination is a regular file: only then can a clone
/// take its place.
fn clone_into(input: &File, output: &File, dest: &Path, regular: bool) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let _ = (dest, regular);
        rfs::ioctl_ficlone(output, input).map_err(Into::into)
    }
    #[cfg(target_os = "macos")]
    {
        if regular {
            clone_replacing(input, output, dest)
        } else {
            // Nothing but a regular file can be replaced by a clone; like a
            // FICLONE onto a device, this is an invalid request.
            Err(std::io::Error::from_raw_os_error(libc::EINVAL))
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (input, output, dest, regular);
        Err(std::io::Error::from_raw_os_error(libc::ENOTSUP))
    }
}

/// Clears xattrs cloned from the source and gives the copy the current time.
#[cfg(target_os = "macos")]
fn reset_cloned_metadata(path: &Path) -> std::io::Result<()> {
    use rustix::io::Errno;
    let size = rfs::listxattr_query(path)?;
    if size > 0 {
        let mut buffer = vec![0u8; size];
        let count = rfs::listxattr(path, &mut buffer)?;
        for name in buffer[..count].split(|byte| *byte == 0).filter(|name| !name.is_empty()) {
            let name = std::str::from_utf8(name).map_err(|_| std::io::Error::from_raw_os_error(libc::EINVAL))?;
            match rfs::removexattr(path, name) {
                Ok(()) | Err(Errno::NOTSUP | Errno::NOATTR | Errno::NODATA | Errno::NOENT) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    let now = Timespec { tv_sec: 0, tv_nsec: UTIME_NOW as _ };
    rfs::utimensat(
        CWD,
        path,
        &Timestamps { last_access: now, last_modification: now },
        AtFlags::empty(),
    )
    .map_err(Into::into)
}

/// Clears file flags so a failed staged clone can always be removed.
#[cfg(target_os = "macos")]
fn clear_flags(path: &Path) {
    if let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) {
        // SAFETY: `name` is a valid NUL-terminated path for the duration of the call.
        unsafe { libc::chflags(name.as_ptr(), 0); }
    }
}

/// `clonefile(2)` creates its destination and refuses an existing one, so
/// the clone is made under a private name beside the destination and renamed
/// over it: the destination is never observed partly written. The clone keeps
/// the destination's mode, as FICLONE does, and takes the caller's ownership.
/// Unlike FICLONE it replaces the destination's inode and copies the source's
/// attributes, so flagged sources decline and the clone's xattrs are cleared
/// and its times reset. A destination symlink is followed first, as opening
/// it did.
#[cfg(target_os = "macos")]
fn clone_replacing(input: &File, output: &File, dest: &Path) -> std::io::Result<()> {
    use std::os::macos::fs::MetadataExt;
    use std::os::unix::fs::PermissionsExt;
    if input.metadata()?.st_flags() & !(libc::UF_COMPRESSED as u32) != 0 {
        return Err(std::io::Error::from_raw_os_error(libc::ENOTSUP));
    }
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let target = std::fs::canonicalize(dest)?;
    let name = target
        .file_name()
        .ok_or_else(|| std::io::Error::from_raw_os_error(libc::EINVAL))?;
    let mut temporary_name = std::ffi::OsString::from(".");
    temporary_name.push(name);
    temporary_name.push(format!(
        ".xsh-clone-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let temporary = target.with_file_name(temporary_name);
    rfs::fclonefileat(input, CWD, &temporary, rfs::CloneFlags::NOOWNERCOPY)?;
    let published = (|| {
        let mode = output.metadata()?.mode() & 0o7777;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
        reset_cloned_metadata(&temporary)?;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(mode))?;
        std::fs::rename(&temporary, &target)
    })();
    if published.is_err() {
        clear_flags(&temporary);
        let _ = std::fs::remove_file(&temporary);
    }
    published
}

fn auto_clone_allowed(options: &CopyFile, new_destination: bool) -> bool {
    #[cfg(target_os = "macos")]
    { options.sparse == Policy::Auto && new_destination }
    #[cfg(not(target_os = "macos"))]
    { let _ = (options, new_destination); true }
}

/// Clones `input` into `output` or fails with the kernel's errno: a clone
/// request that cannot be honoured is an error, never a fallback to copying.
fn clone_always(
    input: &File,
    output: &File,
    dest: &Path,
    regular: bool,
    len: u64,
    span: Span,
) -> Result<(&'static str, u64, u64), RuntimeError> {
    match clone_into(input, output, dest, regular) {
        Ok(()) => Ok((METHOD_CLONE, len, 0)),
        Err(error) => Err(RuntimeError::host("fs-copy", &error).with_span(span)),
    }
}

fn transfer(
    input: &File,
    output: &File,
    dest: &Path,
    metadata: &std::fs::Metadata,
    len: u64,
    options: &CopyFile,
    attempts: &mut CopyAttemptErrors,
    canceled: &mut dyn FnMut() -> Option<i32>,
    span: Span,
    new_destination: bool,
) -> Result<(&'static str, u64, u64), RuntimeError> {
    let host = |error: std::io::Error| RuntimeError::host("fs-copy", &error).with_span(span);
    if options.reflink == Policy::Always {
        return clone_always(input, output, dest, true, len, span);
    }
    if options.reflink == Policy::Auto && auto_clone_allowed(options, new_destination) {
        match clone_into(input, output, dest, true) {
            Ok(()) => return Ok((METHOD_CLONE, len, 0)),
            Err(error) => attempts.reflink = Some(error),
        }
    }
    let virtual_source = metadata.is_file() && virtual_source(input).map_err(host)?;
    // On XFS and btrfs `copy_file_range` shares the extents, holes included.
    let fill_holes = options.sparse == Policy::Never && metadata.blocks() * 512 < len;
    if !metadata.is_file() || len == 0 || virtual_source || fill_holes || options.sparse == Policy::Always {
        #[cfg(not(target_os = "linux"))]
        let (prefix, method) = (0, METHOD_USER);
        #[cfg(target_os = "linux")]
        let (mut prefix, mut method) = (0, METHOD_USER);
        #[cfg(target_os = "linux")]
        if virtual_source && options.sparse != Policy::Always {
            // Virtual lengths cannot bound the request. Explicit offsets keep
            // a refused offload from consuming stream bytes before fallback.
            let (mut from, mut to) = (0, 0);
            match rfs::copy_file_range(input, Some(&mut from), output, Some(&mut to), 1 << 30) {
                Ok(count) if count > 0 => {
                    prefix = count as u64;
                    method = METHOD_KERNEL;
                    let mut remaining_input = input;
                    remaining_input.seek(SeekFrom::Start(prefix)).map_err(host)?;
                }
                Ok(_) => {}
                Err(error) => attempts.offload = Some(error.into()),
            }
        }
        let gate = if metadata.is_file() { None } else { Some(canceled) };
        let (bytes, written) = copy_stream(input, output, options.sparse == Policy::Always, prefix, gate)
            .map_err(|error| canceled_copy(&error).unwrap_or_else(|| host(error)).with_span(span))?;
        return Ok((method, bytes, bytes - written));
    }
    let mut method = METHOD_USER;
    let mut copied = 0;
    let mut bytes = len;
    #[cfg(target_os = "macos")]
    let mut holes = Vec::new();
    {
        // Allocated blocks below the length mean holes worth scanning for.
        let extents = if options.sparse == Policy::Auto && metadata.blocks() * 512 < len {
            data_extents(input, len).map_err(host)?
        } else if len == 0 {
            Vec::new()
        } else {
            vec![(0, len)]
        };
        #[cfg(target_os = "macos")]
        let mut previous = 0;
        for (offset, length) in extents {
            #[cfg(target_os = "macos")]
            {
                if offset > previous { holes.push((previous, offset - previous)); }
                previous = offset + length;
            }
            let (used, count) = copy_range(input, output, offset, length, &mut attempts.offload).map_err(host)?;
            if used == METHOD_KERNEL {
                method = METHOD_KERNEL;
            }
            copied += count;
            if count < length {
                bytes = offset + count;
                break;
            }
        }
        #[cfg(target_os = "macos")]
        if previous < bytes { holes.push((previous, bytes - previous)); }
    }
    // Trailing holes exist only once the length is set.
    output.set_len(bytes).map_err(host)?;
    #[cfg(target_os = "macos")]
    for (start, length) in holes { punch_hole(output, start, length).map_err(host)?; }
    Ok((method, bytes, bytes - copied))
}

/// Copies one extent, preferring the kernel and falling back to `pread`/`pwrite`
/// when it cannot (cross-device, unsupported filesystem, old kernel).
fn copy_range(
    input: &File,
    output: &File,
    offset: u64,
    length: u64,
    offload_error: &mut Option<std::io::Error>,
) -> std::io::Result<(&'static str, u64)> {
    let mut done = 0;
    // Only the Linux offload below reassigns the method.
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut method = METHOD_USER;
    #[cfg(target_os = "linux")]
    {
        let (mut from, mut to) = (offset, offset);
        while done < length {
            let chunk = (length - done).min(1 << 30) as usize;
            match rfs::copy_file_range(input, Some(&mut from), output, Some(&mut to), chunk) {
                Ok(0) => break,
                Ok(count) => {
                    done += count as u64;
                    method = METHOD_KERNEL;
                }
                Err(error) => {
                    // Preserve the first refusal even if another extent later
                    // succeeds, so the report describes actual fallback work.
                    offload_error.get_or_insert_with(|| error.into());
                    break;
                }
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = offload_error;
    let mut buffer = vec![0; 1 << 16];
    while done < length {
        let want = ((length - done) as usize).min(buffer.len());
        let read = input.read_at(&mut buffer[..want], offset + done)?;
        if read == 0 {
            break;
        }
        output.write_all_at(&buffer[..read], offset + done)?;
        done += read as u64;
    }
    Ok((method, done))
}

/// Virtual filesystem lengths describe an interface, rather than the readable
/// byte count. Never use those lengths or hole maps to bound a transfer.
fn virtual_source(input: &File) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        let kind = rfs::fstatfs(input)?.f_type;
        if kind == 0x9fa0 || kind == 0x62656572 {
            return Ok(true);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = input;
    Ok(false)
}

#[derive(Debug)]
struct CanceledBy(i32);

impl std::fmt::Display for CanceledBy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "canceled by signal {}", self.0)
    }
}

impl std::error::Error for CanceledBy {}

fn stop_if_canceled(canceled: &mut dyn FnMut() -> Option<i32>) -> std::io::Result<()> {
    match canceled() {
        Some(signal) => Err(std::io::Error::new(std::io::ErrorKind::Interrupted, CanceledBy(signal))),
        None => Ok(()),
    }
}

fn wait_readable_or_canceled(input: &File, canceled: &mut dyn FnMut() -> Option<i32>) -> std::io::Result<()> {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::os::fd::AsFd;
    let wake = crate::runtime::process::signal_wake_reader()?;
    // Darwin's poll misses a FIFO's blocked writer and its end of file (see
    // src/modules/unix/poll.rs); poll in slices there and confirm with select.
    let timeout = crate::modules::unix::poll::fifo_poll_slice(input.as_fd()).map(|wait| {
        rustix::time::Timespec {
            tv_sec: wait.as_secs() as i64,
            tv_nsec: i64::from(wait.subsec_nanos()),
        }
    });
    loop {
        stop_if_canceled(canceled)?;
        let mut descriptors = [PollFd::new(input, PollFlags::IN), PollFd::new(&wake, PollFlags::IN)];
        match poll(&mut descriptors, timeout.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        if !descriptors[1].revents().is_empty() {
            crate::runtime::process::drain_signal_wake();
            continue;
        }
        if !descriptors[0].revents().is_empty() {
            return Ok(());
        }
        if crate::modules::unix::poll::fifo_readiness_missed_by_poll(input.as_fd()).is_some() {
            return Ok(());
        }
    }
}

fn canceled_copy(error: &std::io::Error) -> Option<RuntimeError> {
    canceled_signal(error).map(|signal| {
        RuntimeError::new("canceled", format!("fs.copy_file was canceled by signal {signal}"))
    })
}

/// The recorded signal that ended a FIFO wait, if one did.
pub(crate) fn canceled_signal(error: &std::io::Error) -> Option<i32> {
    let CanceledBy(signal) = error.get_ref()?.downcast_ref::<CanceledBy>()?;
    Some(*signal)
}

/// A fixed buffer bounds memory for devices and FIFOs. Zero blocks become
/// holes only when explicitly requested; the final length includes trailing
/// zeros even when no write materializes them.
fn copy_stream(
    mut input: &File,
    output: &File,
    sparse: bool,
    prefix: u64,
    mut canceled: Option<&mut dyn FnMut() -> Option<i32>>,
) -> std::io::Result<(u64, u64)> {
    const BLOCK: usize = 4096;
    let mut buffer = vec![0; 1 << 16];
    let (mut offset, mut written) = (prefix, prefix);
    #[cfg(target_os = "macos")]
    let mut holes: Vec<(u64, u64)> = Vec::new();
    loop {
        if let Some(canceled) = canceled.as_deref_mut() {
            wait_readable_or_canceled(input, canceled)?;
        }
        let read = match input.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                if let Some(canceled) = canceled.as_deref_mut() {
                    stop_if_canceled(canceled)?;
                }
                continue;
            }
            result => result?,
        };
        if read == 0 {
            break;
        }
        for (index, block) in buffer[..read].chunks(BLOCK).enumerate() {
            if !sparse || block.iter().any(|byte| *byte != 0) {
                output.write_all_at(block, offset + (index * BLOCK) as u64)?;
                written += block.len() as u64;
            } else {
                #[cfg(target_os = "macos")]
                {
                    let start = offset + (index * BLOCK) as u64;
                    if let Some(last) = holes.last_mut().filter(|last| last.0 + last.1 == start) {
                        last.1 += block.len() as u64;
                    } else {
                        holes.push((start, block.len() as u64));
                    }
                }
            }
        }
        offset = offset.checked_add(read as u64).ok_or_else(|| {
            std::io::Error::other("copied byte count exceeds the host file size limit")
        })?;
    }
    output.set_len(offset)?;
    #[cfg(target_os = "macos")]
    for (start, length) in holes {
        punch_hole(output, start, length)?;
    }
    Ok((offset, written))
}

#[cfg(target_os = "macos")]
fn punch_hole(file: &File, start: u64, length: u64) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    struct Punch { flags: u32, reserved: u32, offset: i64, length: i64 }
    let end = start.saturating_add(length) & !4095;
    let start = start.saturating_add(4095) & !4095;
    if end <= start { return Ok(()); }
    let mut range = Punch { flags: 0, reserved: 0, offset: start as i64, length: (end - start) as i64 };
    // SAFETY: file owns a live descriptor and range has Darwin's fpunchhole_t layout.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_PUNCHHOLE, &mut range) } == -1 {
        let error = std::io::Error::last_os_error();
        if !matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EINVAL | libc::ENOTTY)) {
            return Err(error);
        }
    }
    Ok(())
}

// The opened Linux FIFO stays nonblocking after its reader has connected:
// an idle connected reader can otherwise trap the copy in write(2).
#[cfg(target_os = "linux")]
fn write_copy_fifo(
    mut output: &File,
    mut bytes: &[u8],
    canceled: &mut dyn FnMut() -> Option<i32>,
) -> std::io::Result<()> {
    use rustix::event::{PollFd, PollFlags, poll};
    let mut wake = None;
    while !bytes.is_empty() {
        stop_if_canceled(canceled)?;
        match output.write(bytes) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(written) => bytes = &bytes[written..],
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if wake.is_none() {
                    wake = Some(crate::runtime::process::signal_wake_reader()?);
                }
                let mut descriptors = [
                    PollFd::new(output, PollFlags::OUT),
                    PollFd::new(wake.as_ref().expect("wake reader initialized"), PollFlags::IN),
                ];
                match poll(&mut descriptors, None) {
                    Ok(_) | Err(rustix::io::Errno::INTR) => {}
                    Err(error) => return Err(error.into()),
                }
                if !descriptors[1].revents().is_empty() {
                    crate::runtime::process::drain_signal_wake();
                }
                // A peer hangup is surfaced by the next write as the usual
                // pipe error, not treated as successful writable progress.
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Devices and FIFOs receive every byte, including source holes and zero
/// blocks: seeking would lose data or fail, and truncation could damage the
/// destination's identity. Sparse policies therefore never claim holes here.
fn copy_special_destination(
    mut input: &File,
    output: &File,
    cancellable_input: bool,
    canceled: &mut dyn FnMut() -> Option<i32>,
    mut write: impl FnMut(&File, &[u8], &mut dyn FnMut() -> Option<i32>) -> std::io::Result<()>,
) -> std::io::Result<u64> {
    let mut buffer = vec![0; 1 << 16];
    let mut copied = 0u64;
    loop {
        if cancellable_input {
            stop_if_canceled(canceled)?;
        }
        let read = match input.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) if cancellable_input && error.kind() == std::io::ErrorKind::WouldBlock => {
                wait_readable_or_canceled(input, canceled)?;
                continue;
            }
            result => result?,
        };
        if read == 0 {
            return Ok(copied);
        }
        write(output, &buffer[..read], canceled)?;
        copied = copied.checked_add(read as u64).ok_or_else(|| {
            std::io::Error::other("copied byte count exceeds the host file size limit")
        })?;
    }
}
