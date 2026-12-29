use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;

use rustix::fs::{
    self, AtFlags, CloneFlags, FileType, Gid, Mode, SeekFrom, Timestamps, Uid, XattrFlags,
};
use rustix::io::Errno;

use super::{
    CaptureBudget, DIRECTORY_FLAGS, METADATA_CAPTURE_BYTES, READ_FILE_FLAGS, SparseError,
    WRITE_NEW_FLAGS, copy_stats, copy_xattr_name, ensure_stable_link_metadata,
    list_xattr_names, next_extent, observe, observe_fd, observed_metadata, read_xattr_value, seek_retry,
    timespec, unsupported_metadata, visit_xattr_names, with_cleanup,
};
use crate::FileKind;
use crate::transfer::{
    Cancellation, CopyMethod, CopyStats, EntryIdentity, Metadata, MetadataTarget, MountIdentity,
    Preservation, Timestamp, Xattr,
};

const ACL_TYPE_EXTENDED: libc::c_int = 0x0000_0100;
const RESOURCE_FORK: &CStr = c"com.apple.ResourceFork";
/// Extended attribute calls address a resource fork with a 32-bit offset.
const RESOURCE_FORK_LIMIT: u64 = 1 << 32;

/// The kernel refuses to rename, link or remove an object carrying these.
pub(super) const BLOCKING_FLAGS: u32 =
    libc::UF_IMMUTABLE | libc::UF_APPEND | libc::SF_IMMUTABLE | libc::SF_APPEND;

const UF_DATAVAULT: u32 = 0x0000_0080;
const SF_RESTRICTED: u32 = 0x0008_0000;
const SF_NOUNLINK: u32 = 0x0010_0000;
const SF_FIRMLINK: u32 = 0x0080_0000;
const SF_DATALESS: u32 = 0x4000_0000;

/// Flags that describe how the source is stored or protected rather than
/// anything its owner set.
const UNPRESERVED_FLAGS: u32 = libc::UF_COMPRESSED
    | libc::UF_TRACKED
    | UF_DATAVAULT
    | SF_RESTRICTED
    | SF_NOUNLINK
    | SF_FIRMLINK
    | SF_DATALESS;

unsafe extern "C" {
    fn acl_init(count: libc::c_int) -> *mut libc::c_void;
    fn acl_get_fd_np(fd: libc::c_int, kind: libc::c_int) -> *mut libc::c_void;
    fn acl_set_fd_np(fd: libc::c_int, acl: *mut libc::c_void, kind: libc::c_int) -> libc::c_int;
    fn acl_to_text(acl: *mut libc::c_void, length: *mut libc::ssize_t) -> *mut libc::c_char;
    fn acl_from_text(text: *const libc::c_char) -> *mut libc::c_void;
    fn acl_free(object: *mut libc::c_void) -> libc::c_int;
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == -1 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

pub(super) fn directory_state(fd: BorrowedFd<'_>) -> io::Result<(EntryIdentity, MountIdentity)> {
    let identity = observe_fd(fd)?.identity;
    let device = identity.device;
    Ok((identity, MountIdentity { device, mount_id: device }))
}

/// The bytes that identify a directory's mount in a journal header, in ish's
/// format so that either shell recovers the other's journal.
pub(super) fn mount_record(fd: BorrowedFd<'_>) -> io::Result<Vec<u8>> {
    let device = observe_fd(fd)?.identity.device;
    let filesystem = fs::fstatfs(fd)?;
    const { assert!(size_of::<libc::fsid_t>() == size_of::<[i32; 2]>()) };
    // SAFETY: macOS defines fsid_t as two i32 words, and the sizes were compared above.
    let fsid = unsafe { std::mem::transmute_copy::<_, [i32; 2]>(&filesystem.f_fsid) };
    let mount_point: Vec<u8> = filesystem
        .f_mntonname
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| byte.cast_unsigned())
        .collect();
    let mut bytes = device.to_le_bytes().to_vec();
    for word in fsid {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&(mount_point.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&mount_point);
    Ok(bytes)
}

/// Flushes the descriptor through the drive's write cache, which `fsync`
/// alone does not do on macOS.
pub(super) fn sync_fd(fd: BorrowedFd<'_>) -> io::Result<()> {
    loop {
        match fs::fcntl_fullfsync(fd) {
            Err(Errno::INTR) => {}
            result => return result.map_err(Into::into),
        }
    }
}

fn restrictive_umask() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "macOS filesystem staging does not support a restrictive umask that removes owner read or search permission",
    )
}

/// Refuses a umask that would leave staging directories unreadable, before
/// anything is created. macOS before 27 cannot report its umask without
/// changing it, so there [`create_directory`] finds the problem instead.
pub(super) fn check_creation_mask() -> io::Result<()> {
    // SAFETY: the name is NUL-terminated and RTLD_DEFAULT searches loaded images.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"getumask".as_ptr()) };
    if symbol.is_null() {
        return Ok(());
    }
    // SAFETY: getumask takes no arguments and returns the process mask.
    let getumask: unsafe extern "C" fn() -> libc::mode_t = unsafe { std::mem::transmute(symbol) };
    // SAFETY: getumask reads the mask without changing process state.
    if unsafe { getumask() } & 0o500 != 0 { Err(restrictive_umask()) } else { Ok(()) }
}

/// Opens an entry itself, following nothing. `O_EVTONLY` needs no read
/// permission, so it works on an object whose ACL or mode denies reading.
fn open_entry(parent: BorrowedFd<'_>, name: &OsStr, flags: libc::c_int) -> io::Result<OwnedFd> {
    let name = CString::new(name.as_bytes())?;
    // SAFETY: `parent` is live and `name` is NUL-terminated.
    let raw = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags | libc::O_CLOEXEC) };
    check(raw)?;
    // SAFETY: openat returned a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

/// Creates a private destination directory and opens it.
pub(super) fn create_directory(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OwnedFd> {
    fs::mkdirat(parent, name, Mode::RWXU)?;
    open_private_directory(parent, name).map_err(|error| {
        with_cleanup(error, fs::unlinkat(parent, name, AtFlags::REMOVEDIR))
    })
}

/// Opens a just-created directory as mode 0700, without the ACL it may have
/// inherited. Permissions change through a descriptor, never by name.
pub(super) fn open_private_directory(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OwnedFd> {
    let created = observe(parent, name)?;
    if created.identity.kind != FileKind::Directory {
        return Err(io::Error::other("staging directory identity changed"));
    }
    if created.mode & 0o500 != 0o500 {
        return Err(restrictive_umask());
    }
    let held = open_entry(
        parent,
        name,
        libc::O_EVTONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
    )?;
    require_identity(held.as_fd(), created.identity)?;
    apply_acl(held.as_fd(), None)?;
    fs::fchmod(&held, Mode::RWXU)?;
    let directory = fs::openat(parent, name, DIRECTORY_FLAGS, Mode::empty())?;
    require_identity(directory.as_fd(), created.identity)?;
    if observe_fd(directory.as_fd())?.mode & 0o777 != 0o700 {
        return Err(unsupported_metadata(
            "the filesystem cannot make a directory private",
        ));
    }
    Ok(directory)
}

fn require_identity(fd: BorrowedFd<'_>, expected: EntryIdentity) -> io::Result<()> {
    if observe_fd(fd)?.identity == expected {
        Ok(())
    } else {
        Err(io::Error::other("staging entry identity changed"))
    }
}

/// Creates a private destination file, as a finished clone of the source when
/// the filesystem and the permissions on both sides allow it. The flag
/// reports a clone.
pub(super) fn create_file(
    source: BorrowedFd<'_>,
    parent: BorrowedFd<'_>,
    name: &OsStr,
    metadata: &Metadata,
) -> io::Result<(OwnedFd, bool)> {
    if clone_stays_accessible(parent, metadata)? {
        match fs::fclonefileat(source, parent, name, CloneFlags::NOOWNERCOPY) {
            Ok(()) => return open_clone(parent, name).map(|file| (file, true)),
            Err(Errno::NOTSUP | Errno::OPNOTSUPP | Errno::NOSYS | Errno::XDEV) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let file = fs::openat(parent, name, WRITE_NEW_FLAGS, Mode::from_raw_mode(0o600))?;
    Ok((file, false))
}

/// A clone starts with the source's mode and the ACL inherited from its new
/// parent. Either could deny the owner access to the clone.
fn clone_stays_accessible(parent: BorrowedFd<'_>, metadata: &Metadata) -> io::Result<bool> {
    if metadata.mode & 0o400 == 0 || metadata.acl.is_some() {
        return Ok(false);
    }
    Ok(capture_acl(parent, &mut CaptureBudget::new(METADATA_CAPTURE_BYTES))?.is_none())
}

fn open_clone(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<OwnedFd> {
    let created = observe(parent, name).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("clone at staging name {name:?} could not be identified and was left in place: {error}"),
        )
    })?;
    let held = open_entry(parent, name, libc::O_EVTONLY | libc::O_NOFOLLOW)?;
    require_identity(held.as_fd(), created.identity)?;
    let opened = (|| {
        prepare_target(held.as_fd())?;
        let file = fs::openat(parent, name, READ_FILE_FLAGS, Mode::empty())?;
        require_identity(file.as_fd(), created.identity)?;
        Ok(file)
    })();
    opened.map_err(|error| {
        if observe(parent, name).is_ok_and(|found| found.identity == created.identity) {
            with_cleanup(error, fs::unlinkat(parent, name, AtFlags::empty()))
        } else {
            error
        }
    })
}

/// Copies the whole file inside the kernel, keeping holes.
pub(super) fn copy_accelerated(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    length: u64,
    cancellation: &Cancellation,
) -> Result<CopyStats, SparseError> {
    let copied = (|| {
        seek_retry(source, SeekFrom::Start(0))?;
        seek_retry(destination, SeekFrom::Start(0))?;
        native_copy(source, destination, cancellation)
    })()
    .map_err(|error: io::Error| match error.raw_os_error() {
        Some(libc::ENOTSUP | libc::EOPNOTSUPP | libc::ENOSYS | libc::EXDEV) => {
            SparseError::Unsupported
        }
        _ => SparseError::Io(error),
    })?;
    if copied < length {
        return Err(SparseError::Io(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "source ended before the captured length",
        )));
    }
    let mut offset = 0;
    let mut holes = length;
    while let Some(extent) = match next_extent(source, offset, length) {
        Err(SparseError::Unsupported) => Some(0..length),
        extent => extent?,
    } {
        offset = extent.end;
        holes -= extent.end - extent.start;
        if offset == length {
            break;
        }
    }
    Ok(copy_stats(CopyMethod::Native, length, length - holes))
}

struct CopyfileState(libc::copyfile_state_t);

impl CopyfileState {
    fn set(&self, flag: u32, value: *const libc::c_void) -> io::Result<()> {
        // SAFETY: the state is live and `value` has the type its flag requires.
        check(unsafe { libc::copyfile_state_set(self.0, flag, value) })
    }
}

impl Drop for CopyfileState {
    fn drop(&mut self) {
        // SAFETY: the state came from copyfile_state_alloc and is freed only here.
        unsafe { libc::copyfile_state_free(self.0) };
    }
}

fn native_copy(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    cancellation: &Cancellation,
) -> io::Result<u64> {
    // SAFETY: the call takes no arguments and returns an owned state or null.
    let state = CopyfileState(unsafe { libc::copyfile_state_alloc() });
    if state.0.is_null() {
        return Err(io::Error::last_os_error());
    }
    state.set(
        libc::COPYFILE_STATE_STATUS_CB as u32,
        stop_when_cancelled as *const () as *const libc::c_void,
    )?;
    state.set(
        libc::COPYFILE_STATE_STATUS_CTX as u32,
        std::ptr::from_ref(cancellation).cast(),
    )?;
    // SAFETY: the descriptors, the state and the callback's context outlive this synchronous call.
    let result = check(unsafe {
        libc::fcopyfile(
            source.as_raw_fd(),
            destination.as_raw_fd(),
            state.0,
            libc::COPYFILE_DATA | libc::COPYFILE_DATA_SPARSE,
        )
    });
    cancellation.check()?;
    result?;
    let mut copied: libc::off_t = 0;
    // SAFETY: the state is live and COPYFILE_STATE_COPIED writes one off_t.
    check(unsafe {
        libc::copyfile_state_get(
            state.0,
            libc::COPYFILE_STATE_COPIED as u32,
            std::ptr::from_mut(&mut copied).cast(),
        )
    })?;
    u64::try_from(copied).map_err(io::Error::other)
}

extern "C" fn stop_when_cancelled(
    _what: libc::c_int,
    stage: libc::c_int,
    _state: libc::copyfile_state_t,
    _source: *const libc::c_char,
    _destination: *const libc::c_char,
    context: *mut libc::c_void,
) -> libc::c_int {
    // SAFETY: native_copy registers a live Cancellation as the context.
    let cancellation = unsafe { &*context.cast::<Cancellation>() };
    if stage == libc::COPYFILE_ERR || cancellation.is_cancelled() {
        libc::COPYFILE_QUIT
    } else {
        libc::COPYFILE_CONTINUE
    }
}

/// `EPERM` means the object cannot have attributes, as in [`list_names`].
fn resource_fork_length(fd: BorrowedFd<'_>) -> io::Result<Option<u64>> {
    match fs::fgetxattr_query(fd, RESOURCE_FORK) {
        Ok(length) => Ok(Some(length as u64)),
        Err(Errno::NOATTR | Errno::NOENT | Errno::NOTSUP | Errno::PERM) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Copies the source's resource fork in bounded chunks.
pub(super) fn copy_resource_fork(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    scratch: &mut [u8],
    cancellation: &Cancellation,
) -> io::Result<()> {
    let length = resource_fork_length(source)?
        .ok_or_else(|| io::Error::other("source resource fork disappeared before its copy"))?;
    if length > RESOURCE_FORK_LIMIT {
        return Err(unsupported_metadata("a resource fork over 4 GiB cannot be preserved"));
    }
    fs::fsetxattr(destination, RESOURCE_FORK, &[], XattrFlags::empty())?;
    let mut offset = 0_u64;
    while offset < length {
        cancellation.check()?;
        let wanted = usize::try_from((length - offset).min(scratch.len() as u64))
            .expect("a fork read is bounded by its buffer");
        let position = u32::try_from(offset).expect("a fork offset is below its 4 GiB limit");
        // SAFETY: the descriptor is live, the name is NUL-terminated and the buffer holds `wanted` bytes.
        let read = unsafe {
            libc::fgetxattr(
                source.as_raw_fd(),
                RESOURCE_FORK.as_ptr(),
                scratch.as_mut_ptr().cast(),
                wanted,
                position,
                0,
            )
        };
        let read = usize::try_from(read).map_err(|_| io::Error::last_os_error())?;
        if read == 0 || read > wanted {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "resource fork changed length during its copy",
            ));
        }
        // SAFETY: the descriptor is live, the name is NUL-terminated and the buffer holds `read` bytes.
        check(unsafe {
            libc::fsetxattr(
                destination.as_raw_fd(),
                RESOURCE_FORK.as_ptr(),
                scratch.as_ptr().cast(),
                read,
                position,
                0,
            )
        })?;
        offset += read as u64;
    }
    if resource_fork_length(source)? == Some(length)
        && resource_fork_length(destination)? == Some(length)
    {
        Ok(())
    } else {
        Err(io::Error::other("resource fork changed length during its copy"))
    }
}

fn with_target<T>(
    target: MetadataTarget<'_>,
    operation: impl FnOnce(BorrowedFd<'_>) -> io::Result<T>,
) -> io::Result<T> {
    match target {
        MetadataTarget::Fd(fd) => operation(fd),
        MetadataTarget::Symlink { parent, name } => {
            let link = open_entry(parent, name, libc::O_SYMLINK)?;
            if observe_fd(link.as_fd())?.identity.kind != FileKind::Symlink {
                return Err(io::Error::other("metadata target is no longer a symlink"));
            }
            operation(link.as_fd())
        }
    }
}

pub(in crate::transfer) fn capture(target: MetadataTarget<'_>) -> io::Result<Metadata> {
    with_target(target, |fd| {
        let observed = observe_fd(fd)?;
        let stat = fs::fstat(fd)?;
        let kind = observed.identity.kind;
        let mut budget = CaptureBudget::new(METADATA_CAPTURE_BYTES);
        let xattrs = read_xattrs(fd, &mut budget)?;
        let (acl, resource_fork) = if kind == FileKind::Symlink {
            if resource_fork_length(fd)?.is_some() {
                return Err(unsupported_metadata(
                    "a resource fork on a symlink cannot be preserved",
                ));
            }
            ensure_stable_link_metadata(observed, observe_fd(fd)?)?;
            (None, None)
        } else {
            (capture_acl(fd, &mut budget)?, resource_fork_length(fd)?)
        };
        Ok(Metadata {
            xattrs,
            acl,
            flags: stat.st_flags & !UNPRESERVED_FLAGS,
            birthtime: Some(Timestamp {
                seconds: stat.st_birthtime,
                nanoseconds: stat.st_birthtime_nsec as u32,
            }),
            resource_fork,
            ..observed_metadata(observed)
        })
    })
}

pub(in crate::transfer) fn apply(
    target: MetadataTarget<'_>,
    metadata: &Metadata,
    preservation: Preservation,
) -> io::Result<()> {
    with_target(target, |fd| {
        let before = observe_fd(fd)?;
        prepare_target(fd)?;
        let owner_matches = before.uid == metadata.uid && before.gid == metadata.gid;
        if preservation == Preservation::Move && !owner_matches {
            fs::fchown(
                fd,
                Some(Uid::from_raw(metadata.uid)),
                Some(Gid::from_raw(metadata.gid)),
            )?;
        }
        replace_xattrs(fd, &metadata.xattrs)?;
        if before.identity.kind != FileKind::Symlink {
            let mut mode = metadata.mode & 0o7777;
            if preservation == Preservation::Copy && !owner_matches {
                mode &= !0o6000;
            }
            fs::fchmod(fd, Mode::from_raw_mode(mode as _))?;
            apply_acl(fd, metadata.acl.as_deref())?;
        }
        fs::futimens(
            fd,
            &Timestamps {
                last_access: timespec(metadata.atime),
                last_modification: timespec(metadata.mtime),
            },
        )?;
        if let Some(birthtime) = metadata.birthtime {
            set_birthtime(fd, birthtime)?;
        }
        set_flags(fd, metadata.flags & !BLOCKING_FLAGS)
    })
}

pub(in crate::transfer) fn apply_final(
    target: MetadataTarget<'_>,
    metadata: &Metadata,
) -> io::Result<()> {
    if metadata.flags & BLOCKING_FLAGS == 0 {
        return Ok(());
    }
    with_target(target, |fd| set_flags(fd, metadata.flags))
}

/// Makes a new object writable by its owner whatever a clone or an inherited
/// ACL gave it.
fn prepare_target(fd: BorrowedFd<'_>) -> io::Result<()> {
    let stat = fs::fstat(fd)?;
    set_flags(fd, stat.st_flags & !BLOCKING_FLAGS)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Symlink {
        fs::fchmod(fd, Mode::from_raw_mode((stat.st_mode & 0o1777) | 0o700))?;
        apply_acl(fd, None)?;
    }
    Ok(())
}

fn set_flags(fd: BorrowedFd<'_>, flags: u32) -> io::Result<()> {
    let current = fs::fstat(fd)?.st_flags;
    let flags = (current & UNPRESERVED_FLAGS) | (flags & !UNPRESERVED_FLAGS);
    if flags == current {
        return Ok(());
    }
    // SAFETY: fchflags takes a live descriptor and a flag word.
    check(unsafe { libc::fchflags(fd.as_raw_fd(), flags) })
}

fn set_birthtime(fd: BorrowedFd<'_>, birthtime: Timestamp) -> io::Result<()> {
    let mut attributes = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: libc::ATTR_CMN_CRTIME,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let mut value = libc::timespec {
        tv_sec: birthtime.seconds,
        tv_nsec: birthtime.nanoseconds.into(),
    };
    // SAFETY: the descriptor is live and both structures have the layout fsetattrlist reads.
    check(unsafe {
        libc::fsetattrlist(
            fd.as_raw_fd(),
            std::ptr::from_mut(&mut attributes).cast(),
            std::ptr::from_mut(&mut value).cast(),
            size_of::<libc::timespec>(),
            0,
        )
    })
}

/// `flistxattr` reports `EPERM` for objects that cannot have attributes, such
/// as the `._name` files that hold them on `exFAT`.
fn list_names(fd: BorrowedFd<'_>, budget: &mut CaptureBudget) -> io::Result<Vec<u8>> {
    list_xattr_names(
        |buffer| {
            let listed = if buffer.is_empty() {
                fs::flistxattr_query(fd)
            } else {
                fs::flistxattr(fd, buffer)
            };
            listed.map_err(|error| if error == Errno::PERM { Errno::NOTSUP } else { error })
        },
        budget,
    )
}

/// Reads every extended attribute except the resource fork, which can be far
/// larger than the capture limit and is copied in chunks instead.
fn read_xattrs(fd: BorrowedFd<'_>, budget: &mut CaptureBudget) -> io::Result<Vec<Xattr>> {
    let names = list_names(fd, budget)?;
    let mut xattrs = Vec::new();
    visit_xattr_names(&names, |raw_name| {
        if raw_name == RESOURCE_FORK.to_bytes() {
            return Ok(());
        }
        let name = OsStr::from_bytes(raw_name);
        let value = read_xattr_value(
            |buffer| {
                if buffer.is_empty() {
                    fs::fgetxattr_query(fd, name)
                } else {
                    fs::fgetxattr(fd, name, buffer)
                }
            },
            budget,
        )?;
        budget.record(size_of::<Xattr>())?;
        xattrs.push(Xattr { name: copy_xattr_name(raw_name, budget)?, value });
        Ok(())
    })?;
    Ok(xattrs)
}

fn replace_xattrs(fd: BorrowedFd<'_>, wanted: &[Xattr]) -> io::Result<()> {
    let names = list_names(fd, &mut CaptureBudget::new(METADATA_CAPTURE_BYTES))?;
    visit_xattr_names(&names, |raw_name| {
        if raw_name == RESOURCE_FORK.to_bytes()
            || wanted.iter().any(|xattr| xattr.name.as_bytes() == raw_name)
        {
            return Ok(());
        }
        match fs::fremovexattr(fd, OsStr::from_bytes(raw_name)) {
            Ok(()) | Err(Errno::NOATTR) => Ok(()),
            Err(error) => Err(error.into()),
        }
    })?;
    for xattr in wanted {
        fs::fsetxattr(fd, &xattr.name, &xattr.value, XattrFlags::empty())?;
    }
    Ok(())
}

/// An ACL or ACL text allocated by the C library.
struct AclObject(*mut libc::c_void);

impl AclObject {
    fn new(object: *mut libc::c_void) -> io::Result<Self> {
        if object.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(object)) }
    }
}

impl Drop for AclObject {
    fn drop(&mut self) {
        // SAFETY: the object came from an acl_* allocator and is freed only here.
        unsafe { acl_free(self.0) };
    }
}

/// Reads the object's ACL as text, or `None` when it has none.
fn capture_acl(fd: BorrowedFd<'_>, budget: &mut CaptureBudget) -> io::Result<Option<Vec<u8>>> {
    // SAFETY: the descriptor is live and the type is Darwin's only ACL type.
    let acl = match AclObject::new(unsafe { acl_get_fd_np(fd.as_raw_fd(), ACL_TYPE_EXTENDED) }) {
        Ok(acl) => acl,
        Err(error) => {
            return match error.raw_os_error() {
                Some(libc::ENOENT | libc::ENOATTR | libc::ENOTSUP | libc::EOPNOTSUPP) => Ok(None),
                _ => Err(error),
            };
        }
    };
    // SAFETY: the ACL is live and a null length is allowed.
    let text = AclObject::new(unsafe { acl_to_text(acl.0, std::ptr::null_mut()) }.cast())?;
    // SAFETY: acl_to_text returned a NUL-terminated string that `text` keeps alive.
    let bytes = unsafe { CStr::from_ptr(text.0.cast()) }.to_bytes();
    budget.record(bytes.len())?;
    Ok(Some(bytes.to_vec()))
}

/// Gives the object exactly this ACL. Removing one succeeds on a filesystem
/// without ACLs, which has nothing to remove.
fn apply_acl(fd: BorrowedFd<'_>, text: Option<&[u8]>) -> io::Result<()> {
    let acl = match text {
        Some(text) => {
            let text = CString::new(text)?;
            // SAFETY: `text` is NUL-terminated and live for the call.
            AclObject::new(unsafe { acl_from_text(text.as_ptr()) })?
        }
        // SAFETY: acl_init allocates an empty ACL.
        None => AclObject::new(unsafe { acl_init(0) })?,
    };
    // SAFETY: the ACL and the descriptor are live.
    let set = check(unsafe { acl_set_fd_np(fd.as_raw_fd(), acl.0, ACL_TYPE_EXTENDED) });
    match set {
        Err(error)
            if text.is_none()
                && matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EOPNOTSUPP)) =>
        {
            Ok(())
        }
        set => set,
    }
}
