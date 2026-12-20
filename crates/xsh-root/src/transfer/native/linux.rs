use std::ffi::{OsStr, OsString};
use std::io;
use std::mem::size_of;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use rustix::fs::{
    self, AtFlags, Gid, IFlags, Mode, OFlags, StatxFlags, Timestamps, Uid, XattrFlags,
};
use rustix::io::Errno;

use super::{
    CaptureBudget, DIRECTORY_FLAGS, METADATA_CAPTURE_BYTES, SparseError,
    WRITE_NEW_FLAGS, allocation_error, copy_stats, copy_xattr_name, ensure_stable_link_metadata,
    list_xattr_names, observe, observe_fd, observed_metadata, next_extent, read_xattr_value,
    timespec, too_large, unsupported_metadata, visit_xattr_names,
};
use crate::FileKind;
use crate::transfer::{
    Cancellation, CopyMethod, CopyStats, EntryIdentity, Metadata, MetadataTarget, MountIdentity,
    Observation, Preservation, Xattr,
};

const COPY_RANGE_CHUNK: usize = 8 * 1024 * 1024;
const POSIX_ACL_ACCESS: &[u8] = b"system.posix_acl_access";
const SECURITY_CAPABILITY: &[u8] = b"security.capability";
pub(super) const BLOCKING_FLAGS: u32 = IFlags::APPEND.bits() | IFlags::IMMUTABLE.bits();
const STRUCTURAL_FLAGS: u32 = 0x0000_0100
    | 0x0000_0200
    | 0x0000_1000
    | 0x0000_2000
    | 0x0004_0000
    | 0x0008_0000
    | 0x0020_0000
    | 0x0040_0000;
const KNOWN_MUTABLE_FLAGS: u32 = IFlags::APPEND.bits()
    | IFlags::COMPRESSED.bits()
    | IFlags::DIRSYNC.bits()
    | IFlags::IMMUTABLE.bits()
    | IFlags::JOURNALING.bits()
    | IFlags::NOATIME.bits()
    | IFlags::NOCOW.bits()
    | IFlags::NODUMP.bits()
    | IFlags::NOTAIL.bits()
    | IFlags::PROJECT_INHERIT.bits()
    | IFlags::SECURE_REMOVAL.bits()
    | IFlags::SYNC.bits()
    | IFlags::TOPDIR.bits()
    | IFlags::UNRM.bits();

/// Creates a private, empty destination file. `copy_accelerated` clones into
/// it, so the returned flag, which reports a finished clone, is never set.
pub(super) fn create_file(
    _source: BorrowedFd<'_>,
    parent: BorrowedFd<'_>,
    name: &OsStr,
    _metadata: &Metadata,
) -> io::Result<(OwnedFd, bool)> {
    let file = fs::openat(parent, name, WRITE_NEW_FLAGS, Mode::from_raw_mode(0o600))?;
    Ok((file, false))
}

/// Creates a private destination directory and opens it.
pub(super) fn create_directory(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OwnedFd> {
    fs::mkdirat(parent, name, Mode::from_raw_mode(0o700))?;
    let created = observe(parent, name)?;
    let directory = fs::openat(parent, name, DIRECTORY_FLAGS, Mode::empty())?;
    if !created.same_identity(observe_fd(directory.as_fd())?) {
        return Err(io::Error::other("directory identity changed"));
    }
    Ok(directory)
}

/// Opens a just-created journal directory as mode 0700 whatever the umask.
pub(super) fn open_private_directory(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OwnedFd> {
    let held = fs::openat(
        parent,
        name,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    super::journal::validate_directory(held.as_fd())?;
    let path = format!("/proc/self/fd/{}", held.as_raw_fd());
    fs::chmodat(parent, path.as_str(), Mode::RWXU, AtFlags::empty())?;
    let directory = fs::openat(&held, c".", DIRECTORY_FLAGS, Mode::empty())?;
    if directory_state(directory.as_fd())?.0 != directory_state(held.as_fd())?.0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "session identity changed while opening",
        ));
    }
    Ok(directory)
}

/// Linux staging works under any umask.
pub(super) fn check_creation_mask() -> io::Result<()> {
    Ok(())
}

/// The bytes that identify a directory's mount in a journal header.
pub(super) fn mount_record(fd: BorrowedFd<'_>) -> io::Result<Vec<u8>> {
    let (_, mount) = directory_state(fd)?;
    let mut bytes = mount.device.to_le_bytes().to_vec();
    bytes.extend_from_slice(&mount.mount_id.to_le_bytes());
    Ok(bytes)
}

/// No Linux file has a resource fork.
pub(super) fn copy_resource_fork(
    _source: BorrowedFd<'_>,
    _destination: BorrowedFd<'_>,
    _scratch: &mut [u8],
    _cancellation: &Cancellation,
) -> io::Result<()> {
    Err(unsupported_metadata("Linux does not support resource forks"))
}

/// Clones the file, or copies its extents inside the kernel.
pub(super) fn copy_accelerated(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    length: u64,
    cancellation: &Cancellation,
) -> Result<CopyStats, SparseError> {
    match try_reflink(source, destination) {
        Ok(()) => {
            cancellation.check().map_err(SparseError::Io)?;
            let cloned_size = fs::fstat(destination)
                .map_err(|error| SparseError::Io(error.into()))?
                .st_size;
            if cloned_size < 0 || (cloned_size as u64) < length {
                return Err(SparseError::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "reflink source ended before the captured length",
                )));
            }
            return Ok(copy_stats(CopyMethod::Clone, length, 0));
        }
        Err(AccelerationError::Unsupported) => {
            fs::ftruncate(destination, 0).map_err(|error| SparseError::Io(error.into()))?;
        }
        Err(AccelerationError::Io(error)) => return Err(SparseError::Io(error.into())),
    }
    copy_sparse_native(source, destination, length, cancellation)
        .map(|streamed| copy_stats(CopyMethod::Native, length, streamed))
}

pub(super) fn directory_state(
    fd: BorrowedFd<'_>,
) -> io::Result<(EntryIdentity, MountIdentity)> {
    let wanted = StatxFlags::INO | StatxFlags::MNT_ID;
    let metadata = loop {
        match fs::statx(fd, c"", AtFlags::EMPTY_PATH, wanted) {
            Err(Errno::INTR) => continue,
            result => break result?,
        }
    };
    if !StatxFlags::from_bits_retain(metadata.stx_mask).contains(wanted) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "kernel did not report the directory identity and mount ID",
        ));
    }
    let device = fs::makedev(metadata.stx_dev_major, metadata.stx_dev_minor);
    Ok((
        EntryIdentity {
            device,
            inode: metadata.stx_ino,
            kind: FileKind::Directory,
        },
        MountIdentity {
            device,
            mount_id: metadata.stx_mnt_id,
        },
    ))
}

pub(in crate::transfer) fn capture(target: MetadataTarget<'_>) -> io::Result<Metadata> {
    match target {
        MetadataTarget::Fd(fd) => {
            let observed = observe_fd(fd)?;
            let (xattrs, acl) = read_fd_xattrs(fd)?;
            let flags = capture_flags(fd)?;
            Ok(Metadata { xattrs, acl, flags, ..observed_metadata(observed) })
        }
        MetadataTarget::Symlink { parent, name } => {
            let before = observe(parent, name)?;
            let path = proc_fd_child(parent, name)?;
            let (xattrs, acl) = read_path_xattrs(&path)?;
            let after = observe(parent, name)?;
            ensure_stable_link_metadata(before, after)?;
            Ok(Metadata { xattrs, acl, ..observed_metadata(before) })
        }
    }
}

pub(in crate::transfer) fn apply(
    target: MetadataTarget<'_>,
    metadata: &Metadata,
    preservation: Preservation,
) -> io::Result<()> {
    match target {
        MetadataTarget::Fd(fd) => apply_fd(fd, metadata, preservation),
        MetadataTarget::Symlink { parent, name } => {
            apply_symlink(parent, name, metadata, preservation)
        }
    }
}

pub(in crate::transfer) fn apply_final(target: MetadataTarget<'_>, metadata: &Metadata) -> io::Result<()> {
    let flags = metadata.flags & BLOCKING_FLAGS;
    if flags == 0 {
        return Ok(());
    }
    match target {
        MetadataTarget::Fd(fd) => set_inode_flags(fd, metadata.flags),
        MetadataTarget::Symlink { .. } => Err(unsupported_metadata(
            "Linux cannot apply inode flags to symlinks",
        )),
    }
}

fn apply_fd(
    fd: BorrowedFd<'_>,
    metadata: &Metadata,
    preservation: Preservation,
) -> io::Result<()> {
    let destination = observe_fd(fd)?;
    let copy_owner_matches = destination.uid == metadata.uid && destination.gid == metadata.gid;
    if preservation == Preservation::Move && !copy_owner_matches {
        fs::fchown(
            fd,
            Some(Uid::from_raw(metadata.uid)),
            Some(Gid::from_raw(metadata.gid)),
        )?;
    }

    remove_unpreserved_fd_xattrs(fd, metadata, preservation, copy_owner_matches)?;

    for xattr in &metadata.xattrs {
        if preservation == Preservation::Copy
            && !copy_owner_matches
            && xattr.name.as_bytes() == SECURITY_CAPABILITY
        {
            continue;
        }
        fs::fsetxattr(fd, &xattr.name, &xattr.value, XattrFlags::empty())?;
    }
    if let Some(acl) = &metadata.acl {
        fs::fsetxattr(fd, POSIX_ACL_ACCESS, acl, XattrFlags::empty())?;
    }

    let mut mode = metadata.mode & 0o7777;
    if preservation == Preservation::Copy && !copy_owner_matches {
        mode &= !0o6000;
    }
    fs::fchmod(fd, Mode::from_raw_mode(mode as _))?;
    fs::futimens(
        fd,
        &Timestamps {
            last_access: timespec(metadata.atime),
            last_modification: timespec(metadata.mtime),
        },
    )?;
    apply_prepublication_flags(fd, metadata.flags)
}

fn apply_symlink(
    parent: BorrowedFd<'_>,
    name: &OsStr,
    metadata: &Metadata,
    preservation: Preservation,
) -> io::Result<()> {
    let before = observe(parent, name)?;
    if metadata.flags != 0 {
        return Err(unsupported_metadata(
            "Linux cannot preserve inode flags on symlinks",
        ));
    }
    if preservation == Preservation::Move
        && (before.uid != metadata.uid || before.gid != metadata.gid)
    {
        fs::chownat(
            parent,
            name,
            Some(Uid::from_raw(metadata.uid)),
            Some(Gid::from_raw(metadata.gid)),
            AtFlags::SYMLINK_NOFOLLOW,
        )?;
    }
    if metadata.acl.is_some() {
        return Err(unsupported_metadata(
            "Linux does not support POSIX ACLs on symlinks",
        ));
    }
    let copy_owner_matches = before.uid == metadata.uid && before.gid == metadata.gid;
    let path = proc_fd_child(parent, name)?;
    remove_unpreserved_path_xattrs(&path, metadata, preservation, copy_owner_matches)?;
    for xattr in &metadata.xattrs {
        if preservation == Preservation::Copy
            && !copy_owner_matches
            && xattr.name.as_bytes() == SECURITY_CAPABILITY
        {
            continue;
        }
        fs::lsetxattr(&path, &xattr.name, &xattr.value, XattrFlags::empty())?;
        ensure_link_identity(before, observe(parent, name)?)?;
    }
    fs::utimensat(
        parent,
        name,
        &Timestamps {
            last_access: timespec(metadata.atime),
            last_modification: timespec(metadata.mtime),
        },
        AtFlags::SYMLINK_NOFOLLOW,
    )?;
    ensure_link_identity(before, observe(parent, name)?)
}

fn ensure_link_identity(before: Observation, after: Observation) -> io::Result<()> {
    if before.same_identity(after) {
        Ok(())
    } else {
        Err(io::Error::other(
            "symlink identity changed while applying metadata",
        ))
    }
}

fn remove_unpreserved_fd_xattrs(
    fd: BorrowedFd<'_>,
    metadata: &Metadata,
    preservation: Preservation,
    owner_matches: bool,
) -> io::Result<()> {
    let mut budget = CaptureBudget::new(METADATA_CAPTURE_BYTES);
    let names = list_xattr_names(|buffer| fd_list_xattrs(fd, buffer), &mut budget)?;
    visit_xattr_names(&names, |name| {
        let preserved = metadata
            .xattrs
            .iter()
            .any(|xattr| xattr.name.as_bytes() == name)
            && !(preservation == Preservation::Copy
                && !owner_matches
                && name == SECURITY_CAPABILITY);
        if !preserved {
            match fs::fremovexattr(fd, OsStr::from_bytes(name)) {
                Ok(()) | Err(Errno::NODATA) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    })
}

fn remove_unpreserved_path_xattrs(
    path: &OsStr,
    metadata: &Metadata,
    preservation: Preservation,
    owner_matches: bool,
) -> io::Result<()> {
    let mut budget = CaptureBudget::new(METADATA_CAPTURE_BYTES);
    let names = list_xattr_names(|buffer| path_list_xattrs(path, buffer), &mut budget)?;
    visit_xattr_names(&names, |name| {
        let preserved = metadata
            .xattrs
            .iter()
            .any(|xattr| xattr.name.as_bytes() == name)
            && !(preservation == Preservation::Copy
                && !owner_matches
                && name == SECURITY_CAPABILITY);
        if !preserved {
            match fs::lremovexattr(path, OsStr::from_bytes(name)) {
                Ok(()) | Err(Errno::NODATA) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    })
}

fn fd_list_xattrs(fd: BorrowedFd<'_>, buffer: &mut [u8]) -> rustix::io::Result<usize> {
    if buffer.is_empty() {
        fs::flistxattr_query(fd)
    } else {
        fs::flistxattr(fd, buffer)
    }
}

fn fd_get_xattr(
    fd: BorrowedFd<'_>,
    name: &OsStr,
    buffer: &mut [u8],
) -> rustix::io::Result<usize> {
    if buffer.is_empty() {
        fs::fgetxattr_query(fd, name)
    } else {
        fs::fgetxattr(fd, name, buffer)
    }
}

fn path_list_xattrs(path: &OsStr, buffer: &mut [u8]) -> rustix::io::Result<usize> {
    if buffer.is_empty() {
        fs::llistxattr_query(path)
    } else {
        fs::llistxattr(path, buffer)
    }
}

fn path_get_xattr(
    path: &OsStr,
    name: &OsStr,
    buffer: &mut [u8],
) -> rustix::io::Result<usize> {
    if buffer.is_empty() {
        fs::lgetxattr_query(path, name)
    } else {
        fs::lgetxattr(path, name, buffer)
    }
}

fn read_fd_xattrs(fd: BorrowedFd<'_>) -> io::Result<(Vec<Xattr>, Option<Vec<u8>>)> {
    read_xattrs(
        |buffer| fd_list_xattrs(fd, buffer),
        |name, buffer| fd_get_xattr(fd, name, buffer),
    )
}

fn read_path_xattrs(path: &OsStr) -> io::Result<(Vec<Xattr>, Option<Vec<u8>>)> {
    read_xattrs(
        |buffer| path_list_xattrs(path, buffer),
        |name, buffer| path_get_xattr(path, name, buffer),
    )
}

fn read_xattrs(
    mut list: impl FnMut(&mut [u8]) -> rustix::io::Result<usize>,
    mut get: impl FnMut(&OsStr, &mut [u8]) -> rustix::io::Result<usize>,
) -> io::Result<(Vec<Xattr>, Option<Vec<u8>>)> {
    let mut budget = CaptureBudget::new(METADATA_CAPTURE_BYTES);
    let names = list_xattr_names(&mut list, &mut budget)?;
    let mut xattr_count = 0usize;
    visit_xattr_names(&names, |name| {
        if name != POSIX_ACL_ACCESS {
            xattr_count = xattr_count.checked_add(1).ok_or_else(too_large)?;
        }
        Ok(())
    })?;

    let xattr_storage = xattr_count
        .checked_mul(size_of::<Xattr>())
        .ok_or_else(too_large)?;
    budget.check(xattr_storage)?;
    let mut xattrs = Vec::new();
    xattrs.try_reserve_exact(xattr_count).map_err(allocation_error)?;
    budget.record(
        xattrs
            .capacity()
            .checked_mul(size_of::<Xattr>())
            .ok_or_else(too_large)?,
    )?;

    let mut acl = None;
    visit_xattr_names(&names, |raw_name| {
        let name = OsStr::from_bytes(raw_name);
        let value = read_xattr_value(|buffer| get(name, buffer), &mut budget)?;
        if raw_name == POSIX_ACL_ACCESS {
            acl = Some(value);
        } else {
            xattrs.push(Xattr {
                name: copy_xattr_name(raw_name, &mut budget)?,
                value,
            });
        }
        Ok(())
    })?;
    Ok((xattrs, acl))
}

fn proc_fd_child(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OsString> {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || bytes.contains(&0)
        || bytes.contains(&b'/')
        || bytes == b"."
        || bytes == b".."
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "symlink metadata name is not one directory entry",
        ));
    }
    let mut path = format!("/proc/self/fd/{}/", parent.as_raw_fd()).into_bytes();
    path.extend_from_slice(bytes);
    Ok(OsString::from_vec(path))
}

fn capture_flags(fd: BorrowedFd<'_>) -> io::Result<u32> {
    match fs::ioctl_getflags(fd) {
        Ok(flags) => Ok(flags.bits()),
        Err(error) if flags_unsupported(error) => Ok(0),
        Err(error) => Err(error.into()),
    }
}

fn apply_prepublication_flags(fd: BorrowedFd<'_>, source_flags: u32) -> io::Result<()> {
    validate_flag_set(source_flags)?;
    let flags = source_flags & !BLOCKING_FLAGS & !STRUCTURAL_FLAGS;
    set_inode_flags(fd, flags)
}

fn set_inode_flags(fd: BorrowedFd<'_>, source_flags: u32) -> io::Result<()> {
    validate_flag_set(source_flags)?;
    let current = match fs::ioctl_getflags(fd) {
        Ok(flags) => flags.bits(),
        Err(error) if flags_unsupported(error) => {
            if source_flags & !STRUCTURAL_FLAGS == 0 {
                return Ok(());
            }
            return Err(unsupported_metadata(
                "destination filesystem does not support inode flags",
            ));
        }
        Err(error) => return Err(error.into()),
    };
    let flags = (current & STRUCTURAL_FLAGS) | (source_flags & !STRUCTURAL_FLAGS);
    match fs::ioctl_setflags(fd, IFlags::from_bits_retain(flags)) {
        Ok(()) => Ok(()),
        Err(error) if flags_unsupported(error) => Err(unsupported_metadata(
            "destination filesystem cannot represent source inode flags",
        )),
        Err(error) => Err(error.into()),
    }
}

fn validate_flag_set(flags: u32) -> io::Result<()> {
    if flags & !(KNOWN_MUTABLE_FLAGS | STRUCTURAL_FLAGS) != 0 {
        return Err(unsupported_metadata(
            "source has inode flags that Linux cannot preserve",
        ));
    }
    Ok(())
}

fn flags_unsupported(error: Errno) -> bool {
    matches!(error, Errno::NOSYS | Errno::NOTSUP | Errno::NOTTY | Errno::INVAL)
}

enum AccelerationError {
    Unsupported,
    Io(Errno),
}

fn try_reflink(source: BorrowedFd<'_>, destination: BorrowedFd<'_>) -> Result<(), AccelerationError> {
    loop {
        match fs::ioctl_ficlone(destination, source) {
            Ok(()) => return Ok(()),
            Err(Errno::INTR) => continue,
            Err(error) if reflink_unsupported(error) => {
                return Err(AccelerationError::Unsupported);
            }
            Err(error) => return Err(AccelerationError::Io(error)),
        }
    }
}

fn reflink_unsupported(error: Errno) -> bool {
    matches!(
        error,
        Errno::XDEV | Errno::NOSYS | Errno::NOTSUP | Errno::NOTTY | Errno::INVAL
    )
}

fn copy_range_unsupported(error: Errno) -> bool {
    matches!(error, Errno::XDEV | Errno::NOSYS | Errno::NOTSUP | Errno::INVAL)
}

fn copy_sparse_native(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    length: u64,
    cancellation: &Cancellation,
) -> Result<u64, SparseError> {
    let mut offset = 0;
    let mut streamed = 0;
    while let Some(extent) = next_extent(source, offset, length)? {
        let mut input_offset = extent.start;
        let mut output_offset = extent.start;
        while output_offset < extent.end {
            cancellation.check().map_err(SparseError::Io)?;
            let count = usize::try_from((extent.end - output_offset).min(COPY_RANGE_CHUNK as u64))
                .expect("copy range is bounded by its chunk size");
            match copy_file_range(
                source,
                &mut input_offset,
                destination,
                &mut output_offset,
                count,
            ) {
                Ok(0) => {
                    return Err(SparseError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "source ended before the captured length",
                    )));
                }
                Ok(copied) => streamed += copied as u64,
                Err(error) if copy_range_unsupported(error) => {
                    return Err(SparseError::Unsupported);
                }
                Err(error) => return Err(SparseError::Io(error.into())),
            }
        }
        offset = extent.end;
    }
    Ok(streamed)
}

fn copy_file_range(
    source: BorrowedFd<'_>,
    input_offset: &mut u64,
    destination: BorrowedFd<'_>,
    output_offset: &mut u64,
    count: usize,
) -> Result<usize, Errno> {
    loop {
        match fs::copy_file_range(
            source,
            Some(input_offset),
            destination,
            Some(output_offset),
            count,
        ) {
            Err(Errno::INTR) => continue,
            result => return result,
        }
    }
}

pub(super) fn sync_fd(fd: BorrowedFd<'_>) -> io::Result<()> {
    loop {
        match fs::fsync(fd) {
            Err(Errno::INTR) => continue,
            result => return result.map_err(Into::into),
        }
    }
}

#[cfg(test)]
mod xattr_tests {
    use super::*;
        use std::os::fd::AsFd;

    #[test]
    fn capture_xattrs_and_retry_growth() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let fd = file.as_file().as_fd();
        let payload = b"\x02\0\0\x02\xff\0\x01\0\0\0\0\0";
        for (name, value) in [("user.first", &b"hello"[..]), ("user.binary", &payload[..]), ("user.third", &b"world"[..])] {
            fs::fsetxattr(fd, name, value, XattrFlags::empty()).unwrap();
        }
        let (attributes, _) = read_fd_xattrs(fd).unwrap();
        let (path_attributes, _) = read_path_xattrs(file.path().as_os_str()).unwrap();
        for captured in [&attributes, &path_attributes] {
            for (name, value) in [("user.first", &b"hello"[..]), ("user.binary", &payload[..]), ("user.third", &b"world"[..])] {
                assert!(captured.iter().any(|attr| attr.name == name && attr.value == value));
            }
        }
        fs::fsetxattr(fd, "user.growing", b"a", XattrFlags::empty()).unwrap();
        let mut grow = true;
        let mut budget = CaptureBudget::new(METADATA_CAPTURE_BYTES);
        let value = read_xattr_value(|buffer| {
            if !buffer.is_empty() && grow {
                fs::fsetxattr(fd, "user.growing", payload, XattrFlags::empty()).unwrap();
                grow = false;
            }
            fd_get_xattr(fd, OsStr::new("user.growing"), buffer)
        }, &mut budget).unwrap();
        assert_eq!(value, payload);
    }
}
