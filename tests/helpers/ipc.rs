//! Creates the System V and POSIX IPC objects that the `lsipc` tests list,
//! and keeps their creator alive.
//!
//! `ipc-keeper OWNER_UID OWNER_GID OBSERVER_UID OBSERVER_GID KIND...` reports
//! every object it made, answers `snapshot` with their kernel state, and
//! removes exactly those objects on `release`, at the end of input, after a
//! failure, and on TERM, INT or HUP.

use std::ffi::{CString, OsString, c_void};
use std::fs::{File, Permissions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::ptr;

use crate::keeper::{Control, Stop, as_identity, checked, conclude, json_string, reply};
use crate::semaphores;

const SHARED_MEMORY_SIZE: usize = 4096;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    SysvQueue,
    SysvShmem,
    SysvSemaphore,
    PosixMqueue,
    PosixShmem,
    PosixSemaphore,
}

impl Kind {
    const ALL: [Self; 6] = [
        Self::SysvQueue,
        Self::SysvShmem,
        Self::SysvSemaphore,
        Self::PosixMqueue,
        Self::PosixShmem,
        Self::PosixSemaphore,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::SysvQueue => "sysv_queue",
            Self::SysvShmem => "sysv_shmem",
            Self::SysvSemaphore => "sysv_semaphore",
            Self::PosixMqueue => "posix_mqueue",
            Self::PosixShmem => "posix_shmem",
            Self::PosixSemaphore => "posix_semaphore",
        }
    }
}

#[derive(Clone, Copy)]
struct Identity {
    uid: u32,
    gid: u32,
}

impl Identity {
    fn run<T>(self, body: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        as_identity(self.uid, self.gid, body)
    }
}

enum Handle {
    Sysv {
        id: i32,
    },
    Posix {
        name: String,
        path: PathBuf,
        /// The `sem.*` link util-linux looks for, when libc names the file otherwise.
        alias: Option<PathBuf>,
    },
}

struct Resource {
    kind: Kind,
    handle: Handle,
    owner: Identity,
    creator: Identity,
    mode: u32,
    size: usize,
    attachment: Option<*mut c_void>,
}

/// The status structures of all three System V kinds start with the
/// permissions and are smaller than this.
#[repr(C)]
struct SysvStatus {
    permissions: libc::ipc_perm,
    rest: [u64; 32],
}

fn sysv_control(kind: Kind, id: i32, command: i32, status: *mut SysvStatus) -> i32 {
    // SAFETY: callers pass null only with IPC_RMID, which ignores the pointer,
    // and otherwise a live SysvStatus, which holds the largest status structure.
    unsafe {
        match kind {
            Kind::SysvQueue => libc::msgctl(id, command, status.cast()),
            Kind::SysvShmem => libc::shmctl(id, command, status.cast()),
            _ => libc::semctl(id, 0, command, status),
        }
    }
}

fn c_name(name: &str) -> Result<CString, String> {
    CString::new(name).map_err(|error| error.to_string())
}

fn descriptor(result: i32, operation: &str) -> Result<OwnedFd, String> {
    let fd = checked(result, operation)?;
    // SAFETY: the successful open just returned this descriptor and nothing else owns it.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

struct Keeper {
    resources: Vec<Resource>,
}

impl Keeper {
    fn track(&mut self, kind: Kind, handle: Handle, owner: Identity, creator: Identity, mode: u32) {
        self.resources.push(Resource {
            kind,
            handle,
            owner,
            creator,
            mode,
            size: match kind {
                Kind::SysvShmem | Kind::PosixShmem => SHARED_MEMORY_SIZE,
                _ => 0,
            },
            attachment: None,
        });
    }

    fn create(
        &mut self,
        kind: Kind,
        token: &str,
        owner: Identity,
        observer: Identity,
    ) -> Result<(), String> {
        let posix = match kind {
            Kind::SysvQueue | Kind::SysvShmem | Kind::SysvSemaphore => {
                self.create_sysv(kind, owner, owner, 0o644)?;
                self.create_sysv(kind, owner, owner, 0o600)?;
                return self.create_sysv(kind, owner, observer, 0o600);
            }
            Kind::PosixMqueue => Self::create_mqueue,
            Kind::PosixShmem => Self::create_shared_memory,
            Kind::PosixSemaphore => Self::create_semaphore,
        };
        let prefix = match kind {
            Kind::PosixMqueue => "xi",
            Kind::PosixShmem => "xs",
            _ => "xe",
        };
        posix(self, format!("/{prefix}{token}r"), owner, 0o644)?;
        posix(self, format!("/{prefix}{token}p"), owner, 0o600)
    }

    fn create_sysv(
        &mut self,
        kind: Kind,
        owner: Identity,
        creator: Identity,
        mode: u32,
    ) -> Result<(), String> {
        let flags = libc::IPC_CREAT | mode as i32;
        let id = creator.run(|| {
            // SAFETY: the three calls take only integers.
            let id = unsafe {
                match kind {
                    Kind::SysvQueue => libc::msgget(libc::IPC_PRIVATE, flags),
                    Kind::SysvShmem => libc::shmget(libc::IPC_PRIVATE, SHARED_MEMORY_SIZE, flags),
                    _ => libc::semget(libc::IPC_PRIVATE, 2, flags),
                }
            };
            checked(id, "create System V object")
        })?;
        self.track(kind, Handle::Sysv { id }, owner, creator, mode);
        creator.run(|| {
            // SAFETY: every field is an integer, for which zero is valid.
            let mut status: SysvStatus = unsafe { std::mem::zeroed() };
            checked(sysv_control(kind, id, libc::IPC_STAT, &mut status), "IPC_STAT")?;
            status.permissions.uid = owner.uid;
            status.permissions.gid = owner.gid;
            status.permissions.mode = mode as _;
            checked(sysv_control(kind, id, libc::IPC_SET, &mut status), "IPC_SET").map(drop)
        })?;
        let attachment = owner.run(|| match kind {
            Kind::SysvQueue => use_queue(id).map(|()| None),
            Kind::SysvShmem => use_shared_memory(id).map(Some),
            _ => {
                for (index, change) in [(0, 1), (0, -1), (0, 2), (1, 3)] {
                    semaphores::operate(id, index, change)?;
                }
                Ok(None)
            }
        })?;
        if let Some(resource) = self.resources.last_mut() {
            resource.attachment = attachment;
        }
        Ok(())
    }

    fn create_mqueue(&mut self, name: String, owner: Identity, mode: u32) -> Result<(), String> {
        let path = Path::new("/dev/mqueue").join(&name[1..]);
        let encoded = c_name(&name)?;
        let queue = owner.run(|| {
            let flags = libc::O_CREAT | libc::O_EXCL | libc::O_RDWR;
            // SAFETY: the name is NUL-terminated and null asks for default attributes.
            let queue = unsafe {
                libc::mq_open(encoded.as_ptr(), flags, mode, ptr::null_mut::<libc::mq_attr>())
            };
            descriptor(queue, "mq_open")
        })?;
        let handle = Handle::Posix {
            name,
            path: path.clone(),
            alias: None,
        };
        self.track(Kind::PosixMqueue, handle, owner, owner, mode);
        owner.run(|| {
            for message in [&b"xsh-ipc-first"[..], b"xsh-ipc-second"] {
                // SAFETY: the pointer and length describe the live message.
                let sent = unsafe {
                    libc::mq_send(queue.as_raw_fd(), message.as_ptr().cast(), message.len(), 0)
                };
                checked(sent, "mq_send")?;
            }
            let mut buffer = [0_u8; 8192];
            // SAFETY: the pointer and length describe the live buffer, and a null priority is allowed.
            let received = unsafe {
                libc::mq_receive(
                    queue.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    ptr::null_mut(),
                )
            };
            checked(received as i32, "mq_receive").map(drop)
        })?;
        give_file(&path, owner, mode)
    }

    fn create_shared_memory(
        &mut self,
        name: String,
        owner: Identity,
        mode: u32,
    ) -> Result<(), String> {
        let path = Path::new("/dev/shm").join(&name[1..]);
        let encoded = c_name(&name)?;
        let memory = owner.run(|| {
            let flags = libc::O_CREAT | libc::O_EXCL | libc::O_RDWR;
            // SAFETY: the name is NUL-terminated.
            let memory = unsafe { libc::shm_open(encoded.as_ptr(), flags, mode as _) };
            descriptor(memory, "shm_open")
        })?;
        let handle = Handle::Posix {
            name,
            path: path.clone(),
            alias: None,
        };
        self.track(Kind::PosixShmem, handle, owner, owner, mode);
        owner.run(|| {
            File::from(memory)
                .set_len(SHARED_MEMORY_SIZE as u64)
                .map_err(|error| format!("size shared memory: {error}"))
        })?;
        give_file(&path, owner, mode)
    }

    fn create_semaphore(&mut self, name: String, owner: Identity, mode: u32) -> Result<(), String> {
        let encoded = c_name(&name)?;
        let flags = libc::O_CREAT | libc::O_EXCL;
        let semaphore = owner.run(|| open_semaphore(&encoded, flags, mode))?;
        let plain = Path::new("/dev/shm").join(&name[1..]);
        let discovered = Path::new("/dev/shm").join(format!("sem.{}", &name[1..]));
        let (path, alias) = if plain.exists() {
            (plain, Some(discovered))
        } else {
            (discovered, None)
        };
        let handle = Handle::Posix {
            name,
            path: path.clone(),
            alias: alias.clone(),
        };
        self.track(Kind::PosixSemaphore, handle, owner, owner, mode);
        if let Some(alias) = alias {
            std::fs::hard_link(&path, &alias)
                .map_err(|error| format!("link {}: {error}", alias.display()))?;
        }
        owner.run(|| {
            // SAFETY: sem_open returned this semaphore and only this call closes it.
            unsafe {
                checked(libc::sem_post(semaphore), "sem_post")?;
                checked(libc::sem_close(semaphore), "sem_close").map(drop)
            }
        })?;
        give_file(&path, owner, mode)
    }

    fn ready(&self, owner: Identity, observer: Identity) -> String {
        let pid = std::process::id();
        let resources: Vec<String> = self
            .resources
            .iter()
            .map(|resource| {
                let (id, name, lookup_name) = match &resource.handle {
                    Handle::Sysv { id } => (id.to_string(), "null".to_string(), "null".to_string()),
                    Handle::Posix { name, .. } => {
                        // util-linux names a message queue with its slash and the others without.
                        let lookup = match resource.kind {
                            Kind::PosixMqueue => name,
                            _ => &name[1..],
                        };
                        ("null".to_string(), json_string(name), json_string(lookup))
                    }
                };
                format!(
                    "{{\"kind\":\"{}\",\"id\":{id},\"name\":{name},\"lookup_name\":{lookup_name},\
                     \"owner_uid\":{},\"owner_gid\":{},\"creator_uid\":{},\"creator_gid\":{},\
                     \"creator_pid\":{pid},\"mode\":{},\"size\":{}}}",
                    resource.kind.name(),
                    resource.owner.uid,
                    resource.owner.gid,
                    resource.creator.uid,
                    resource.creator.gid,
                    resource.mode,
                    resource.size,
                )
            })
            .collect();
        format!(
            "{{\"pid\":{pid},\"owner_uid\":{},\"observer_uid\":{},\"resources\":[{}]}}",
            owner.uid,
            observer.uid,
            resources.join(","),
        )
    }

    fn snapshot(&self) -> Result<String, String> {
        let mut states = Vec::new();
        for resource in &self.resources {
            let state = resource.owner.run(|| resource.state())?;
            let (id, name) = match &resource.handle {
                Handle::Sysv { id } => (id.to_string(), "null".to_string()),
                Handle::Posix { name, .. } => ("null".to_string(), json_string(name)),
            };
            states.push(format!(
                "{{\"kind\":\"{}\",\"id\":{id},\"name\":{name},\"state\":{state}}}",
                resource.kind.name(),
            ));
        }
        Ok(format!("{{\"resources\":[{}]}}", states.join(",")))
    }

    fn serve(
        &mut self,
        control: &mut Control,
        kinds: &[Kind],
        owner: Identity,
        observer: Identity,
    ) -> Result<(), Stop> {
        let mut token = [0_u8; 4];
        rustix::rand::getrandom(&mut token, rustix::rand::GetRandomFlags::empty())
            .map_err(|error| format!("getrandom: {error}"))?;
        let token = format!("{:08x}", u32::from_ne_bytes(token));
        for kind in kinds {
            self.create(*kind, &token, owner, observer)?;
        }
        reply(&self.ready(owner, observer))?;
        loop {
            match control.request()?.as_deref() {
                None | Some("release") => return Ok(()),
                Some("snapshot") => reply(&self.snapshot()?)?,
                Some(_) => {
                    return Err(Stop::Failed("expected snapshot or release on stdin".to_string()));
                }
            }
        }
    }

    fn cleanup(&mut self) -> Result<(), String> {
        let failures: Vec<String> = self
            .resources
            .drain(..)
            .rev()
            .filter_map(|resource| {
                let owner = resource.owner;
                let kind = resource.kind.name();
                let identity = match &resource.handle {
                    Handle::Sysv { id } => id.to_string(),
                    Handle::Posix { name, .. } => name.clone(),
                };
                let removed = owner.run(|| resource.remove());
                removed.err().map(|error| format!("{kind} {identity}: {error}"))
            })
            .collect();
        if failures.is_empty() {
            return Ok(());
        }
        Err(format!("IPC fixture cleanup failed: {}", failures.join("; ")))
    }
}

impl Resource {
    fn state(&self) -> Result<String, String> {
        match &self.handle {
            Handle::Sysv { id } => sysv_state(self.kind, *id),
            Handle::Posix { name, path, .. } => {
                let metadata = std::fs::metadata(path)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let time = |seconds: i64, nanoseconds: i64| {
                    i128::from(seconds) * 1_000_000_000 + i128::from(nanoseconds)
                };
                let detail = match self.kind {
                    Kind::PosixMqueue => mqueue_attributes(&c_name(name)?)?,
                    Kind::PosixSemaphore => semaphore_value(&c_name(name)?)?,
                    _ => String::new(),
                };
                Ok(format!(
                    "{{\"uid\":{},\"gid\":{},\"mode\":{},\"size\":{},\"mtime_ns\":{},\"ctime_ns\":{}{detail}}}",
                    metadata.uid(),
                    metadata.gid(),
                    metadata.mode() & 0o7777,
                    metadata.size(),
                    time(metadata.mtime(), metadata.mtime_nsec()),
                    time(metadata.ctime(), metadata.ctime_nsec()),
                ))
            }
        }
    }

    fn remove(self) -> Result<(), String> {
        let removed = match self.handle {
            Handle::Sysv { id } => {
                if let Some(address) = self.attachment {
                    // SAFETY: shmat returned this address and nothing uses the memory again.
                    checked(unsafe { libc::shmdt(address) }, "shmdt")?;
                }
                sysv_control(self.kind, id, libc::IPC_RMID, ptr::null_mut())
            }
            Handle::Posix { name, alias, .. } => {
                let name = c_name(&name)?;
                // SAFETY: the name is NUL-terminated.
                let removed = unsafe {
                    match self.kind {
                        Kind::PosixMqueue => libc::mq_unlink(name.as_ptr()),
                        Kind::PosixShmem => libc::shm_unlink(name.as_ptr()),
                        _ => libc::sem_unlink(name.as_ptr()),
                    }
                };
                let failure = io::Error::last_os_error();
                if let Some(alias) = alias
                    && let Err(error) = std::fs::remove_file(&alias)
                    && error.kind() != io::ErrorKind::NotFound
                {
                    return Err(format!("{}: {error}", alias.display()));
                }
                return if removed == 0 { Ok(()) } else { missing_is_removed(failure) };
            }
        };
        if removed == 0 {
            return Ok(());
        }
        missing_is_removed(io::Error::last_os_error())
    }
}

fn missing_is_removed(error: io::Error) -> Result<(), String> {
    match error.raw_os_error() {
        Some(libc::EIDRM | libc::EINVAL | libc::ENOENT) => Ok(()),
        _ => Err(error.to_string()),
    }
}

fn give_file(path: &Path, owner: Identity, mode: u32) -> Result<(), String> {
    std::os::unix::fs::chown(path, Some(owner.uid), Some(owner.gid))
        .and_then(|()| std::fs::set_permissions(path, Permissions::from_mode(mode)))
        .map_err(|error| format!("give {} to its owner: {error}", path.display()))
}

/// Leaves one of two messages queued, so the queue has a last sender and receiver.
fn use_queue(id: i32) -> Result<(), String> {
    #[repr(C)]
    struct Message {
        kind: libc::c_long,
        text: [u8; 256],
    }
    let mut message = Message {
        kind: 1,
        text: [0; 256],
    };
    for text in [&b"xsh-ipc-first"[..], b"xsh-ipc-second"] {
        message.text[..text.len()].copy_from_slice(text);
        // SAFETY: the message is live and holds at least the given number of text bytes.
        let sent = unsafe { libc::msgsnd(id, (&raw const message).cast(), text.len(), 0) };
        checked(sent, "msgsnd")?;
    }
    // SAFETY: the message is live and its text has room for the given size.
    let received =
        unsafe { libc::msgrcv(id, (&raw mut message).cast(), message.text.len(), 0, 0) };
    checked(received as i32, "msgrcv").map(drop)
}

/// Attaches, writes, detaches and attaches again, so the segment has attach
/// and detach times and one live attachment.
fn use_shared_memory(id: i32) -> Result<*mut c_void, String> {
    let attach = || {
        // SAFETY: a null address lets the kernel choose an unused range.
        let address = unsafe { libc::shmat(id, ptr::null(), 0) };
        if address.addr() == usize::MAX {
            return Err(format!("shmat: {}", io::Error::last_os_error()));
        }
        Ok(address)
    };
    let address = attach()?;
    // SAFETY: the segment is a writable mapping of SHARED_MEMORY_SIZE bytes,
    // and nothing keeps the address after shmdt.
    unsafe {
        address.cast::<u8>().write(1);
        checked(libc::shmdt(address), "shmdt")?;
    }
    attach()
}

fn open_semaphore(name: &CString, flags: i32, mode: u32) -> Result<*mut libc::sem_t, String> {
    // SAFETY: the name is NUL-terminated; without O_CREAT the last two arguments are ignored.
    let semaphore = unsafe { libc::sem_open(name.as_ptr(), flags, mode, 0_u32) };
    if semaphore == libc::SEM_FAILED {
        return Err(format!("sem_open: {}", io::Error::last_os_error()));
    }
    Ok(semaphore)
}

fn semaphore_value(name: &CString) -> Result<String, String> {
    let semaphore = open_semaphore(name, 0, 0)?;
    let mut value = 0;
    // SAFETY: sem_open returned this semaphore, only this call closes it, and the value is live.
    unsafe {
        let read = checked(libc::sem_getvalue(semaphore, &mut value), "sem_getvalue");
        checked(libc::sem_close(semaphore), "sem_close")?;
        read?;
    }
    Ok(format!(",\"value\":{value}"))
}

fn mqueue_attributes(name: &CString) -> Result<String, String> {
    // SAFETY: the name is NUL-terminated.
    let queue = descriptor(unsafe { libc::mq_open(name.as_ptr(), libc::O_RDONLY) }, "mq_open")?;
    // SAFETY: every field is an integer, for which zero is valid.
    let mut attributes: libc::mq_attr = unsafe { std::mem::zeroed() };
    // SAFETY: the queue is open and the attributes are live.
    checked(unsafe { libc::mq_getattr(queue.as_raw_fd(), &mut attributes) }, "mq_getattr")?;
    Ok(format!(
        ",\"attributes\":{{\"maxmsg\":{},\"msgsize\":{},\"curmsgs\":{}}}",
        attributes.mq_maxmsg, attributes.mq_msgsize, attributes.mq_curmsgs,
    ))
}

/// The object's row in `/proc/sysvipc`, by column name, and the elements of a semaphore set.
fn sysv_state(kind: Kind, id: i32) -> Result<String, String> {
    let (table, id_column) = match kind {
        Kind::SysvQueue => ("msg", "msqid"),
        Kind::SysvShmem => ("shm", "shmid"),
        _ => ("sem", "semid"),
    };
    let text = std::fs::read_to_string(format!("/proc/sysvipc/{table}"))
        .map_err(|error| format!("/proc/sysvipc/{table}: {error}"))?;
    let mut lines = text.lines().map(|line| line.split_ascii_whitespace().collect::<Vec<_>>());
    let columns = lines.next().unwrap_or_default();
    let index = columns
        .iter()
        .position(|column| *column == id_column)
        .ok_or_else(|| format!("/proc/sysvipc/{table} has no {id_column} column"))?;
    let wanted = id.to_string();
    let row = lines
        .find(|row| row.get(index).is_some_and(|value| *value == wanted))
        .ok_or_else(|| format!("registered System V IPC id disappeared: {id}"))?;
    let mut members: Vec<String> = columns
        .iter()
        .zip(&row)
        .map(|(column, value)| format!("{}:{}", json_string(column), json_string(value)))
        .collect();
    if kind == Kind::SysvSemaphore {
        let elements = semaphores::Element::pair(id)?;
        let values = elements.map(|element| element.value.to_string());
        members.push(format!("\"elements\":[{}]", elements.map(|element| element.json()).join(",")));
        members.push(format!("\"values\":[{}]", values.join(",")));
    }
    Ok(format!("{{{}}}", members.join(",")))
}

pub(crate) fn keeper(args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let args = args
        .map(|arg| arg.into_string().map_err(|_| "arguments must be UTF-8".to_string()))
        .collect::<Result<Vec<String>, String>>()?;
    let [owner_uid, owner_gid, observer_uid, observer_gid, names @ ..] = args.as_slice() else {
        return Err("usage: ipc-keeper OWNER_UID OWNER_GID OBSERVER_UID OBSERVER_GID KIND...".to_string());
    };
    let number = |text: &String| match text.parse::<u32>() {
        Ok(number) if number > 0 => Ok(number),
        _ => Err("IPC fixture identities must be non-root".to_string()),
    };
    let owner = Identity {
        uid: number(owner_uid)?,
        gid: number(owner_gid)?,
    };
    let observer = Identity {
        uid: number(observer_uid)?,
        gid: number(observer_gid)?,
    };
    if owner.uid == observer.uid {
        return Err("owner and observer UIDs must differ".to_string());
    }
    let kinds = names
        .iter()
        .map(|name| {
            Kind::ALL
                .into_iter()
                .find(|kind| kind.name() == name)
                .ok_or_else(|| format!("unsupported IPC resource class: {name}"))
        })
        .collect::<Result<Vec<Kind>, String>>()?;
    let repeated = (1..kinds.len()).any(|index| kinds[..index].contains(&kinds[index]));
    if kinds.is_empty() || repeated {
        return Err("select each IPC resource class once, and at least one".to_string());
    }
    if !rustix::process::geteuid().is_root() {
        return Err("IPC fixture keeper must start with effective UID 0".to_string());
    }
    let mut control = Control::start()?;
    let mut keeper = Keeper {
        resources: Vec::new(),
    };
    let outcome = keeper.serve(&mut control, &kinds, owner, observer);
    let cleanup = keeper.cleanup();
    conclude(outcome, cleanup)
}
