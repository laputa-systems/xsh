//! Creating, using and removing System V and POSIX IPC objects.
//!
//! These calls take and return the kernel's own identifiers: a System V ID,
//! a message queue descriptor, or a POSIX object name. Nothing is owned by a
//! scope, so a script that creates an object removes it (the lsipc fixtures
//! do so in their cleanup). Shared memory attachments are the one exception
//! to plain numbers: `shm_attach` registers the mapping and returns its
//! address as a token that `shm_write` and `shm_detach` accept only while it
//! is registered, so a script cannot write through an arbitrary address.
//! Every failure is a host error that carries its errno.

use crate::modules::RuntimeOp;
use crate::modules::process::{Args, host_error};
use crate::runtime::value::{RuntimeError, Value};

pub(crate) fn handles(op: RuntimeOp) -> bool {
    matches!(
        op,
        RuntimeOp::LinuxSysvCreate
            | RuntimeOp::LinuxSysvSetOwner
            | RuntimeOp::LinuxSysvRemove
            | RuntimeOp::LinuxMsgSend
            | RuntimeOp::LinuxMsgReceive
            | RuntimeOp::LinuxShmAttach
            | RuntimeOp::LinuxShmWrite
            | RuntimeOp::LinuxShmDetach
            | RuntimeOp::LinuxSemop
            | RuntimeOp::LinuxMqCreate
            | RuntimeOp::LinuxMqOpen
            | RuntimeOp::LinuxMqSend
            | RuntimeOp::LinuxMqReceive
            | RuntimeOp::LinuxMqAttributes
            | RuntimeOp::LinuxMqUnlink
            | RuntimeOp::LinuxPosixSemaphoreCreate
            | RuntimeOp::LinuxPosixSemaphorePost
            | RuntimeOp::LinuxPosixSemaphoreUnlink
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
    native::call(op, args)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
    let _ = op;
    Err(host_error("linux-ipc", std::io::Error::from_raw_os_error(libc::ENOSYS), args.span()))
}

#[cfg(target_os = "linux")]
mod native {
    use super::{Args, RuntimeError, RuntimeOp, Value, host_error};
    use crate::runtime::value::RecordMap;
    use crate::source::Span;
    use std::ffi::CString;
    use std::io;
    use std::sync::{Arc, Mutex};

    /// Registered attachments: address, segment size.
    static ATTACHMENTS: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

    const MESSAGE_LIMIT: i64 = 1 << 20;

    #[derive(Clone, Copy)]
    enum Kind {
        Queue,
        Shmem,
        Semaphore,
    }

    fn invalid(message: impl Into<String>, span: Span) -> RuntimeError {
        RuntimeError::new("invalid-argument", message.into()).with_span(span)
    }

    fn checked(status: libc::c_int) -> io::Result<libc::c_int> {
        if status == -1 { Err(io::Error::last_os_error()) } else { Ok(status) }
    }

    fn kind(args: &Args<'_>, index: usize) -> Result<Kind, RuntimeError> {
        match args.str(index)?.as_str() {
            "queue" => Ok(Kind::Queue),
            "shmem" => Ok(Kind::Shmem),
            "semaphore" => Ok(Kind::Semaphore),
            other => Err(invalid(format!("IPC kind must be queue, shmem or semaphore, not {other}"), args.span())),
        }
    }

    fn c_int(args: &Args<'_>, index: usize, name: &str) -> Result<libc::c_int, RuntimeError> {
        let value = args.int(index)?;
        libc::c_int::try_from(value)
            .ok()
            .filter(|value| *value >= 0)
            .ok_or_else(|| invalid(format!("{name} must be in 0..2147483647"), args.span()))
    }

    fn mode(args: &Args<'_>, index: usize) -> Result<libc::c_int, RuntimeError> {
        let mode = args.int(index)?;
        if (0..=0o777).contains(&mode) {
            Ok(mode as libc::c_int)
        } else {
            Err(invalid("mode must be in 0..511 (0o777)", args.span()))
        }
    }

    fn name(args: &Args<'_>, index: usize) -> Result<CString, RuntimeError> {
        let bytes = args.bytes(index)?;
        if bytes.is_empty() {
            return Err(invalid("name must not be empty", args.span()));
        }
        CString::new(bytes).map_err(|_| invalid("name must not contain NUL", args.span()))
    }

    fn key(name: &str) -> Arc<str> {
        Arc::from(name)
    }

    pub(super) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
        let span = args.span();
        let fail = |kind: &'static str| move |error: io::Error| host_error(kind, error, span);
        match op {
            RuntimeOp::LinuxSysvCreate => {
                let kind = kind(args, 0)?;
                let mode = mode(args, 1)?;
                let size = args.int_or(2, 0)?;
                let flags = libc::IPC_CREAT | mode;
                let id = match kind {
                    // SAFETY: msgget takes plain integers.
                    Kind::Queue => checked(unsafe { libc::msgget(libc::IPC_PRIVATE, flags) }),
                    Kind::Shmem => {
                        let size = usize::try_from(size)
                            .ok()
                            .filter(|size| *size > 0)
                            .ok_or_else(|| invalid("a shared memory segment needs a positive size", span))?;
                        // SAFETY: shmget takes plain integers.
                        checked(unsafe { libc::shmget(libc::IPC_PRIVATE, size, flags) })
                    }
                    Kind::Semaphore => {
                        let count = libc::c_int::try_from(size)
                            .ok()
                            .filter(|count| *count > 0)
                            .ok_or_else(|| invalid("a semaphore set needs a positive element count", span))?;
                        // SAFETY: semget takes plain integers.
                        checked(unsafe { libc::semget(libc::IPC_PRIVATE, count, flags) })
                    }
                }
                .map_err(fail("linux-sysv-create"))?;
                Ok(Value::ok(Value::Int(i64::from(id))))
            }
            RuntimeOp::LinuxSysvSetOwner => {
                let kind = kind(args, 0)?;
                let id = c_int(args, 1, "id")?;
                let uid = u32::try_from(args.int(2)?).map_err(|_| invalid("uid must be in 0..4294967295", span))?;
                let gid = u32::try_from(args.int(3)?).map_err(|_| invalid("gid must be in 0..4294967295", span))?;
                let mode = mode(args, 4)?;
                set_owner(kind, id, uid, gid, mode).map_err(fail("linux-sysv-set-owner"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxSysvRemove => {
                let kind = kind(args, 0)?;
                let id = c_int(args, 1, "id")?;
                let null = std::ptr::null_mut::<libc::c_void>();
                // SAFETY: IPC_RMID reads no argument; the null pointer satisfies the ABI.
                let status = unsafe {
                    match kind {
                        Kind::Queue => libc::msgctl(id, libc::IPC_RMID, null.cast()),
                        Kind::Shmem => libc::shmctl(id, libc::IPC_RMID, null.cast()),
                        Kind::Semaphore => libc::semctl(id, 0, libc::IPC_RMID),
                    }
                };
                checked(status).map_err(fail("linux-sysv-remove"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxMsgSend => {
                let id = c_int(args, 0, "id")?;
                let data = args.bytes(1)?;
                let message_type = args.int_or(2, 1)?;
                if message_type <= 0 {
                    return Err(invalid("message type must be positive", span));
                }
                let mut buffer = Vec::with_capacity(size_of::<libc::c_long>() + data.len());
                buffer.extend_from_slice(&(message_type as libc::c_long).to_ne_bytes());
                buffer.extend_from_slice(data);
                loop {
                    // SAFETY: buffer holds the long type followed by data.len() bytes.
                    let status = unsafe { libc::msgsnd(id, buffer.as_ptr().cast(), data.len(), 0) };
                    match checked(status) {
                        Ok(_) => break,
                        Err(error) => return Err(host_error("linux-msg-send", error, span)),
                    }
                }
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxMsgReceive => {
                let id = c_int(args, 0, "id")?;
                let max = args.int(1)?;
                if !(0..=MESSAGE_LIMIT).contains(&max) {
                    return Err(invalid("max_bytes must be in 0..1048576", span));
                }
                let message_type = args.int_or(2, 0)?;
                let mut buffer = vec![0_u8; size_of::<libc::c_long>() + max as usize];
                // SAFETY: buffer has room for the type and max bytes.
                let count = unsafe {
                    libc::msgrcv(id, buffer.as_mut_ptr().cast(), max as usize, message_type as libc::c_long, 0)
                };
                if count < 0 {
                    return Err(host_error("linux-msg-receive", io::Error::last_os_error(), span));
                }
                let start = size_of::<libc::c_long>();
                Ok(Value::ok(Value::Bytes(buffer[start..start + count as usize].to_vec().into())))
            }
            RuntimeOp::LinuxShmAttach => {
                let id = c_int(args, 0, "id")?;
                // SAFETY: shmid_ds is plain data and accepts all-zero bytes.
                let mut status: libc::shmid_ds = unsafe { std::mem::zeroed() };
                // SAFETY: status is writable storage for IPC_STAT.
                checked(unsafe { libc::shmctl(id, libc::IPC_STAT, &mut status) }).map_err(fail("linux-shm-attach"))?;
                // SAFETY: a null address lets the kernel choose the mapping.
                let address = unsafe { libc::shmat(id, std::ptr::null(), 0) };
                if address as isize == -1 {
                    return Err(host_error("linux-shm-attach", io::Error::last_os_error(), span));
                }
                let address = address as usize;
                ATTACHMENTS.lock().unwrap_or_else(|poison| poison.into_inner()).push((address, status.shm_segsz as usize));
                Ok(Value::ok(Value::Int(address as i64)))
            }
            RuntimeOp::LinuxShmWrite => {
                let attachment = args.int(0)? as usize;
                let offset = usize::try_from(args.int(1)?).map_err(|_| invalid("offset must not be negative", span))?;
                let data = args.bytes(2)?;
                let attachments = ATTACHMENTS.lock().unwrap_or_else(|poison| poison.into_inner());
                let Some(&(address, size)) = attachments.iter().find(|(address, _)| *address == attachment) else {
                    return Err(invalid("attachment is not a live shm_attach result", span));
                };
                if offset.checked_add(data.len()).is_none_or(|end| end > size) {
                    return Err(invalid("write extends past the end of the segment", span));
                }
                // SAFETY: the registered mapping is live and offset..offset+len lies inside it.
                unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), (address + offset) as *mut u8, data.len()) };
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxShmDetach => {
                let attachment = args.int(0)? as usize;
                let mut attachments = ATTACHMENTS.lock().unwrap_or_else(|poison| poison.into_inner());
                let Some(position) = attachments.iter().position(|(address, _)| *address == attachment) else {
                    return Err(invalid("attachment is not a live shm_attach result", span));
                };
                // SAFETY: the address came from a successful shmat and is detached once.
                checked(unsafe { libc::shmdt(attachment as *const libc::c_void) }).map_err(fail("linux-shm-detach"))?;
                attachments.remove(position);
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxSemop => {
                let id = c_int(args, 0, "id")?;
                let index = u16::try_from(args.int(1)?).map_err(|_| invalid("index must be in 0..65535", span))?;
                let change = i16::try_from(args.int(2)?).map_err(|_| invalid("change must be in -32768..32767", span))?;
                let nowait = args.bool_or(3, false)?;
                let mut operation = libc::sembuf {
                    sem_num: index,
                    sem_op: change,
                    sem_flg: if nowait { libc::IPC_NOWAIT as libc::c_short } else { 0 },
                };
                // SAFETY: operation is one initialised sembuf. An interrupted wait
                // returns EINTR, so a signal the script handles ends the call.
                checked(unsafe { libc::semop(id, &mut operation, 1) }).map_err(fail("linux-semop"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxMqCreate => {
                let queue = name(args, 0)?;
                let mode = mode(args, 1)?;
                // SAFETY: queue is NUL terminated; with O_CREAT the mode and a null
                // attribute pointer are the variadic arguments mq_open reads.
                let fd = unsafe {
                    libc::mq_open(
                        queue.as_ptr(),
                        libc::O_CREAT | libc::O_EXCL | libc::O_RDWR | libc::O_CLOEXEC,
                        mode as libc::mode_t,
                        std::ptr::null::<libc::mq_attr>(),
                    )
                };
                let fd = checked(fd).map_err(fail("linux-mq-create"))?;
                Ok(Value::ok(Value::Int(i64::from(fd))))
            }
            RuntimeOp::LinuxMqOpen => {
                let queue = name(args, 0)?;
                let access = if args.bool_or(1, false)? { libc::O_RDWR } else { libc::O_RDONLY };
                // SAFETY: queue is NUL terminated and without O_CREAT mq_open reads no variadic argument.
                let fd = unsafe { libc::mq_open(queue.as_ptr(), access | libc::O_CLOEXEC) };
                let fd = checked(fd).map_err(fail("linux-mq-open"))?;
                Ok(Value::ok(Value::Int(i64::from(fd))))
            }
            RuntimeOp::LinuxMqSend => {
                let fd = c_int(args, 0, "fd")?;
                let data = args.bytes(1)?;
                let priority = u32::try_from(args.int_or(2, 0)?).map_err(|_| invalid("priority must not be negative", span))?;
                // SAFETY: data is valid for data.len() bytes.
                checked(unsafe { libc::mq_send(fd, data.as_ptr().cast(), data.len(), priority) }).map_err(fail("linux-mq-send"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxMqReceive => {
                let fd = c_int(args, 0, "fd")?;
                let max = args.int(1)?;
                if !(1..=MESSAGE_LIMIT).contains(&max) {
                    return Err(invalid("max_bytes must be in 1..1048576", span));
                }
                let mut buffer = vec![0_u8; max as usize];
                let mut priority = 0;
                // SAFETY: buffer is writable for max bytes and priority for one u32.
                let count = unsafe { libc::mq_receive(fd, buffer.as_mut_ptr().cast(), buffer.len(), &mut priority) };
                if count < 0 {
                    return Err(host_error("linux-mq-receive", io::Error::last_os_error(), span));
                }
                buffer.truncate(count as usize);
                Ok(Value::ok(Value::Bytes(buffer.into())))
            }
            RuntimeOp::LinuxMqAttributes => {
                let fd = c_int(args, 0, "fd")?;
                // SAFETY: mq_attr is plain data and accepts all-zero bytes.
                let mut attributes: libc::mq_attr = unsafe { std::mem::zeroed() };
                // SAFETY: attributes is writable storage for one mq_attr.
                checked(unsafe { libc::mq_getattr(fd, &mut attributes) }).map_err(fail("linux-mq-attributes"))?;
                #[allow(clippy::useless_conversion, reason = "mq_attr fields are c_long, which is narrower than i64 on some targets")]
                let record = RecordMap::from([
                    (key("maxmsg"), Value::Int(i64::from(attributes.mq_maxmsg))),
                    (key("msgsize"), Value::Int(i64::from(attributes.mq_msgsize))),
                    (key("curmsgs"), Value::Int(i64::from(attributes.mq_curmsgs))),
                ]);
                Ok(Value::ok(Value::Record(record)))
            }
            RuntimeOp::LinuxMqUnlink => {
                let queue = name(args, 0)?;
                // SAFETY: queue is NUL terminated.
                checked(unsafe { libc::mq_unlink(queue.as_ptr()) }).map_err(fail("linux-mq-unlink"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxPosixSemaphoreCreate => {
                let semaphore = name(args, 0)?;
                let mode = mode(args, 1)?;
                let value = u32::try_from(args.int_or(2, 0)?).map_err(|_| invalid("value must not be negative", span))?;
                // SAFETY: semaphore is NUL terminated; with O_CREAT the mode and the
                // initial value are the variadic arguments sem_open reads.
                let handle = unsafe {
                    libc::sem_open(semaphore.as_ptr(), libc::O_CREAT | libc::O_EXCL, mode as libc::mode_t, value)
                };
                if handle == libc::SEM_FAILED {
                    return Err(host_error("linux-posix-semaphore-create", io::Error::last_os_error(), span));
                }
                // SAFETY: handle came from a successful sem_open and is closed once.
                checked(unsafe { libc::sem_close(handle) }).map_err(fail("linux-posix-semaphore-create"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxPosixSemaphorePost => {
                let semaphore = name(args, 0)?;
                // SAFETY: semaphore is NUL terminated and flags zero read no variadic argument.
                let handle = unsafe { libc::sem_open(semaphore.as_ptr(), 0) };
                if handle == libc::SEM_FAILED {
                    return Err(host_error("linux-posix-semaphore-post", io::Error::last_os_error(), span));
                }
                // SAFETY: handle is live until the close below.
                let posted = checked(unsafe { libc::sem_post(handle) });
                // SAFETY: handle came from a successful sem_open and is closed once.
                let closed = checked(unsafe { libc::sem_close(handle) });
                posted.and(closed).map_err(fail("linux-posix-semaphore-post"))?;
                Ok(Value::ok(Value::Unit))
            }
            RuntimeOp::LinuxPosixSemaphoreUnlink => {
                let semaphore = name(args, 0)?;
                // SAFETY: semaphore is NUL terminated.
                checked(unsafe { libc::sem_unlink(semaphore.as_ptr()) }).map_err(fail("linux-posix-semaphore-unlink"))?;
                Ok(Value::ok(Value::Unit))
            }
            _ => unreachable!("ipc_objects::handles admitted {op:?}"),
        }
    }

    /// Reads the object's permissions with IPC_STAT and writes the new owner
    /// and mode back with IPC_SET, leaving every other field as it was.
    fn set_owner(kind: Kind, id: libc::c_int, uid: u32, gid: u32, mode: libc::c_int) -> io::Result<()> {
        macro_rules! update {
            ($ty:ty, $perm:ident, $call:expr) => {{
                // SAFETY: the descriptor record is plain data and accepts all-zero bytes.
                let mut record: $ty = unsafe { std::mem::zeroed() };
                let call = $call;
                checked(call(id, libc::IPC_STAT, &mut record))?;
                record.$perm.uid = uid as _;
                record.$perm.gid = gid as _;
                record.$perm.mode = mode as _;
                checked(call(id, libc::IPC_SET, &mut record))?;
                Ok(())
            }};
        }
        match kind {
            // SAFETY: record is writable storage of the type the command expects.
            Kind::Queue => update!(libc::msqid_ds, msg_perm, |id, command, record: &mut libc::msqid_ds| unsafe {
                libc::msgctl(id, command, record)
            }),
            // SAFETY: as above.
            Kind::Shmem => update!(libc::shmid_ds, shm_perm, |id, command, record: &mut libc::shmid_ds| unsafe {
                libc::shmctl(id, command, record)
            }),
            // SAFETY: semctl's union semun argument is passed as the record pointer.
            Kind::Semaphore => update!(libc::semid_ds, sem_perm, |id, command, record: &mut libc::semid_ds| unsafe {
                libc::semctl(id, 0, command, record as *mut libc::semid_ds)
            }),
        }
    }
}
