//! Explicitly pinned native executable bytes, with no build or launch API.
//!
//! This cache is not an enrollment authority. The caller must already hold an
//! independently approved expectation, including the complete source closure
//! and actual builder/package/executable identities. Never construct it from
//! an untrusted cache object or use a successful lookup to authorize execution.
//! The root is a caller-established trusted, owner-private directory; this
//! module does not establish trust in its ambient ancestry or guard against a
//! compromised owner. Returned bytes are an owned verified snapshot, not an
//! executable path or a pathname/FD with an immutability claim.

use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use xsh_root::{OpenOptions, RenameMode, Root, RootedFile, RootedFileStamp};

const MAX_EXECUTABLE_BYTES: usize = 256 * 1024 * 1024;
const FILE_MODE: u32 = 0o400;
const ROOT_MODE: u32 = 0o700;

pub type Sha = [u8; 32];

/// Inputs from the caller's independent build/enrollment record, not from the
/// cached bytes. Linux x86_64 verification kits are the only scoped format.
/// The package and closure digests must identify the complete independently
/// verified members and same-load closure, not merely the entry script.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpectedExecutableBytes {
    pub runtime_revision: [u8; 20],
    pub runtime_sha256: Sha,
    pub kit_archive_sha256: Sha,
    pub kit_manifest_sha256: Sha,
    pub kit_envelope_sha256: Sha,
    pub kit_translator_sha256: Sha,
    pub package_sha256: Sha,
    pub closure_sha256: Sha,
    pub executable_sha256: Sha,
    pub executable_size: u64,
}

impl ExpectedExecutableBytes {
    fn size(&self) -> io::Result<usize> {
        usize::try_from(self.executable_size)
            .ok()
            .filter(|size| *size > 0 && *size <= MAX_EXECUTABLE_BYTES)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "native executable size outside cache bounds"))
    }

    // Fixed-width components, domain-separated from other cache namespaces.
    // This is a local lookup key, not a serialized enrollment certificate.
    fn name(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"xsh-native-executable-cache-v1\0linux-x86_64-verification\0");
        hash.update(self.runtime_revision);
        for digest in [
            self.runtime_sha256, self.kit_archive_sha256, self.kit_manifest_sha256,
            self.kit_envelope_sha256, self.kit_translator_sha256, self.package_sha256,
            self.closure_sha256, self.executable_sha256,
        ] {
            hash.update(digest);
        }
        hash.update(self.executable_size.to_be_bytes());
        let mut name = String::from("native-");
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let digest: Sha = hash.finalize().into();
        for byte in digest {
            name.push(HEX[(byte >> 4) as usize] as char);
            name.push(HEX[(byte & 15) as usize] as char);
        }
        name
    }

    fn verify(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() != self.size()? {
            return Err(invalid("native executable size differs from independent expectation"));
        }
        let digest: Sha = Sha256::digest(bytes).into();
        if digest != self.executable_sha256 {
            return Err(invalid("native executable bytes differ from independent expectation"));
        }
        Ok(())
    }
}

/// An owned byte snapshot validated against the supplied independent expected
/// digest. No executable capability or launch API is exposed.
pub struct VerifiedExecutableBytes {
    bytes: Vec<u8>,
}

impl VerifiedExecutableBytes {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn private_root(root: &Root) -> io::Result<RootedFile> {
    let dir = root.open_readable_dir_handle(".")?;
    let meta = dir.stamp()?;
    if rustix::process::getuid() != rustix::process::geteuid()
        || !meta.is_dir || meta.uid != rustix::process::geteuid().as_raw()
        || meta.mode & 0o7777 != ROOT_MODE
    {
        return Err(invalid("native executable cache root is not owner-private"));
    }
    Ok(dir)
}

fn file_matches(meta: &RootedFileStamp, root: &RootedFileStamp, size: usize) -> bool {
    meta.is_file && meta.uid == root.uid && meta.device == root.device
        && meta.link_count == 1 && meta.mode & 0o7777 == FILE_MODE
        && meta.size == size as u64
}

fn same_stamp(before: &RootedFileStamp, after: &RootedFileStamp) -> bool {
    before.inode == after.inode
        && before.modified == after.modified
        && before.changed == after.changed
}

fn read_verified(
    root: &Root, dir: &RootedFile, name: &str, expected: &ExpectedExecutableBytes,
) -> io::Result<Option<VerifiedExecutableBytes>> {
    let size = expected.size()?;
    let mut file = match root.open_handle(name, OpenOptions::new().read(true).no_symlinks(true).non_blocking(true)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let dir_meta = dir.stamp()?;
    let before = file.stamp()?;
    if !file_matches(&before, &dir_meta, size) {
        return Err(invalid("native executable cache member metadata differs"));
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(|_| io::Error::other("native executable snapshot allocation failed"))?;
    bytes.resize(size, 0);
    file.read_exact(&mut bytes)?;
    let mut extra = [0; 1];
    if file.read(&mut extra)? != 0 {
        return Err(invalid("native executable cache member exceeds expected size"));
    }
    let after = file.stamp()?;
    if !file_matches(&after, &dir_meta, size) || !same_stamp(&before, &after) {
        return Err(invalid("native executable cache member changed while reading"));
    }
    expected.verify(&bytes)?;
    Ok(Some(VerifiedExecutableBytes { bytes }))
}

/// Read-only, fail-closed lookup. Absence is distinct from invalid/corrupt
/// data. It never creates a directory, writes, repairs, builds or acquires.
pub fn lookup(root: &Root, expected: &ExpectedExecutableBytes) -> io::Result<Option<VerifiedExecutableBytes>> {
    let dir = private_root(root)?;
    read_verified(root, &dir, &expected.name(), expected)
}

/// Explicitly store bytes against an independently supplied expectation.
/// This is the byte-storage component of enrollment, not enrollment authority.
/// The committed object is non-executable storage. A concurrent exact winner
/// can be reused only after full verification; no corrupt object is replaced.
/// The caller, not the cache, owns authority and static executable eligibility.
pub fn store_verified(root: &Root, expected: &ExpectedExecutableBytes, bytes: &[u8]) -> io::Result<VerifiedExecutableBytes> {
    expected.verify(bytes)?;
    let directory = private_root(root)?;
    let name = expected.name();
    if let Some(winner) = read_verified(root, &directory, &name, expected)? {
        directory.sync_all()?;
        return Ok(winner);
    }
    let (staged, mut file) = create_stage(root)?;
    let mut staged_owned = true;
    let result = (|| {
        file.write_all(bytes)?;
        file.set_mode(FILE_MODE)?;
        file.sync_all()?;
        drop(file);
        if read_verified(root, &directory, &staged, expected)?.is_none() {
            return Err(invalid("native executable staging member disappeared"));
        }
        match root.rename(&staged, &name, RenameMode::NoReplace) {
            Ok(()) => {
                staged_owned = false;
                directory.sync_all()?;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                root.remove_file(&staged)?;
                staged_owned = false;
                // A concurrent publisher may not have synced the directory yet.
                directory.sync_all()?;
            }
            Err(error) => return Err(error),
        }
        read_verified(root, &directory, &name, expected)?
            .ok_or_else(|| invalid("native executable cache winner disappeared"))
    })();
    if result.is_err() && staged_owned {
        // Only our exclusively created temporary; never remove a winner.
        let _ = root.remove_file(&staged);
    }
    result
}

fn create_stage(root: &Root) -> io::Result<(String, RootedFile)> {
    for _ in 0..16 {
        let name = format!(".native-stage-{}-{:016x}", std::process::id(), fastrand::u64(..));
        match root.open_handle(&name, OpenOptions::new().write(true).create_new(true).no_symlinks(true).mode(0o600)) {
            Ok(file) => return Ok((name, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "native executable staging name collision"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt, symlink};

    // Deliberately inert fixture bytes: this cache layer does not build, load
    // or execute them. Eligibility belongs to the independent caller.
    const BYTES: &[u8] = b"fixture native object bytes";

    fn expected() -> ExpectedExecutableBytes {
        ExpectedExecutableBytes {
            runtime_revision: [1; 20], runtime_sha256: [2; 32], kit_archive_sha256: [3; 32],
            kit_manifest_sha256: [4; 32], kit_envelope_sha256: [5; 32], kit_translator_sha256: [6; 32],
            package_sha256: [7; 32], closure_sha256: [8; 32],
            executable_sha256: Sha256::digest(BYTES).into(), executable_size: BYTES.len() as u64,
        }
    }

    fn fixture() -> (tempfile::TempDir, Root) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), Permissions::from_mode(ROOT_MODE)).unwrap();
        let root = Root::open(dir.path()).unwrap();
        (dir, root)
    }

    #[test]
    fn verified_snapshot_and_exact_duplicate() {
        let (dir, root) = fixture();
        let expected = expected();
        assert!(lookup(&root, &expected).unwrap().is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert_eq!(store_verified(&root, &expected, BYTES).unwrap().as_bytes(), BYTES);
        let path = dir.path().join(expected.name());
        let inode = std::fs::metadata(&path).unwrap().ino();
        assert_eq!(store_verified(&root, &expected, BYTES).unwrap().as_bytes(), BYTES);
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(lookup(&root, &expected).unwrap().unwrap().as_bytes(), BYTES);

        // The rooted handle must continue to refer to the original inode
        // even if a different file is installed under the old name.
        let mut held = root.open_handle(expected.name(), OpenOptions::new().read(true).no_symlinks(true)).unwrap();
        assert_eq!(held.stamp().unwrap().inode, inode);
        root.rename(expected.name(), "held", RenameMode::NoReplace).unwrap();
        std::fs::write(&path, b"replacement").unwrap();
        assert_eq!(held.stamp().unwrap().inode, inode);
        assert_eq!(held.stamp().unwrap().size, BYTES.len() as u64);
        let mut original = Vec::new();
        held.read_to_end(&mut original).unwrap();
        assert_eq!(original.as_slice(), BYTES);
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
    }

    #[test]
    fn stale_identity_and_invalid_enrollment_do_not_write() {
        let (dir, root) = fixture();
        let expected = expected();
        assert!(store_verified(&root, &expected, b"wrong").is_err());
        let mut wrong_size = expected.clone();
        wrong_size.executable_size -= 1;
        assert!(store_verified(&root, &wrong_size, BYTES).is_err());
        wrong_size.executable_size += 2;
        assert!(store_verified(&root, &wrong_size, BYTES).is_err());
        wrong_size.executable_size = MAX_EXECUTABLE_BYTES as u64 + 1;
        assert!(lookup(&root, &wrong_size).is_err());
        assert!(store_verified(&root, &wrong_size, BYTES).is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        store_verified(&root, &expected, BYTES).unwrap();
        let mut stale = expected.clone();
        stale.runtime_revision = [9; 20];
        assert!(lookup(&root, &stale).unwrap().is_none());
        stale = expected.clone();
        stale.runtime_sha256 = [9; 32];
        assert!(lookup(&root, &stale).unwrap().is_none());
        stale = expected.clone();
        stale.closure_sha256 = [9; 32];
        assert!(lookup(&root, &stale).unwrap().is_none());
        stale = expected.clone();
        stale.kit_translator_sha256 = [9; 32];
        assert!(lookup(&root, &stale).unwrap().is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn same_size_corrupt_winner_refused_without_repair() {
        let (dir, root) = fixture();
        let expected = expected();
        let snapshot = store_verified(&root, &expected, BYTES).unwrap();
        let path = dir.path().join(expected.name());
        let mut changed = BYTES.to_vec();
        changed[0] ^= 1;
        std::fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        std::fs::write(&path, &changed).unwrap();
        std::fs::set_permissions(&path, Permissions::from_mode(FILE_MODE)).unwrap();
        assert!(lookup(&root, &expected).is_err());
        assert!(store_verified(&root, &expected, BYTES).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), changed);
        assert_eq!(snapshot.as_bytes(), BYTES);
        let mut long = BYTES.to_vec();
        long.push(0);
        for wrong in [&BYTES[..BYTES.len() - 1], long.as_slice()] {
            std::fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
            std::fs::write(&path, wrong).unwrap();
            std::fs::set_permissions(&path, Permissions::from_mode(FILE_MODE)).unwrap();
            assert!(lookup(&root, &expected).is_err());
            assert!(store_verified(&root, &expected, BYTES).is_err());
            assert_eq!(std::fs::read(&path).unwrap().as_slice(), wrong);
        }
    }

    #[test]
    fn links_and_unsafe_mode_refused() {
        let (dir, root) = fixture();
        let expected = expected();
        let path = dir.path().join(expected.name());
        let other = dir.path().join("other");
        std::fs::write(&other, BYTES).unwrap();
        std::fs::set_permissions(&other, Permissions::from_mode(FILE_MODE)).unwrap();
        symlink("other", &path).unwrap();
        assert!(lookup(&root, &expected).is_err());
        assert!(store_verified(&root, &expected, BYTES).is_err());
        std::fs::remove_file(&path).unwrap();
        std::fs::hard_link(&other, &path).unwrap();
        assert!(lookup(&root, &expected).is_err());
        std::fs::remove_file(&other).unwrap();
        std::fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        assert!(lookup(&root, &expected).is_err());
        std::fs::remove_file(&path).unwrap();
        // No writer is opened. The rooted reader must refuse this without
        // blocking; the owning test command has a bounded CI timeout.
        root.make_node(expected.name(), xsh_root::NodeKind::Fifo, FILE_MODE, 0, 0).unwrap();
        assert!(lookup(&root, &expected).is_err());
        assert!(store_verified(&root, &expected, BYTES).is_err());
        assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_fifo());
        std::fs::remove_file(&path).unwrap();
        std::fs::set_permissions(dir.path(), Permissions::from_mode(0o755)).unwrap();
        assert!(lookup(&root, &expected).is_err());
    }

    #[test]
    fn concurrent_identical_publish_has_one_verified_winner() {
        let (dir, root) = fixture();
        let expected = expected();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    barrier.wait();
                    assert_eq!(store_verified(&root, &expected, BYTES).unwrap().as_bytes(), BYTES);
                });
            }
        });
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(lookup(&root, &expected).unwrap().unwrap().as_bytes(), BYTES);
    }
}
