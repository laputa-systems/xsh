use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rustix::fs::{self, AtFlags, FileType, FlockOperation, Mode, OFlags};
use rustix::io::Errno;

use crate::FileKind;
use crate::transfer::{
    Ancestor, Boundary, EntryIdentity, Publication, Removal, RemovalError, Retirement,
};

use super::{MountIdentity, directory_state, host, observation_from_stat};

const PREFIX: &[u8] = b".fdu-quarantine-v2-";
const MAGIC: &[u8] = b"fdu quarantine\0\x02";
const INTENT_MAGIC: &[u8] = b"fdu capture\0\x02";
const MAX_RECORD: usize = 1024 * 1024;
const DIRECTORY_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

#[derive(Clone, Debug)]
enum RecordKind {
    Retirement,
    Stage,
    Replacement(Publication),
}

struct Intent {
    root: EntryIdentity,
    parents: Vec<Ancestor>,
    name: OsString,
    expected: Option<EntryIdentity>,
    kind: RecordKind,
}

/// A locked, versioned journal directory for one root.
///
/// The session owns a private mode-0700 directory in the root, records stage,
/// retirement and replacement intents, and holds a nonblocking exclusive lock
/// on the root for its lifetime.
pub struct Session {
    owner: u32,
    root: RootLock,
    directory: OwnedFd,
    name: OsString,
    mount: MountIdentity,
    next: AtomicU64,
    recovery_required: AtomicBool,
    _active_root: ActiveRoot,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Session")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

struct RootLock {
    fd: OwnedFd,
    owner: u32,
}

impl AsFd for RootLock {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl RootLock {
    fn release(&self) -> io::Result<()> {
        if std::process::id() == self.owner {
            retry(|| fs::flock(self.fd.as_fd(), FlockOperation::Unlock))?;
        }
        Ok(())
    }
}

impl Drop for RootLock {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn euid() -> u32 {
    rustix::process::geteuid().as_raw()
}

static ACTIVE_ROOTS: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());

struct ActiveRoot {
    identity: (u64, u64),
    owner: u32,
}

impl ActiveRoot {
    fn register(identity: EntryIdentity) -> Self {
        let identity = (identity.device, identity.inode);
        let owner = std::process::id();
        ACTIVE_ROOTS
            .lock()
            .unwrap()
            .push((identity.0, identity.1));
        Self { identity, owner }
    }

    fn holds(identity: EntryIdentity) -> bool {
        ACTIVE_ROOTS
            .lock()
            .unwrap()
            .contains(&(identity.device, identity.inode))
    }

    fn register_directory(identity: EntryIdentity) -> ActiveRoot {
        ActiveRoot::register(identity)
    }
}

impl Drop for ActiveRoot {
    fn drop(&mut self) {
        if std::process::id() == self.owner {
            let mut roots = ACTIVE_ROOTS.lock().unwrap();
            if let Some(index) = roots
                .iter()
                .position(|identity| *identity == self.identity)
            {
                roots.remove(index);
            }
        }
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn retry<T>(mut operation: impl FnMut() -> rustix::io::Result<T>) -> io::Result<T> {
    loop {
        match operation() {
            Err(Errno::INTR) => continue,
            result => return result.map_err(Into::into),
        }
    }
}

fn sync(fd: BorrowedFd<'_>) -> io::Result<()> {
    retry(|| fs::fsync(fd))
}

pub(super) fn read_names(fd: BorrowedFd<'_>) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in fs::Dir::read_from(fd)? {
        let entry = entry?;
        let bytes = entry.file_name().to_bytes();
        if bytes != b"." && bytes != b".." {
            names.push(OsString::from_vec(bytes.to_vec()));
        }
    }
    Ok(names)
}

fn entry_identity(stat: &fs::Stat) -> EntryIdentity {
    observation_from_stat(stat).identity
}

fn take_kind(bytes: &mut &[u8]) -> io::Result<FileKind> {
    crate::transfer::kind_from_code(take(bytes, 1)?[0])
}

fn read(fd: BorrowedFd<'_>, name: &OsStr) -> io::Result<Vec<u8>> {
    let file = retry(|| {
        fs::openat(
            fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
    })?;
    let metadata = retry(|| fs::fstat(&file))?;
    if FileType::from_raw_mode(metadata.st_mode) != FileType::RegularFile
        || metadata.st_size < 0
        || metadata.st_size as u64 > MAX_RECORD as u64
        || metadata.st_uid != euid()
        || metadata.st_nlink != 1
        || metadata.st_mode & 0o077 != 0
    {
        return Err(invalid(
            "recovery record owner, mode, type, or size is invalid",
        ));
    }
    let mut bytes = Vec::new();
    let mut file = std::fs::File::from(file);
    Read::by_ref(&mut file)
        .take(MAX_RECORD as u64 + 1)
        .read_to_end(&mut bytes)?;
    let after = retry(|| fs::fstat(&file))?;
    if metadata.st_dev != after.st_dev
        || metadata.st_ino != after.st_ino
        || metadata.st_size != after.st_size
        || metadata.st_mode != after.st_mode
        || metadata.st_uid != after.st_uid
        || metadata.st_gid != after.st_gid
        || metadata.st_nlink != after.st_nlink
        || metadata.st_mtime != after.st_mtime
        || metadata.st_mtime_nsec != after.st_mtime_nsec
        || metadata.st_ctime != after.st_ctime
        || metadata.st_ctime_nsec != after.st_ctime_nsec
    {
        return Err(invalid("recovery record changed while reading"));
    }
    if bytes.len() > MAX_RECORD {
        return Err(invalid("recovery record exceeds bound"));
    }
    Ok(bytes)
}

fn write_pending(fd: BorrowedFd<'_>, temporary: &OsStr, bytes: &[u8]) -> io::Result<std::fs::File> {
    if bytes.len() > MAX_RECORD {
        return Err(invalid("recovery record exceeds bound"));
    }
    let record = retry(|| {
        fs::openat(
            fd,
            temporary,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
    })?;
    retry(|| fs::fchmod(&record, Mode::RUSR | Mode::WUSR))?;
    let mut file = std::fs::File::from(record);
    file.write_all(bytes)?;
    Ok(file)
}

fn publish(fd: BorrowedFd<'_>, temporary: &OsStr, name: &OsStr, bytes: &[u8]) -> io::Result<()> {
    let file = write_pending(fd, temporary, bytes)?;
    file.sync_all()?;
    fs::renameat_with(fd, temporary, fd, name, fs::RenameFlags::NOREPLACE)?;
    sync(fd)
}

fn put_file_identity(bytes: &mut Vec<u8>, identity: EntryIdentity) {
    bytes.extend_from_slice(&identity.device.to_le_bytes());
    bytes.extend_from_slice(&identity.inode.to_le_bytes());
}

fn take_file_identity(bytes: &mut &[u8]) -> io::Result<EntryIdentity> {
    let device = u64::from_le_bytes(take(bytes, 8)?.try_into().unwrap());
    let inode = u64::from_le_bytes(take(bytes, 8)?.try_into().unwrap());
    Ok(EntryIdentity {
        device,
        inode,
        kind: FileKind::Directory,
    })
}

fn put_identity(bytes: &mut Vec<u8>, identity: EntryIdentity) {
    put_file_identity(bytes, identity);
    bytes.push(crate::transfer::kind_code(identity.kind));
}

fn put_name(bytes: &mut Vec<u8>, name: &OsStr) -> io::Result<()> {
    crate::transfer::validate_name(name.as_bytes())?;
    bytes.extend_from_slice(
        &u32::try_from(name.len())
            .map_err(|_| invalid("recovery name is too long"))?
            .to_le_bytes(),
    );
    bytes.extend_from_slice(name.as_bytes());
    Ok(())
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]> {
    if bytes.len() < len {
        return Err(invalid("truncated recovery record"));
    }
    let (value, rest) = bytes.split_at(len);
    *bytes = rest;
    Ok(value)
}

fn take_identity(bytes: &mut &[u8]) -> io::Result<EntryIdentity> {
    let device = u64::from_le_bytes(take(bytes, 8)?.try_into().unwrap());
    let inode = u64::from_le_bytes(take(bytes, 8)?.try_into().unwrap());
    Ok(EntryIdentity {
        device,
        inode,
        kind: take_kind(bytes)?,
    })
}

fn take_name(bytes: &mut &[u8]) -> io::Result<OsString> {
    let len = u32::from_le_bytes(take(bytes, 4)?.try_into().unwrap()) as usize;
    let name = take(bytes, len)?;
    crate::transfer::validate_name(name)?;
    Ok(OsString::from_vec(name.to_vec()))
}

impl Intent {
    fn encode(&self) -> io::Result<Vec<u8>> {
        let mut bytes = INTENT_MAGIC.to_vec();
        put_file_identity(&mut bytes, self.root);
        bytes.extend_from_slice(
            &u32::try_from(self.parents.len())
                .map_err(|_| invalid("recovery path is too deep"))?
                .to_le_bytes(),
        );
        for parent in &self.parents {
            put_name(&mut bytes, &parent.name)?;
            put_file_identity(&mut bytes, parent.identity);
        }
        put_name(&mut bytes, &self.name)?;
        bytes.push(match &self.kind {
            RecordKind::Retirement => 0,
            RecordKind::Stage => 1,
            RecordKind::Replacement(_) => 2,
        });
        match (&self.kind, self.expected) {
            (RecordKind::Retirement | RecordKind::Replacement(_), Some(expected)) => {
                put_identity(&mut bytes, expected);
            }
            (RecordKind::Stage, None) => {}
            _ => return Err(invalid("recovery record kind and expected object disagree")),
        }
        if let RecordKind::Replacement(publication) = &self.kind {
            put_identity(&mut bytes, publication.source);
            put_file_identity(&mut bytes, publication.destination_parent);
            put_name(&mut bytes, &publication.destination_name)?;
        }
        if bytes.len() > MAX_RECORD {
            return Err(invalid("recovery record exceeds bound"));
        }
        Ok(bytes)
    }

    fn decode(mut bytes: &[u8]) -> io::Result<Self> {
        if take(&mut bytes, INTENT_MAGIC.len())? != INTENT_MAGIC {
            return Err(invalid("unknown recovery intent version"));
        }
        let root = take_file_identity(&mut bytes)?;
        let count = u32::from_le_bytes(take(&mut bytes, 4)?.try_into().unwrap()) as usize;
        if count > bytes.len() / 21 {
            return Err(invalid("invalid recovery ancestor count"));
        }
        let mut parents = Vec::with_capacity(count);
        for _ in 0..count {
            parents.push(Ancestor {
                name: take_name(&mut bytes)?,
                identity: take_file_identity(&mut bytes)?,
            });
        }
        let name = take_name(&mut bytes)?;
        let tag = take(&mut bytes, 1)?[0];
        if tag > 2 {
            return Err(invalid("unknown recovery record kind"));
        }
        let expected = if tag == 1 {
            None
        } else {
            Some(take_identity(&mut bytes)?)
        };
        let kind = match tag {
            0 => RecordKind::Retirement,
            1 => RecordKind::Stage,
            2 => {
                let source = take_identity(&mut bytes)?;
                let destination_parent = take_file_identity(&mut bytes)?;
                RecordKind::Replacement(Publication::new(
                    source,
                    destination_parent,
                    take_name(&mut bytes)?,
                )?)
            }
            _ => unreachable!(),
        };
        if !bytes.is_empty() {
            return Err(invalid("trailing recovery record data"));
        }
        Ok(Self {
            root,
            parents,
            name,
            expected,
            kind,
        })
    }

    fn parent(&self, root: BorrowedFd<'_>, mount: &MountIdentity) -> io::Result<OwnedFd> {
        let (found, found_mount) = directory_state(root)?;
        if found != self.root || found_mount != *mount {
            return Err(invalid("recovery root identity changed"));
        }
        parent_of(root, &self.parents, mount)
    }
}

fn parent_of(
    root: BorrowedFd<'_>,
    parents: &[Ancestor],
    mount: &MountIdentity,
) -> io::Result<OwnedFd> {
    let mut fd = retry(|| fs::openat(root, c".", DIRECTORY_FLAGS, Mode::empty()))?;
    for parent in parents {
        let next = retry(|| fs::openat(&fd, &parent.name, DIRECTORY_FLAGS, Mode::empty()))?;
        let (found, found_mount) = directory_state(next.as_fd())?;
        if found != parent.identity || found_mount != *mount {
            return Err(invalid("recovery parent identity or mount changed"));
        }
        fd = next;
    }
    Ok(fd)
}

fn retained(workspace: &OsStr, capture: Option<&OsStr>, error: io::Error) -> io::Error {
    let mut location = std::path::PathBuf::from(workspace);
    if let Some(capture) = capture {
        location.push(capture);
    }
    io::Error::new(
        error.kind(),
        format!("{error}; retained at scan root/{location:?}; inspect it before retrying"),
    )
}

/// One entry of a [`Session::remove_batch`] call while it is in flight.
struct BatchEntry {
    index: usize,
    intent: Intent,
    capture: OsString,
    record: OsString,
    pending: OsString,
    expected: EntryIdentity,
    published: bool,
    captured: bool,
    unlinked: bool,
}

fn batch_failure(error: &io::Error) -> RemovalError {
    RemovalError {
        removed: false,
        error: io::Error::new(error.kind(), error.to_string()),
    }
}

fn batch_unfinished_outcomes(
    outcomes: Vec<Option<Result<Removal, RemovalError>>>,
) -> Vec<Result<Removal, RemovalError>> {
    outcomes
        .into_iter()
        .map(|outcome| {
            outcome.unwrap_or_else(|| Err(batch_failure(&invalid("batch entry was not attempted"))))
        })
        .collect()
}

fn fill_unsolved(outcomes: &mut [Option<Result<Removal, RemovalError>>], error: &io::Error) {
    for outcome in outcomes.iter_mut() {
        if outcome.is_none() {
            *outcome = Some(Err(batch_failure(error)));
        }
    }
}

fn append_cleanup(error: &io::Error, cleanup: Option<&io::Error>) -> io::Error {
    match cleanup {
        Some(cleanup) => io::Error::new(
            error.kind(),
            format!("{error}; journal cleanup failed: {cleanup}"),
        ),
        None => io::Error::new(error.kind(), error.to_string()),
    }
}

fn abandon_fresh_session(root: BorrowedFd<'_>, name: &OsStr) -> io::Result<()> {
    let observed = match retry(|| fs::statat(root, name, AtFlags::SYMLINK_NOFOLLOW)) {
        Ok(stat) => stat,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if FileType::from_raw_mode(observed.st_mode) != FileType::Directory
        || observed.st_uid != euid()
    {
        return Err(invalid(
            "fresh session cleanup found a foreign or non-directory entry",
        ));
    }
    let expected = entry_identity(&observed);
    let directory = retry(|| fs::openat(root, name, DIRECTORY_FLAGS, Mode::empty()))?;
    if entry_identity(&retry(|| fs::fstat(directory.as_fd()))?) != expected {
        return Err(invalid(
            "fresh session cleanup found a substituted directory",
        ));
    }
    for record in [OsStr::new("pending-header"), OsStr::new("header")] {
        match fs::unlinkat(&directory, record, AtFlags::empty()) {
            Ok(()) | Err(Errno::NOENT) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let _ = sync(directory.as_fd());
    fs::unlinkat(root, name, AtFlags::REMOVEDIR)?;
    let _ = sync(root);
    Ok(())
}

fn start_failure(error: io::Error) -> io::Error {
    let hint = if error.kind() == io::ErrorKind::Unsupported {
        "this filesystem does not support the operations XSH staging requires"
    } else {
        "no entry was captured"
    };
    io::Error::new(
        error.kind(),
        format!("staging session initialization failed: {error}; {hint}"),
    )
}

fn lock(root: BorrowedFd<'_>) -> io::Result<RootLock> {
    let fd = retry(|| fs::openat(root, c".", DIRECTORY_FLAGS, Mode::empty()))?;
    fs::flock(&fd, FlockOperation::NonBlockingLockExclusive).map_err(|error| {
        io::Error::new(
            io::Error::from(error).kind(),
            "another filesystem operation owns this directory",
        )
    })?;
    Ok(RootLock {
        fd,
        owner: std::process::id(),
    })
}

pub(super) fn validate_directory(fd: BorrowedFd<'_>) -> io::Result<()> {
    let stat = retry(|| fs::fstat(fd))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != euid()
        || stat.st_mode & 0o077 != 0
    {
        return Err(invalid(
            "quarantine directory owner, mode, or type is invalid",
        ));
    }
    Ok(())
}

/// Removes a session directory that has no header and no journal entry: a
/// crash left it while the session was created or finished.
fn discard_unstarted_session(
    root: BorrowedFd<'_>,
    directory: BorrowedFd<'_>,
    name: &OsStr,
) -> io::Result<bool> {
    if read_names(directory)?.iter().any(|entry| entry != "pending-header") {
        return Ok(false);
    }
    abandon_fresh_session(root, name)?;
    Ok(true)
}

/// Fails once after recovering a journal, so the caller rescans before acting.
fn recover(root: BorrowedFd<'_>) -> io::Result<()> {
    let (root_identity, mount) = directory_state(root)?;
    let mut recovered = false;
    let mut displaced = String::new();
    for name in read_names(root)? {
        let bytes = name.as_bytes();
        if bytes.starts_with(b".ish-fs-stage-")
            || bytes.starts_with(b".ish-fs-retired-")
            || bytes.starts_with(b".ish-fs-intent-")
        {
            return Err(retained(
                &name,
                None,
                invalid("legacy ish artifact requires inspection; ownership is unknown"),
            ));
        }
        if !bytes.starts_with(b".fdu-quarantine-") {
            continue;
        }
        if !bytes.starts_with(PREFIX) {
            return Err(retained(&name, None, invalid("unknown quarantine version")));
        }
        let suffix = &bytes[PREFIX.len()..];
        if suffix.len() != 32
            || !suffix
                .iter()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
        {
            return Err(retained(&name, None, invalid("invalid quarantine session name")));
        }
        let directory = retry(|| fs::openat(root, &name, DIRECTORY_FLAGS, Mode::empty()))
            .map_err(|error| retained(&name, None, error))?;
        validate_directory(directory.as_fd()).map_err(|error| retained(&name, None, error))?;
        if discard_unstarted_session(root, directory.as_fd(), &name)
            .map_err(|error| retained(&name, None, error))?
        {
            continue;
        }
        let header = read(directory.as_fd(), OsStr::new("header")).map_err(|error| {
            retained(
                &name,
                None,
                io::Error::new(
                    error.kind(),
                    format!("ambiguous quarantine directory: {error}"),
                ),
            )
        })?;
        if !header.starts_with(MAGIC) {
            return Err(retained(
                &name,
                None,
                invalid("unknown or damaged quarantine header"),
            ));
        }
        let mut data = &header[MAGIC.len()..];
        let recorded_root =
            take_file_identity(&mut data).map_err(|error| retained(&name, None, error))?;
        let uid = u32::from_le_bytes(take(&mut data, 4)?.try_into().unwrap());
        let session = take_file_identity(&mut data)?;
        if data != host::mount_record(root)? {
            return Err(retained(&name, None, invalid("quarantine mount identity changed")));
        }
        if uid != euid() || session != directory_state(directory.as_fd())?.0 {
            return Err(retained(
                &name,
                None,
                invalid("quarantine header owner or session identity changed"),
            ));
        }
        if recorded_root != root_identity
            || directory_state(directory.as_fd())?.1 != mount
        {
            return Err(retained(
                &name,
                None,
                invalid("quarantine root identity or mount changed"),
            ));
        }
        if let Some(notice) = recover_directory(root, directory.as_fd(), &name, &mount)? {
            displaced = format!("; {notice}");
        }
        fs::unlinkat(&directory, c"header", AtFlags::empty())?;
        sync(directory.as_fd())?;
        fs::unlinkat(root, &name, AtFlags::REMOVEDIR)?;
        sync(root)?;
        recovered = true;
    }
    if recovered {
        return Err(io::Error::other(format!(
            "interrupted filesystem operation state recovered; rescan before continuing{displaced}"
        )));
    }
    Ok(())
}

/// Whether the destination name of a replacement holds the object it published.
/// The record names the destination directory by identity alone, so this is
/// known only for a destination in `root` itself.
fn replacement_published(root: BorrowedFd<'_>, publication: &Publication) -> io::Result<bool> {
    if directory_state(root)?.0 != publication.destination_parent {
        return Ok(false);
    }
    match retry(|| fs::statat(root, &publication.destination_name, AtFlags::SYMLINK_NOFOLLOW)) {
        Ok(stat) => Ok(entry_identity(&stat) == publication.source),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Removes a displaced object, or reports `false` for a directory that has
/// entries, which the replacement would have put back too.
fn retire_displaced(parent: BorrowedFd<'_>, name: &OsStr, kind: FileKind) -> io::Result<bool> {
    let flags = if kind == FileKind::Directory { AtFlags::REMOVEDIR } else { AtFlags::empty() };
    match fs::unlinkat(parent, name, flags) {
        Ok(()) => Ok(true),
        Err(Errno::NOTEMPTY) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn swapped(name: &OsStr, publication: &Publication) -> String {
    format!(
        "{name:?} now holds the object that {:?} held before an interrupted replacement",
        publication.destination_name
    )
}

fn recover_directory(
    root: BorrowedFd<'_>,
    directory: BorrowedFd<'_>,
    workspace: &OsStr,
    mount: &MountIdentity,
) -> io::Result<Option<String>> {
    let mut displaced = None;
    for name in read_names(directory)? {
        let bytes = name.as_bytes();
        if bytes == b"header" {
            continue;
        }
        if bytes.starts_with(b"pending-") {
            return Err(retained(
                workspace,
                Some(&name),
                invalid("unpublished recovery record requires inspection"),
            ));
        }
        if let Some(id) = bytes.strip_suffix(b".entry") {
            match retry(|| fs::statat(directory, &name, AtFlags::SYMLINK_NOFOLLOW)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(retained(workspace, Some(&name), error)),
                Ok(_) => {}
            }
            let mut record = id.to_vec();
            record.extend_from_slice(b".intent");
            if retry(|| fs::statat(directory, OsStr::from_bytes(&record), AtFlags::SYMLINK_NOFOLLOW))
                .is_ok()
            {
                continue;
            }
            return Err(retained(
                workspace,
                Some(&name),
                invalid("unrecognized quarantine entry"),
            ));
        }
        let id = bytes
            .strip_suffix(b".intent")
            .ok_or_else(|| retained(workspace, Some(&name), invalid("unrecognized quarantine entry")))?;
        if id.is_empty() || !id.iter().all(u8::is_ascii_digit) {
            return Err(retained(
                workspace,
                Some(&name),
                invalid("invalid capture identifier"),
            ));
        }
        let capture = OsString::from_vec([id, b".entry"].concat());
        let intent = Intent::decode(
            &read(directory, &name).map_err(|error| retained(workspace, Some(&name), error))?,
        )
        .map_err(|error| retained(workspace, Some(&name), error))?;
        let parent =
            intent
                .parent(root, mount)
                .map_err(|error| retained(workspace, Some(&capture), error))?;
        let live_replacement = match &intent.kind {
            RecordKind::Replacement(publication)
                if directory_state(parent.as_fd())?.0 != directory_state(directory)?.0 =>
            {
                Some(publication)
            }
            _ => None,
        };
        let published = match live_replacement {
            Some(publication) => replacement_published(root, publication)?,
            None => false,
        };
        match retry(|| fs::statat(directory, &capture, AtFlags::SYMLINK_NOFOLLOW)) {
            Ok(stat) => {
                if matches!(intent.kind, RecordKind::Stage) {
                    return Err(retained(
                        workspace,
                        Some(&capture),
                        invalid("unpublished staging object requires inspection"),
                    ));
                }
                if let Some(expected) = intent.expected
                    && entry_identity(&stat) != expected
                {
                    return Err(retained(
                        workspace,
                        Some(&capture),
                        invalid("captured object identity or kind changed"),
                    ));
                }
                let retired = published
                    && retire_displaced(directory, &capture, entry_identity(&stat).kind)
                        .map_err(|error| retained(workspace, Some(&capture), error))?;
                if !retired {
                    fs::renameat_with(
                        directory,
                        &capture,
                        &parent,
                        &intent.name,
                        fs::RenameFlags::NOREPLACE,
                    )
                    .map_err(|error| retained(workspace, Some(&capture), error.into()))?;
                    if let Some(publication) = live_replacement {
                        displaced = Some(swapped(&intent.name, publication));
                    }
                }
                sync(parent.as_fd()).map_err(|error| retained(workspace, None, error))?;
                sync(directory).map_err(|error| retained(workspace, None, error))?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let RecordKind::Replacement(publication) = &intent.kind {
                    match retry(|| {
                        fs::statat(parent.as_fd(), &intent.name, AtFlags::SYMLINK_NOFOLLOW)
                    }) {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => return Err(retained(workspace, Some(&name), error)),
                        Ok(stat) => {
                            let found = entry_identity(&stat);
                            if found != publication.source && live_replacement.is_none() {
                                return Err(retained(
                                    workspace,
                                    Some(&name),
                                    invalid(
                                        "replacement interrupted before capture; publication is not replayed",
                                    ),
                                ));
                            }
                            if Some(found) == intent.expected {
                                let retired = published
                                    && retire_displaced(parent.as_fd(), &intent.name, found.kind)
                                        .map_err(|error| retained(workspace, Some(&name), error))?;
                                if !retired {
                                    displaced = Some(swapped(&intent.name, publication));
                                }
                            }
                        }
                    }
                }
                sync(parent.as_fd())?;
                sync(directory)?;
            }
            Err(error) => return Err(retained(workspace, Some(&capture), error)),
        }
        fs::unlinkat(directory, &name, AtFlags::empty())?;
        sync(directory)?;
    }
    Ok(displaced)
}

fn random_bytes() -> io::Result<[u8; 16]> {
    let mut random = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(random)
}

fn create_session_directory(
    root: BorrowedFd<'_>,
    mut random: impl FnMut() -> io::Result<[u8; 16]>,
) -> io::Result<OsString> {
    for _ in 0..16 {
        let mut name = PREFIX.to_vec();
        for byte in random()? {
            name.extend_from_slice(format!("{byte:02x}").as_bytes());
        }
        let name = OsString::from_vec(name);
        match fs::mkdirat(root, &name, Mode::RWXU) {
            Ok(()) => return Ok(name),
            Err(Errno::EXIST) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "quarantine random name collision limit reached",
    ))
}

impl Session {
    /// Locks `root`, recovers any prior journal there, and creates a new
    /// session directory.
    ///
    /// A root with recovered state fails so the caller rescans before acting.
    pub fn start(root: BorrowedFd<'_>) -> io::Result<Self> {
        host::check_creation_mask().map_err(start_failure)?;
        let root_lock = lock(root)?;
        recover(root_lock.as_fd())?;
        let mount = super::mount_identity(root_lock.as_fd())?;
        let active_root = ActiveRoot::register(directory_state(root_lock.as_fd())?.0);
        let name = create_session_directory(root_lock.as_fd(), random_bytes)?;
        let initiated = (|| -> io::Result<OwnedFd> {
            let directory = host::open_private_directory(root_lock.as_fd(), &name)?;
            (|| {
                fs::fchmod(&directory, Mode::RWXU)?;
                validate_directory(directory.as_fd())?;
                let (session_identity, session_mount) = directory_state(directory.as_fd())?;
                if session_mount != mount {
                    return Err(invalid("quarantine is on another mount"));
                }
                ActiveRoot::register_directory(session_identity);
                let mut header = MAGIC.to_vec();
                put_file_identity(&mut header, directory_state(root_lock.as_fd())?.0);
                header.extend_from_slice(&euid().to_le_bytes());
                put_file_identity(&mut header, session_identity);
                header.extend_from_slice(&host::mount_record(root_lock.as_fd())?);
                publish(
                    directory.as_fd(),
                    OsStr::new("pending-header"),
                    OsStr::new("header"),
                    &header,
                )?;
                sync(root_lock.as_fd())
            })()?;
            Ok(directory)
        })();
        let directory = match initiated {
            Ok(directory) => directory,
            Err(error) => {
                return Err(match abandon_fresh_session(root_lock.as_fd(), &name) {
                    Ok(()) => start_failure(error),
                    Err(cleanup) => io::Error::new(
                        error.kind(),
                        format!(
                            "{error}; retained at scan root/{name:?}; empty staging directory could not be removed: {cleanup}"
                        ),
                    ),
                });
            }
        };
        Ok(Self {
            owner: std::process::id(),
            root: root_lock,
            directory,
            name,
            mount,
            next: AtomicU64::new(0),
            recovery_required: AtomicBool::new(false),
            _active_root: active_root,
        })
    }

    fn require_owner(&self) -> io::Result<()> {
        if std::process::id() != self.owner {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "quarantine session belongs to another process",
            ));
        }
        Ok(())
    }

    /// Locks `root` and recovers any prior journal there without creating a
    /// session.
    ///
    /// A root with recovered state fails so the caller rescans before acting.
    pub fn check_recovery(root: BorrowedFd<'_>) -> io::Result<()> {
        if ActiveRoot::holds(directory_state(root)?.0) {
            return Ok(());
        }
        let root_lock = lock(root)?;
        recover(root_lock.as_fd())
    }

    /// The open private session directory.
    pub fn directory(&self) -> BorrowedFd<'_> {
        self.directory.as_fd()
    }

    /// The session directory name within the root.
    pub fn name(&self) -> &OsStr {
        &self.name
    }

    /// Whether `fd` names the private staging directory of a live journal.
    pub(super) fn is_staging_root(fd: BorrowedFd<'_>) -> io::Result<bool> {
        Ok(ActiveRoot::holds(directory_state(fd)?.0))
    }

    /// Reserves the next capture name for a staged object.
    pub fn stage_name(&self) -> OsString {
        OsString::from(format!("{}.entry", self.next.fetch_add(1, Ordering::Relaxed)))
    }

    /// Records an unpublished staged object before it is created.
    pub fn register_stage(&self, name: &OsStr) -> io::Result<OsString> {
        self.require_owner()?;
        let id = name
            .as_bytes()
            .strip_suffix(b".entry")
            .ok_or_else(|| invalid("stage name is not a journal entry"))?;
        if id.is_empty() || !id.iter().all(u8::is_ascii_digit) {
            return Err(invalid("invalid stage identifier"));
        }
        let record = OsString::from_vec([id, b".intent"].concat());
        let pending = OsString::from_vec([b"pending-", id].concat());
        let intent = Intent {
            root: directory_state(self.root.as_fd())?.0,
            parents: Vec::new(),
            name: name.to_os_string(),
            expected: None,
            kind: RecordKind::Stage,
        };
        publish(
            self.directory.as_fd(),
            &pending,
            &record,
            &intent.encode()?,
        )?;
        Ok(record)
    }

    /// Removes a stage record after the staged object was published or
    /// cleaned up.
    pub fn clear_stage(&self, record: &OsStr) -> io::Result<()> {
        self.require_owner()?;
        self.clear_record(record)
    }

    /// Captures and removes one entry under the journal.
    ///
    /// The callback observes each boundary. A capture is restored before an
    /// unlink on failure; a completed unlink is never replayed by recovery.
    pub fn remove(
        &self,
        parent: BorrowedFd<'_>,
        request: Retirement,
        authorize: impl FnMut(Boundary, BorrowedFd<'_>, &OsStr) -> io::Result<()>,
    ) -> Result<Removal, RemovalError> {
        self.remove_with_publication(parent, request, None, || Ok(()), authorize)
    }

    /// Captures and removes the displaced object of an atomic replacement.
    ///
    /// The replacement intent names both objects before `publish_entry`
    /// exchanges them. Recovery never exchanges them again: it finishes the
    /// removal when it finds the published object at a destination in the root,
    /// and otherwise keeps both objects and says which name holds which.
    pub fn remove_after_publication(
        &self,
        parent: BorrowedFd<'_>,
        request: Retirement,
        publication: Publication,
        publish_entry: impl FnOnce() -> io::Result<()>,
        authorize: impl FnMut(Boundary, BorrowedFd<'_>, &OsStr) -> io::Result<()>,
    ) -> Result<Removal, RemovalError> {
        self.remove_with_publication(
            parent,
            request,
            Some(publication),
            publish_entry,
            authorize,
        )
    }

    fn remove_with_publication(
        &self,
        parent: BorrowedFd<'_>,
        request: Retirement,
        publication: Option<Publication>,
        publish_entry: impl FnOnce() -> io::Result<()>,
        mut authorize: impl FnMut(Boundary, BorrowedFd<'_>, &OsStr) -> io::Result<()>,
    ) -> Result<Removal, RemovalError> {
        self.require_owner()
            .map_err(|error| RemovalError {
                removed: false,
                error,
            })?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let capture = OsString::from(format!("{id}.entry"));
        let record = OsString::from(format!("{id}.intent"));
        let pending = OsString::from(format!("pending-{id}"));
        let before = publication
            .as_ref()
            .map_or(request.expected, |publication| publication.source);
        let intent = Intent {
            root: directory_state(self.root.as_fd())
                .map_err(|error| RemovalError {
                    removed: false,
                    error,
                })?
                .0,
            parents: request.parents,
            name: request.name,
            expected: Some(request.expected),
            kind: publication.map_or(RecordKind::Retirement, RecordKind::Replacement),
        };
        let mut captured = false;
        let mut removed = false;
        let expected = request.expected;
        let result = (|| {
            let checked = intent.parent(self.root.as_fd(), &self.mount)?;
            if directory_state(checked.as_fd())? != directory_state(parent)? {
                return Err(invalid("source parent identity or mount changed"));
            }
            match retry(|| fs::statat(parent, &intent.name, AtFlags::SYMLINK_NOFOLLOW)) {
                Ok(stat) if entry_identity(&stat) != before => return Ok(Removal::Changed),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    return Ok(Removal::AlreadyAbsent);
                }
                Err(error) => return Err(error),
            }
            publish(
                self.directory.as_fd(),
                &pending,
                &record,
                &intent.encode()?,
            )?;
            authorize(Boundary::IntentPublished, parent, &intent.name)?;
            if matches!(&intent.kind, RecordKind::Replacement(_)) {
                if entry_identity(&retry(|| {
                    fs::statat(parent, &intent.name, AtFlags::SYMLINK_NOFOLLOW)
                })?) != before
                {
                    return Err(invalid("replacement source changed before publication"));
                }
                publish_entry()?;
                authorize(Boundary::Published, parent, &intent.name)?;
            }
            authorize(Boundary::BeforeCapture, parent, &intent.name)?;
            let checked = intent.parent(self.root.as_fd(), &self.mount)?;
            if directory_state(checked.as_fd())? != directory_state(parent)? {
                return Err(invalid("source parent identity or mount changed before capture"));
            }
            fs::renameat_with(
                parent,
                &intent.name,
                &self.directory,
                &capture,
                fs::RenameFlags::NOREPLACE,
            )?;
            captured = true;
            authorize(Boundary::Captured, self.directory.as_fd(), &capture)?;
            sync(parent)?;
            authorize(
                Boundary::CaptureParentSynced,
                self.directory.as_fd(),
                &capture,
            )?;
            sync(self.directory.as_fd())?;
            authorize(
                Boundary::CaptureDirectorySynced,
                self.directory.as_fd(),
                &capture,
            )?;
            if entry_identity(&retry(|| {
                fs::statat(self.directory.as_fd(), &capture, AtFlags::SYMLINK_NOFOLLOW)
            })?) != expected
            {
                let checked = intent.parent(self.root.as_fd(), &self.mount)?;
                self.restore(checked.as_fd(), &intent.name, &capture, &record)?;
                captured = false;
                return Ok(Removal::Changed);
            }
            authorize(Boundary::BeforeUnlink, self.directory.as_fd(), &capture)?;
            let checked = intent.parent(self.root.as_fd(), &self.mount)?;
            if directory_state(checked.as_fd())? != directory_state(parent)? {
                return Err(invalid("source parent identity or mount changed before removal"));
            }
            if entry_identity(&retry(|| {
                fs::statat(self.directory.as_fd(), &capture, AtFlags::SYMLINK_NOFOLLOW)
            })?) != expected
            {
                return Err(invalid("captured object changed before removal"));
            }
            fs::unlinkat(
                &self.directory,
                &capture,
                if expected.kind == FileKind::Directory {
                    AtFlags::REMOVEDIR
                } else {
                    AtFlags::empty()
                },
            )?;
            removed = true;
            authorize(Boundary::Unlinked, self.directory.as_fd(), &capture)?;
            sync(self.directory.as_fd())?;
            authorize(
                Boundary::RemovalDirectorySynced,
                self.directory.as_fd(),
                &capture,
            )?;
            authorize(Boundary::BeforeParentSync, parent, &intent.name)?;
            sync(parent)?;
            authorize(Boundary::ParentSynced, parent, &intent.name)?;
            fs::unlinkat(&self.directory, &record, AtFlags::empty())?;
            authorize(Boundary::IntentRemoved, parent, &intent.name)?;
            sync(self.directory.as_fd())?;
            authorize(Boundary::IntentRemovalSynced, parent, &intent.name)?;
            Ok(Removal::Removed)
        })();
        match result {
            Ok(result) => Ok(result),
            Err(error) => {
                let error = if error.raw_os_error() == Some(Errno::NOTEMPTY.raw_os_error()) {
                    io::Error::new(
                        error.kind(),
                        format!("directory gained unindexed children: {error}"),
                    )
                } else {
                    error
                };
                let error = if captured && !removed {
                    match intent
                        .parent(self.root.as_fd(), &self.mount)
                        .and_then(|checked| {
                            self.restore(checked.as_fd(), &intent.name, &capture, &record)?;
                            authorize(Boundary::Restored, checked.as_fd(), &intent.name)
                                .map_err(|verification| {
                                    io::Error::new(
                                        verification.kind(),
                                        format!(
                                            "source restored; restoration verification failed: {verification}"
                                        ),
                                    )
                                })
                        }) {
                        Ok(()) => error,
                        Err(restoration) => io::Error::new(
                            error.kind(),
                            format!("{error}; restoration failed: {restoration}"),
                        ),
                    }
                } else if !captured
                    && !removed
                    && (!matches!(&intent.kind, RecordKind::Replacement(_))
                        || retry(|| {
                            fs::statat(parent, &intent.name, AtFlags::SYMLINK_NOFOLLOW)
                        })
                        .ok()
                        .map(|stat| entry_identity(&stat))
                            == Some(before))
                    && retry(|| {
                        fs::statat(self.directory.as_fd(), &record, AtFlags::SYMLINK_NOFOLLOW)
                    })
                    .is_ok()
                {
                    match self.clear_record(&record) {
                        Ok(()) => error,
                        Err(cleanup) => io::Error::new(
                            error.kind(),
                            format!("{error}; intent cleanup failed: {cleanup}"),
                        ),
                    }
                } else {
                    error
                };
                let record_exists = retry(|| {
                    fs::statat(self.directory.as_fd(), &record, AtFlags::SYMLINK_NOFOLLOW)
                })
                .is_ok();
                let pending_exists = retry(|| {
                    fs::statat(self.directory.as_fd(), &pending, AtFlags::SYMLINK_NOFOLLOW)
                })
                .is_ok();
                let error = if record_exists || pending_exists {
                    let location = if retry(|| {
                        fs::statat(self.directory.as_fd(), &capture, AtFlags::SYMLINK_NOFOLLOW)
                    })
                    .is_ok()
                    {
                        &capture
                    } else if record_exists {
                        &record
                    } else {
                        &pending
                    };
                    retained(&self.name, Some(location), error)
                } else {
                    error
                };
                Err(RemovalError { removed, error })
            }
        }
    }

    /// Retires entries that share one parent directory and ancestry.
    ///
    /// Journal records and namespace synchronization are grouped while each
    /// entry keeps its own intent record, so recovery restores every capture
    /// that was not yet unlinked. `authorize` observes
    /// [`Boundary::IntentPublished`], [`Boundary::BeforeCapture`] and
    /// [`Boundary::BeforeUnlink`]; an error there restores every capture.
    /// One outcome is returned per request, in request order.
    pub fn remove_batch(
        &self,
        parent: BorrowedFd<'_>,
        requests: Vec<Retirement>,
        mut authorize: impl FnMut(Boundary) -> io::Result<()>,
    ) -> Vec<Result<Removal, RemovalError>> {
        let mut outcomes: Vec<Option<Result<Removal, RemovalError>>> =
            (0..requests.len()).map(|_| None).collect();
        if requests.is_empty() {
            return Vec::new();
        }
        if let Err(error) = self.require_owner() {
            fill_unsolved(&mut outcomes, &error);
            return batch_unfinished_outcomes(outcomes);
        }
        if requests
            .iter()
            .any(|request| request.parents != requests[0].parents)
        {
            fill_unsolved(
                &mut outcomes,
                &invalid("batch entries must share one directory ancestry"),
            );
            return batch_unfinished_outcomes(outcomes);
        }
        let (root_identity, root_mount) = match directory_state(self.root.as_fd()) {
            Ok(state) => state,
            Err(error) => {
                fill_unsolved(&mut outcomes, &error);
                return batch_unfinished_outcomes(outcomes);
            }
        };
        if root_mount != self.mount {
            fill_unsolved(&mut outcomes, &invalid("recovery root mount changed"));
            return batch_unfinished_outcomes(outcomes);
        }
        if let Err(error) = self.validate_batch_parent(parent, &requests[0].parents) {
            fill_unsolved(&mut outcomes, &error);
            return batch_unfinished_outcomes(outcomes);
        }

        let mut prepared: Vec<BatchEntry> = Vec::new();
        for (index, request) in requests.into_iter().enumerate() {
            let expected = request.expected;
            match retry(|| fs::statat(parent, &request.name, AtFlags::SYMLINK_NOFOLLOW)) {
                Ok(stat) if entry_identity(&stat) == expected => {}
                Ok(_) => {
                    outcomes[index] = Some(Ok(Removal::Changed));
                    continue;
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    outcomes[index] = Some(Ok(Removal::AlreadyAbsent));
                    continue;
                }
                Err(error) => {
                    outcomes[index] = Some(Err(batch_failure(&error)));
                    continue;
                }
            }
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            let capture = OsString::from(format!("{id}.entry"));
            let record = OsString::from(format!("{id}.intent"));
            let pending = OsString::from(format!("pending-{id}"));
            let intent = Intent {
                root: root_identity,
                parents: request.parents,
                name: request.name,
                expected: Some(expected),
                kind: RecordKind::Retirement,
            };
            let written = intent.encode().and_then(|bytes| {
                let file = write_pending(self.directory.as_fd(), &pending, &bytes)?;
                file.sync_all()
            });
            match written {
                Ok(()) => prepared.push(BatchEntry {
                    index,
                    intent,
                    capture,
                    record,
                    pending,
                    expected,
                    published: false,
                    captured: false,
                    unlinked: false,
                }),
                Err(error) => {
                    let _ = fs::unlinkat(self.directory.as_fd(), &pending, AtFlags::empty());
                    outcomes[index] = Some(Err(batch_failure(&error)));
                }
            }
        }
        if prepared.is_empty() {
            return batch_unfinished_outcomes(outcomes);
        }

        for entry in &mut prepared {
            match fs::renameat_with(
                self.directory.as_fd(),
                &entry.pending,
                self.directory.as_fd(),
                &entry.record,
                fs::RenameFlags::NOREPLACE,
            ) {
                Ok(()) => entry.published = true,
                Err(error) => {
                    if retry(|| {
                        fs::statat(self.directory.as_fd(), &entry.record, AtFlags::SYMLINK_NOFOLLOW)
                    })
                    .is_ok()
                    {
                        entry.published = true;
                    } else {
                        let _ = fs::unlinkat(self.directory.as_fd(), &entry.pending, AtFlags::empty());
                        outcomes[entry.index] = Some(Err(batch_failure(&error.into())));
                    }
                }
            }
        }
        if !prepared.iter().any(|entry| entry.published) {
            return batch_unfinished_outcomes(outcomes);
        }
        let abandoned = |error: io::Error, prepared: &[BatchEntry], outcomes: &mut [Option<Result<Removal, RemovalError>>]| {
            let cleanup = self.abandon_batch_entries(prepared);
            let error = append_cleanup(&error, cleanup.as_ref());
            for entry in prepared {
                if entry.published {
                    outcomes[entry.index] = Some(Err(batch_failure(&error)));
                }
            }
        };
        if let Err(error) = sync(self.directory.as_fd()) {
            abandoned(error, &prepared, &mut outcomes);
            return batch_unfinished_outcomes(outcomes);
        }
        if let Err(error) = authorize(Boundary::IntentPublished) {
            abandoned(error, &prepared, &mut outcomes);
            return batch_unfinished_outcomes(outcomes);
        }
        if let Err(error) = authorize(Boundary::BeforeCapture)
            .and_then(|()| self.validate_batch_parent(parent, &prepared[0].intent.parents))
        {
            abandoned(error, &prepared, &mut outcomes);
            return batch_unfinished_outcomes(outcomes);
        }

        for entry in &mut prepared {
            if !entry.published {
                continue;
            }
            match fs::renameat_with(
                parent,
                &entry.intent.name,
                self.directory.as_fd(),
                &entry.capture,
                fs::RenameFlags::NOREPLACE,
            ) {
                Ok(()) => entry.captured = true,
                Err(Errno::NOENT) => outcomes[entry.index] = Some(Ok(Removal::AlreadyAbsent)),
                Err(error) => {
                    if retry(|| {
                        fs::statat(self.directory.as_fd(), &entry.capture, AtFlags::SYMLINK_NOFOLLOW)
                    })
                    .is_ok()
                    {
                        entry.captured = true;
                    } else {
                        outcomes[entry.index] = Some(Err(batch_failure(&error.into())));
                    }
                }
            }
        }

        let mut captured = 0_usize;
        for entry in &prepared {
            if entry.captured {
                captured += 1;
                continue;
            }
            if entry.published {
                let _ = fs::unlinkat(self.directory.as_fd(), &entry.record, AtFlags::empty());
            }
            let _ = fs::unlinkat(self.directory.as_fd(), &entry.pending, AtFlags::empty());
        }
        if captured == 0 {
            let _ = sync(self.directory.as_fd());
            return batch_unfinished_outcomes(outcomes);
        }

        if let Err(error) = sync(parent).and_then(|()| sync(self.directory.as_fd())) {
            self.restore_captured_batch(parent, &mut prepared, &mut outcomes, &error);
            return batch_unfinished_outcomes(outcomes);
        }

        for entry in &mut prepared {
            if !entry.captured {
                continue;
            }
            let verified = retry(|| {
                fs::statat(self.directory.as_fd(), &entry.capture, AtFlags::SYMLINK_NOFOLLOW)
            })
            .map(|stat| entry_identity(&stat));
            let error = match verified {
                Ok(found) if found == entry.expected => continue,
                Ok(_) => invalid("captured object changed after it was moved"),
                Err(error) => error,
            };
            match self.restore(parent, &entry.intent.name, &entry.capture, &entry.record) {
                Ok(()) => {
                    entry.captured = false;
                    outcomes[entry.index] = Some(Ok(Removal::Changed));
                }
                Err(restoration) => {
                    self.recovery_required.store(true, Ordering::Relaxed);
                    outcomes[entry.index] =
                        Some(Err(batch_failure(&append_cleanup(&error, Some(&restoration)))));
                }
            }
        }

        if let Err(error) = authorize(Boundary::BeforeUnlink) {
            self.restore_captured_batch(parent, &mut prepared, &mut outcomes, &error);
            return batch_unfinished_outcomes(outcomes);
        }

        let mut unlinked = 0_usize;
        for entry in &mut prepared {
            if !entry.captured {
                continue;
            }
            let flags = if entry.expected.kind == FileKind::Directory {
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            };
            match fs::unlinkat(self.directory.as_fd(), &entry.capture, flags) {
                Ok(()) | Err(Errno::NOENT) => {
                    entry.unlinked = true;
                    unlinked += 1;
                }
                Err(error) => {
                    let error = io::Error::from(error);
                    match self.restore(parent, &entry.intent.name, &entry.capture, &entry.record) {
                        Ok(()) => entry.captured = false,
                        Err(restoration) => {
                            self.recovery_required.store(true, Ordering::Relaxed);
                            outcomes[entry.index] = Some(Err(batch_failure(&append_cleanup(
                                &error,
                                Some(&restoration),
                            ))));
                            continue;
                        }
                    }
                    outcomes[entry.index] = Some(Err(batch_failure(&error)));
                }
            }
        }
        if unlinked == 0 {
            return batch_unfinished_outcomes(outcomes);
        }

        if let Err(error) = sync(self.directory.as_fd()).and_then(|()| sync(parent)) {
            let error = io::Error::new(
                error.kind(),
                format!("entry removed; synchronization failed: {error}"),
            );
            for entry in &prepared {
                if entry.unlinked {
                    outcomes[entry.index] = Some(Err(RemovalError {
                        removed: true,
                        error: io::Error::new(error.kind(), error.to_string()),
                    }));
                }
            }
            self.recovery_required.store(true, Ordering::Relaxed);
            return batch_unfinished_outcomes(outcomes);
        }

        for entry in &prepared {
            if !entry.unlinked {
                continue;
            }
            match fs::unlinkat(self.directory.as_fd(), &entry.record, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => {}
                Err(error) => {
                    outcomes[entry.index] = Some(Err(RemovalError {
                        removed: true,
                        error: error.into(),
                    }));
                }
            }
        }
        if let Err(error) = sync(self.directory.as_fd()) {
            let error = io::Error::new(
                error.kind(),
                format!("entry removed; synchronization failed: {error}"),
            );
            for entry in &prepared {
                if entry.unlinked && outcomes[entry.index].is_none() {
                    outcomes[entry.index] = Some(Err(RemovalError {
                        removed: true,
                        error: io::Error::new(error.kind(), error.to_string()),
                    }));
                }
            }
        }
        for entry in &prepared {
            if entry.unlinked && outcomes[entry.index].is_none() {
                outcomes[entry.index] = Some(Ok(Removal::Removed));
            }
        }
        batch_unfinished_outcomes(outcomes)
    }

    /// Whether a failed batch left captures the journal could not restore, so
    /// further work in this root must stop until recovery runs.
    pub fn recovery_required(&self) -> bool {
        self.recovery_required.load(Ordering::Relaxed)
    }

    fn validate_batch_parent(&self, parent: BorrowedFd<'_>, parents: &[Ancestor]) -> io::Result<()> {
        let checked = parent_of(self.root.as_fd(), parents, &self.mount)?;
        if directory_state(checked.as_fd())? != directory_state(parent)? {
            return Err(invalid("source parent identity or mount changed"));
        }
        Ok(())
    }

    fn restore_captured_batch(
        &self,
        parent: BorrowedFd<'_>,
        prepared: &mut [BatchEntry],
        outcomes: &mut [Option<Result<Removal, RemovalError>>],
        error: &io::Error,
    ) {
        let mut cleanup_error = None;
        for entry in prepared {
            if !entry.captured {
                continue;
            }
            match self.restore(parent, &entry.intent.name, &entry.capture, &entry.record) {
                Ok(()) => entry.captured = false,
                Err(restoration) => {
                    cleanup_error.get_or_insert(restoration);
                    self.recovery_required.store(true, Ordering::Relaxed);
                }
            }
            outcomes[entry.index] =
                Some(Err(batch_failure(&append_cleanup(error, cleanup_error.as_ref()))));
        }
    }

    fn abandon_batch_entries(&self, entries: &[BatchEntry]) -> Option<io::Error> {
        let mut trouble = None;
        for entry in entries {
            let _ = fs::unlinkat(self.directory.as_fd(), &entry.pending, AtFlags::empty());
            if entry.published
                && let Err(error) =
                    fs::unlinkat(self.directory.as_fd(), &entry.record, AtFlags::empty())
                && error != Errno::NOENT
            {
                trouble.get_or_insert(error.into());
            }
        }
        if let Err(error) = sync(self.directory.as_fd()) {
            trouble.get_or_insert(error);
        }
        if trouble.is_some() {
            self.recovery_required.store(true, Ordering::Relaxed);
        }
        trouble
    }

    fn restore(
        &self,
        parent: BorrowedFd<'_>,
        name: &OsStr,
        capture: &OsStr,
        record: &OsStr,
    ) -> io::Result<()> {
        fs::renameat_with(
            &self.directory,
            capture,
            parent,
            name,
            fs::RenameFlags::NOREPLACE,
        )?;
        sync(parent)?;
        sync(self.directory.as_fd())?;
        self.clear_record(record)
    }

    fn clear_record(&self, record: &OsStr) -> io::Result<()> {
        fs::unlinkat(&self.directory, record, AtFlags::empty())?;
        sync(self.directory.as_fd())
    }

    /// Removes the session directory when no unresolved record remains.
    pub fn finish(&self) -> io::Result<()> {
        self.require_owner()?;
        let occupied = read_names(self.directory.as_fd())?
            .iter()
            .any(|name| name != "header");
        if occupied {
            return Err(retained(
                &self.name,
                None,
                invalid("unresolved journal entries require recovery"),
            ));
        }
        fs::unlinkat(&self.directory, c"header", AtFlags::empty())?;
        sync(self.directory.as_fd())?;
        fs::unlinkat(&self.root, &self.name, AtFlags::REMOVEDIR)?;
        sync(self.root.as_fd())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(path: &std::path::Path) -> OwnedFd {
        fs::open(path, DIRECTORY_FLAGS, Mode::empty()).unwrap()
    }

    fn interrupted_creation(root: BorrowedFd<'_>) -> (OwnedFd, OsString) {
        let name = create_session_directory(root, random_bytes).unwrap();
        (fs::openat(root, &name, DIRECTORY_FLAGS, Mode::empty()).unwrap(), name)
    }

    fn interrupted_finish(root: BorrowedFd<'_>) -> (OwnedFd, OsString) {
        let session = Session::start(root).unwrap();
        fs::unlinkat(&session.directory, c"header", AtFlags::empty()).unwrap();
        (session.directory, session.name)
    }

    #[test]
    fn a_session_interrupted_around_its_header_does_not_block_the_next() {
        let pending = OsStr::new("pending-header");
        for (interrupted, header) in [
            (interrupted_creation as fn(BorrowedFd<'_>) -> (OwnedFd, OsString), None),
            (interrupted_creation, Some(&b""[..])),
            (interrupted_creation, Some(&MAGIC[..4])),
            (interrupted_finish, None),
        ] {
            let base = tempfile::tempdir().unwrap();
            let root = directory(base.path());
            let (session, name) = interrupted(root.as_fd());
            if let Some(header) = header {
                write_pending(session.as_fd(), pending, header).unwrap();
            }
            let next = Session::start(root.as_fd()).unwrap();
            assert!(!base.path().join(name).exists());
            next.finish().unwrap();
            assert!(read_names(root.as_fd()).unwrap().is_empty());
        }
    }

    #[test]
    fn a_session_without_a_header_that_holds_an_entry_is_refused() {
        let base = tempfile::tempdir().unwrap();
        let root = directory(base.path());
        let (session, name) = interrupted_creation(root.as_fd());
        write_pending(session.as_fd(), OsStr::new("pending-header"), b"").unwrap();
        write_pending(session.as_fd(), OsStr::new("0.entry"), b"kept").unwrap();
        let error = Session::start(root.as_fd()).unwrap_err().to_string();
        assert!(error.contains("ambiguous quarantine directory"), "{error}");
        let mut names = read_names(session.as_fd()).unwrap();
        names.sort();
        assert_eq!(names, ["0.entry", "pending-header"]);
        assert_eq!(std::fs::read(base.path().join(name).join("0.entry")).unwrap(), b"kept");
    }
}
