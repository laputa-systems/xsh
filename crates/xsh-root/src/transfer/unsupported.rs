use std::ffi::OsStr;
use std::io;
use std::os::fd::BorrowedFd;
use std::path::Path;

use rustix::fs::{self, AtFlags, FileType};

use super::{
    Boundary, Cancellation, CopyStats, DryRunEntry, EngineOptions, EntryIdentity, MergeRequest, Metadata,
    MetadataTarget, MountIdentity, Observation, PathError, PolicyOptions, PolicyRequest, Preflight,
    Preservation, PublishRequest, Removal, RemovalError, Retirement, SyncProgress, SyncRequest, Timestamp,
    TreeTransfer,
};

/// The removal journal, which no host other than Linux can open.
pub enum Session {}

impl Session {
    /// Always returns [`io::ErrorKind::Unsupported`].
    pub fn start(_root: BorrowedFd<'_>) -> io::Result<Self> {
        Err(unsupported())
    }

    /// Never called, because no session exists.
    pub fn remove(
        &self,
        _parent: BorrowedFd<'_>,
        _request: Retirement,
        _authorize: impl FnMut(Boundary, BorrowedFd<'_>, &OsStr) -> io::Result<()>,
    ) -> Result<Removal, RemovalError> {
        match *self {}
    }

    /// Never called, because no session exists.
    pub fn remove_batch(
        &self,
        _parent: BorrowedFd<'_>,
        _requests: Vec<Retirement>,
        _authorize: impl FnMut(Boundary) -> io::Result<()>,
    ) -> Vec<Result<Removal, RemovalError>> {
        match *self {}
    }

    /// Never called, because no session exists.
    pub fn recovery_required(&self) -> bool {
        match *self {}
    }

    /// Never called, because no session exists.
    pub fn finish(&self) -> io::Result<()> {
        match *self {}
    }
}

#[allow(clippy::cast_sign_loss, reason = "the cast matches std's MetadataExt::dev")]
fn observation(stat: &fs::Stat) -> Observation {
    let timestamp = |seconds, nanoseconds| Timestamp { seconds, nanoseconds: nanoseconds as u32 };
    Observation {
        identity: EntryIdentity {
            device: stat.st_dev as u64,
            inode: stat.st_ino,
            kind: crate::mutate::file_kind(FileType::from_raw_mode(stat.st_mode)),
        },
        mode: u32::from(stat.st_mode & 0o7777),
        uid: stat.st_uid,
        gid: stat.st_gid,
        links: u64::from(stat.st_nlink),
        size: u64::try_from(stat.st_size).unwrap_or(0),
        atime: timestamp(stat.st_atime, stat.st_atime_nsec),
        mtime: timestamp(stat.st_mtime, stat.st_mtime_nsec),
        ctime: timestamp(stat.st_ctime, stat.st_ctime_nsec),
    }
}

fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "filesystem transfer requires Linux",
    )
}

pub(super) fn capture(_target: MetadataTarget<'_>) -> io::Result<Metadata> {
    Err(unsupported())
}

pub(super) fn apply(
    _target: MetadataTarget<'_>,
    _metadata: &Metadata,
    _preservation: Preservation,
) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn apply_final(_target: MetadataTarget<'_>, _metadata: &Metadata) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn copy_data(
    _source: BorrowedFd<'_>,
    _destination: BorrowedFd<'_>,
    _length: u64,
    _scratch: &mut [u8],
    _cancellation: &Cancellation,
) -> io::Result<CopyStats> {
    Err(unsupported())
}

pub(super) fn transfer_tree(_request: TreeTransfer<'_>) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn apply_deferred_flags(
    _parent: BorrowedFd<'_>,
    _name: &OsStr,
    _deferred: &[super::DeferredFlags],
    _durable: bool,
) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn observe(parent: BorrowedFd<'_>, name: &OsStr) -> io::Result<Observation> {
    Ok(observation(&fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?))
}

pub(super) fn observe_fd(fd: BorrowedFd<'_>) -> io::Result<Observation> {
    Ok(observation(&fs::fstat(fd)?))
}

pub(super) fn mount_identity(fd: BorrowedFd<'_>) -> io::Result<MountIdentity> {
    let device = observe_fd(fd)?.identity.device;
    Ok(MountIdentity { device, mount_id: device })
}

pub(super) fn worker_count(_options: &EngineOptions) -> io::Result<usize> {
    Err(unsupported())
}

pub(super) fn preflight(
    _cwd: BorrowedFd<'_>,
    _request: &PolicyRequest<'_>,
) -> Result<Preflight, PathError> {
    Err(PathError::new(Path::new(""), unsupported()))
}

pub(super) fn publish(
    _request: PublishRequest<'_>,
    _authorize: impl FnMut(Boundary) -> io::Result<()>,
) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn merge(_request: MergeRequest<'_>) -> io::Result<()> {
    Err(unsupported())
}

pub(super) fn sync(_request: SyncRequest<'_>) -> io::Result<SyncProgress> {
    Err(unsupported())
}

pub(super) fn dry_run(
    _source_parent: BorrowedFd<'_>,
    _source_name: &OsStr,
    _destination_parent: BorrowedFd<'_>,
    _destination_name: &OsStr,
    _options: &PolicyOptions,
    _engine: &EngineOptions,
    _cancellation: &Cancellation,
    _plan: &mut Vec<DryRunEntry>,
) -> io::Result<()> {
    Err(unsupported())
}
