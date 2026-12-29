//! Holds, or waits for, one kind of file lock and reports the kernel's record
//! of it, for the `lslocks` tests.
//!
//! `lock-keeper hold METHOD PATH none|duplicate` creates PATH and locks it
//! through descriptor 17, which `duplicate` also copies to 18. `hold-bytes`
//! takes a directory and the file name in hex. Both hold the lock until a
//! `DONE` line or the end of input. `wait METHOD PATH OWNER_PID` blocks on a
//! lock that OWNER_PID holds, reports the blocked record, and exits once the
//! lock is granted.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustix::fs::FlockOperation;

use crate::keeper::{checked, json_string, reply};

const FIXTURE_FD: i32 = 17;
const DUPLICATE_FD: i32 = 18;

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Flock,
    Posix,
    Ofd,
    Lease,
}

#[derive(Clone, Copy, PartialEq)]
enum Access {
    Read,
    Write,
}

use Access::{Read, Write as Exclusive};

struct Method {
    name: &'static str,
    class: Class,
    /// Access, start and length of each lock; a zero length reaches the end of the file.
    ranges: &'static [(Access, i64, i64)],
    size: usize,
}

const fn method(
    name: &'static str,
    class: Class,
    ranges: &'static [(Access, i64, i64)],
    size: usize,
) -> Method {
    Method {
        name,
        class,
        ranges,
        size,
    }
}

const METHODS: [Method; 14] = [
    method("flock-sh", Class::Flock, &[(Read, 0, 0)], 0),
    method("flock-ex", Class::Flock, &[(Exclusive, 0, 0)], 0),
    method("posix-r-", Class::Posix, &[(Read, 0, 1)], 1),
    method("posix--w", Class::Posix, &[(Exclusive, 0, 1)], 1),
    method("posix-rw", Class::Posix, &[(Read, 0, 1), (Exclusive, 2, 1)], 3),
    method("posix-size", Class::Posix, &[(Read, 0, 1)], 1536),
    method("posix-eof-r", Class::Posix, &[(Read, 2, 0)], 3),
    method("posix-eof-w", Class::Posix, &[(Exclusive, 2, 0)], 3),
    method("ofd-r-", Class::Ofd, &[(Read, 0, 1)], 1),
    method("ofd--w", Class::Ofd, &[(Exclusive, 0, 1)], 1),
    method("ofd-rw", Class::Ofd, &[(Read, 0, 1), (Exclusive, 2, 1)], 3),
    method("ofd-eof-r", Class::Ofd, &[(Read, 2, 0)], 3),
    method("ofd-eof-w", Class::Ofd, &[(Exclusive, 2, 0)], 3),
    method("lease-w", Class::Lease, &[(Exclusive, 0, 0)], 0),
];

impl Method {
    fn named(name: &str) -> Result<&'static Self, String> {
        METHODS
            .iter()
            .find(|method| method.name == name)
            .ok_or_else(|| format!("unknown lock method: {name}"))
    }

    fn acquire(&self, file: &File, blocking: bool) -> Result<(), String> {
        for &(access, start, length) in self.ranges {
            match self.class {
                Class::Flock => {
                    let operation = match (access, blocking) {
                        (Read, true) => FlockOperation::LockShared,
                        (Read, false) => FlockOperation::NonBlockingLockShared,
                        (Exclusive, true) => FlockOperation::LockExclusive,
                        (Exclusive, false) => FlockOperation::NonBlockingLockExclusive,
                    };
                    rustix::fs::flock(file, operation).map_err(|error| format!("flock: {error}"))?;
                }
                Class::Posix if blocking => set_range(file, libc::F_SETLKW, access, start, length)?,
                Class::Posix => set_range(file, libc::F_SETLK, access, start, length)?,
                Class::Ofd if blocking => {
                    set_range(file, libc::F_OFD_SETLKW, access, start, length)?;
                }
                Class::Ofd => set_range(file, libc::F_OFD_SETLK, access, start, length)?,
                Class::Lease => {
                    // SAFETY: the file owns the descriptor and F_SETLEASE takes an integer.
                    let result = unsafe {
                        libc::fcntl(file.as_raw_fd(), libc::F_SETLEASE, lock_type(access))
                    };
                    checked(result, "F_SETLEASE")?;
                }
            }
        }
        Ok(())
    }

    /// Waits for the kernel's record of this lock. A blocked record counts only
    /// once the owner's record with the same ID is visible too.
    fn wait_for_record(
        &self,
        metadata: &Metadata,
        owner: Option<i32>,
        failure: impl Fn() -> Option<String>,
    ) -> Result<u64, String> {
        let holder = |pid: i32| if self.class == Class::Ofd { -1 } else { pid };
        let same_file = |record: &Record| {
            record.class == self.class
                && record.device == device(metadata)
                && record.inode == metadata.ino()
        };
        let pid = holder(std::process::id() as i32);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Some(message) = failure() {
                return Err(message);
            }
            let table = std::fs::read_to_string("/proc/locks")
                .map_err(|error| format!("/proc/locks: {error}"))?;
            let records: Vec<Record> = table.lines().filter_map(Record::parse).collect();
            let found = records
                .iter()
                .filter(|record| {
                    same_file(record)
                        && record.pid == pid
                        && record.access == self.ranges[0].0
                        && record.blocked == owner.is_some()
                })
                .min_by_key(|record| (record.start == "EOF", record.start));
            if let Some(found) = found {
                let owned = owner.is_none_or(|owner| {
                    records.iter().any(|record| {
                        same_file(record)
                            && record.id == found.id
                            && !record.blocked
                            && record.pid == holder(owner)
                    })
                });
                if owned {
                    return Ok(found.id);
                }
            }
            std::thread::yield_now();
        }
        Err(format!("lock record not visible for {}", self.name))
    }
}

fn lock_type(access: Access) -> i32 {
    match access {
        Read => libc::F_RDLCK,
        Exclusive => libc::F_WRLCK,
    }
}

fn set_range(
    file: &File,
    command: i32,
    access: Access,
    start: i64,
    length: i64,
) -> Result<(), String> {
    let request = libc::flock {
        l_type: lock_type(access) as libc::c_short,
        l_whence: libc::SEEK_SET as libc::c_short,
        l_start: start,
        l_len: length,
        l_pid: 0,
    };
    // SAFETY: the file owns the descriptor and the request outlives the call.
    checked(unsafe { libc::fcntl(file.as_raw_fd(), command, &request) }, "record lock").map(drop)
}

/// One line of `/proc/locks`.
struct Record<'a> {
    id: u64,
    blocked: bool,
    class: Class,
    access: Access,
    pid: i32,
    device: (u32, u32),
    inode: u64,
    start: &'a str,
}

impl<'a> Record<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let mut fields = line.split_ascii_whitespace().peekable();
        let id = fields.next()?.strip_suffix(':')?.parse().ok()?;
        let blocked = fields.next_if_eq(&"->").is_some();
        let class = match fields.next()? {
            "FLOCK" => Class::Flock,
            "POSIX" => Class::Posix,
            "OFDLCK" => Class::Ofd,
            "LEASE" => Class::Lease,
            _ => return None,
        };
        let access = match fields.nth(1)? {
            "READ" => Read,
            "WRITE" => Exclusive,
            _ => return None,
        };
        let pid = fields.next()?.parse().ok()?;
        let mut identity = fields.next()?.split(':');
        let major = u32::from_str_radix(identity.next()?, 16).ok()?;
        let minor = u32::from_str_radix(identity.next()?, 16).ok()?;
        let inode = identity.next()?.parse().ok()?;
        let start = fields.next()?;
        fields.next()?;
        Some(Self {
            id,
            blocked,
            class,
            access,
            pid,
            device: (major, minor),
            inode,
            start,
        })
    }
}

fn device(metadata: &Metadata) -> (u32, u32) {
    (rustix::fs::major(metadata.dev()), rustix::fs::minor(metadata.dev()))
}

/// Puts the file at descriptor 17, where the tests look for it.
fn at_fixture_fd(file: File) -> Result<File, String> {
    if file.as_raw_fd() == FIXTURE_FD {
        return Ok(file);
    }
    duplicate_to(&file, FIXTURE_FD)
}

fn duplicate_to(file: &File, target: i32) -> Result<File, String> {
    // SAFETY: this process opens only a few low descriptors, so the target is
    // free, and the returned file becomes its only owner.
    unsafe {
        checked(libc::dup2(file.as_raw_fd(), target), "dup2")?;
        Ok(File::from_raw_fd(target))
    }
}

struct Ready<'a> {
    method: &'a Method,
    /// The JSON member that names the file.
    path: String,
    duplicated: bool,
    metadata: &'a Metadata,
    lock_id: u64,
    owner: Option<i32>,
}

impl Ready<'_> {
    fn report(&self) -> Result<(), String> {
        let (major, minor) = device(self.metadata);
        let duplicates = if self.duplicated { DUPLICATE_FD.to_string() } else { String::new() };
        let owner = self.owner.map(|pid| format!(",\"owner_pid\":{pid}")).unwrap_or_default();
        reply(&format!(
            "{{\"method\":\"{}\",\"pid\":{},\"fd\":{FIXTURE_FD},\"duplicate_fds\":[{duplicates}],\
             \"device\":\"{major}:{minor}\",\"inode\":{},\"lock_id\":{},{}{owner}}}",
            self.method.name,
            std::process::id(),
            self.metadata.ino(),
            self.lock_id,
            self.path,
        ))
    }
}

fn hold(method: &Method, path: &Path, reported: String, duplicate: bool) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    file.write_all(&vec![b'z'; method.size])
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    let file = at_fixture_fd(file)?;
    let copy = if duplicate { Some(duplicate_to(&file, DUPLICATE_FD)?) } else { None };
    method.acquire(&file, false)?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    let lock_id = method.wait_for_record(&metadata, None, || None)?;
    Ready {
        method,
        path: reported,
        duplicated: copy.is_some(),
        metadata: &metadata,
        lock_id,
        owner: None,
    }
    .report()?;
    let mut release = String::new();
    io::stdin().read_line(&mut release).map_err(|error| error.to_string())?;
    if release != "DONE\n" && !release.is_empty() {
        return Err("keeper release must be DONE".to_string());
    }
    Ok(())
}

fn wait(method: &'static Method, path: &Path, owner: i32) -> Result<(), String> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|error| format!("open {}: {error}", path.display()))?;
    let file = Arc::new(at_fixture_fd(file)?);
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    let (sender, receiver) = std::sync::mpsc::channel();
    let waiting = Arc::clone(&file);
    std::thread::spawn(move || sender.send(method.acquire(&waiting, true)));
    let lock_id = method.wait_for_record(&metadata, Some(owner), || match receiver.try_recv() {
        Ok(Ok(())) => Some("the lock was granted before its blocked record was seen".to_string()),
        Ok(Err(message)) => Some(message),
        Err(_) => None,
    })?;
    Ready {
        method,
        path: path_member(path)?,
        duplicated: false,
        metadata: &metadata,
        lock_id,
        owner: Some(owner),
    }
    .report()?;
    receiver.recv().map_err(|error| error.to_string())?
}

fn path_member(path: &Path) -> Result<String, String> {
    let text = path.to_str().ok_or("the lock path is not UTF-8; use hold-bytes")?;
    Ok(format!("\"path\":{}", json_string(text)))
}

fn bytes_path(directory: &Path, name: &str) -> Result<PathBuf, String> {
    let name = name
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(|| "the file name is not hex".to_string())
        })
        .collect::<Result<Vec<u8>, String>>()?;
    if name.is_empty() || name.contains(&b'/') || name.contains(&0) {
        return Err("byte fixture name must be a nonempty basename".to_string());
    }
    Ok(directory.join(OsStr::from_bytes(&name)))
}

fn duplicated(option: &str) -> Option<bool> {
    match option {
        "none" => Some(false),
        "duplicate" => Some(true),
        _ => None,
    }
}

pub(crate) fn keeper(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    const USAGE: &str = "usage: lock-keeper hold METHOD PATH none|duplicate \
        | hold-bytes METHOD DIRECTORY HEX_NAME none|duplicate | wait METHOD PATH OWNER_PID";
    let args = args
        .map(|arg| arg.into_string().map_err(|_| "arguments must be UTF-8".to_string()))
        .collect::<Result<Vec<String>, String>>()?;
    let [mode, method, target, options @ ..] = args.as_slice() else {
        return Err(USAGE.to_string());
    };
    let method = Method::named(method)?;
    let target = std::path::absolute(target).map_err(|error| error.to_string())?;
    match (mode.as_str(), options) {
        ("hold", [option]) => {
            let duplicate = duplicated(option).ok_or(USAGE)?;
            hold(method, &target, path_member(&target)?, duplicate)
        }
        ("hold-bytes", [name, option]) => {
            let duplicate = duplicated(option).ok_or(USAGE)?;
            let path = bytes_path(&target, name)?;
            let hex: String = path.as_os_str().as_bytes().iter().map(|byte| format!("{byte:02x}")).collect();
            hold(method, &path, format!("\"path_bytes_hex\":\"{hex}\""), duplicate)
        }
        ("wait", [owner]) if ["flock-ex", "posix--w", "ofd--w"].contains(&method.name) => {
            wait(method, &target, owner.parse().map_err(|_| USAGE)?)
        }
        _ => Err(USAGE.to_string()),
    }
}

/// `lock-keeper` in a process whose /proc files belong to root.
pub(crate) fn nondumpable_keeper(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
        .map_err(|error| format!("PR_SET_DUMPABLE: {error}"))?;
    keeper(args)
}
