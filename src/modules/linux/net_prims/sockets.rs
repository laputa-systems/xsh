//! Socket creation, connection, transfer, and option primitives.

use super::address::SockAddr;
use super::{Args, constant, ok, record};
use crate::modules::RuntimeOp;
use crate::runtime::value::{RuntimeError, Value};
use rustix::fd::{AsFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd};
use rustix::io::Errno;
use rustix::net::sockopt::{self, Timeout};
use rustix::net::{
    self, AddressFamily, Protocol, RecvFlags, SendFlags, Shutdown, SocketFlags, SocketType,
};
use std::io::{self, IoSlice};
use std::mem::{MaybeUninit, size_of};
use std::num::NonZeroU32;
use std::time::Duration;

/// Receive buffer ceiling, so a typo cannot ask for gigabytes.
const MAX_RECEIVE: i64 = 64 * 1024 * 1024;
/// Ancillary data room per receive. One SCM_RIGHTS message carries at most 253
/// descriptors (1012 bytes), and credentials, TTL, TOS, and IP_RECVERR fit
/// beside it.
const CONTROL_BYTES: usize = 4096;
const MAX_RIGHTS: usize = 253;
const SOL_SOCKET: i32 = 1;
const SCM_RIGHTS: i32 = 1;
/// Largest option value the byte forms of setsockopt and getsockopt move.
const MAX_OPTION_BYTES: usize = 64 * 1024;

pub(super) fn call(op: RuntimeOp, args: &Args<'_>) -> Result<Value, RuntimeError> {
    match op {
        RuntimeOp::LinuxSocket => socket(args),
        RuntimeOp::LinuxConnect => connect_or_bind(args, true),
        RuntimeOp::LinuxBind => connect_or_bind(args, false),
        RuntimeOp::LinuxListen => listen(args),
        RuntimeOp::LinuxAccept => accept(args),
        RuntimeOp::LinuxSendto => sendto(args),
        RuntimeOp::LinuxRecvfrom => recvfrom(args),
        RuntimeOp::LinuxShutdown => shutdown(args),
        RuntimeOp::LinuxGetsockname => name(args, false),
        RuntimeOp::LinuxGetpeername => name(args, true),
        RuntimeOp::LinuxSetsockoptInt => setsockopt_int(args),
        RuntimeOp::LinuxGetsockoptInt => getsockopt_int(args),
        RuntimeOp::LinuxSetsockoptBytes => setsockopt_bytes(args),
        RuntimeOp::LinuxGetsockoptBytes => getsockopt_bytes(args),
        RuntimeOp::LinuxSetSocketTimeout => set_timeout(args),
        _ => unreachable!("socket primitive expected"),
    }
}

/// Borrows a descriptor the script names by number. The kernel validates it
/// on use, so a closed or foreign number fails with EBADF.
pub(super) fn borrow(fd: libc::c_int) -> BorrowedFd<'static> {
    // SAFETY: the descriptor is only passed to system calls that report EBADF.
    unsafe { BorrowedFd::borrow_raw(fd) }
}

fn socket(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let family: u16 = args.int_in(0, "address family")?;
    let kind: u32 = args.int_in(1, "socket type")?;
    let protocol: u32 = args.int_in_or(2, 0, "protocol")?;
    let nonblock = constant("SOCK_NONBLOCK") as u32;
    let cloexec = constant("SOCK_CLOEXEC") as u32;
    // Close-on-exec always: a descriptor a script opens must not leak into
    // the commands it later spawns.
    let mut flags = SocketFlags::CLOEXEC;
    if kind & nonblock != 0 {
        flags |= SocketFlags::NONBLOCK;
    }
    let kind = SocketType::from_raw(kind & !(nonblock | cloexec));
    let protocol = NonZeroU32::new(protocol).map(Protocol::from_raw);
    let fd = net::socket_with(AddressFamily::from_raw(family), kind, flags, protocol)
        .map_err(|error| args.os(error))?;
    ok(Value::Int(i64::from(fd.into_raw_fd())))
}

// connect is not retried on EINTR: the kernel keeps connecting in the
// background, so a second call would report EALREADY or EISCONN.
fn connect_or_bind(args: &Args<'_>, connect: bool) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let address = SockAddr::from_value(args, 1)?;
    let status = if connect {
        net::connect(fd, &address)
    } else {
        net::bind(fd, &address)
    };
    status.map_err(|error| args.os(error))?;
    ok(Value::Unit)
}

fn listen(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let backlog: i32 = args.int_in_or(1, 128, "backlog")?;
    net::listen(fd, backlog).map_err(|error| args.os(error))?;
    ok(Value::Unit)
}

fn accept(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let mut flags = SocketFlags::CLOEXEC;
    if args.bool_or(1, false)? {
        flags |= SocketFlags::NONBLOCK;
    }
    loop {
        match net::acceptfrom_with(fd, flags) {
            Ok((accepted, peer)) => {
                let peer = peer.as_ref().map_or_else(SockAddr::unspecified, SockAddr::from_kernel);
                return ok(record([
                    ("fd", Value::Int(i64::from(accepted.into_raw_fd()))),
                    ("peer", peer.to_value()),
                ]));
            }
            Err(Errno::INTR) => {}
            Err(error) => return Err(args.os(error)),
        }
    }
}

fn sendto(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let data = args.bytes(1)?;
    let address = match args.get(2) {
        Some(_) => Some(SockAddr::from_value(args, 2)?),
        None => None,
    };
    let flags: u32 = args.int_in_or(3, 0, "flags")?;
    // NOSIGNAL: a vanished peer is an EPIPE the script handles, not a signal
    // that ends the process.
    let flags = SendFlags::from_bits_retain(flags) | SendFlags::NOSIGNAL;
    let credentials = args.bool_or(5, false)?;
    let rights: &[Value] = match args.get(4) {
        None => &[],
        Some(Value::List(values)) if values.len() <= MAX_RIGHTS => values,
        Some(Value::List(_)) => return Err(args.invalid(format!("rights must carry at most {MAX_RIGHTS} descriptors"))),
        Some(other) => return Err(args.type_error("List[Int]", other)),
    };
    if credentials || !rights.is_empty() {
        let descriptors = rights.iter().map(|value| match value {
            Value::Int(number) => libc::c_int::try_from(*number).ok().filter(|fd| *fd >= 0)
                .ok_or_else(|| args.invalid("rights must contain non-negative descriptor numbers")),
            other => Err(args.type_error("Int", other)),
        }).collect::<Result<Vec<_>, _>>()?;
        let sent = send_control(fd, data, address.as_ref(), flags, &descriptors, credentials)
            .map_err(|error| args.os(error))?;
        return ok(Value::Int(sent as i64));
    }
    let fd = borrow(fd);
    loop {
        let sent = match &address {
            Some(address) => net::sendto(fd, data, flags, address),
            None => net::send(fd, data, flags),
        };
        match sent {
            Ok(sent) => return ok(Value::Int(sent as i64)),
            Err(Errno::INTR) => {}
            Err(error) => return Err(args.os(error)),
        }
    }
}

// Own a temporary duplicate before borrowing it. None of the duplicates
// may fill a closed number from the input list: that would make a later
// input resolve to this call's private descriptor instead of yielding EBADF.
fn pin_control_fd(fd: libc::c_int, original_socket: libc::c_int, originals: &[libc::c_int]) -> Result<OwnedFd, Errno> {
    loop {
        // SAFETY: fcntl takes numeric descriptors; invalid numbers yield EBADF.
        let pinned = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
        if pinned >= 0 {
            // SAFETY: successful F_DUPFD_CLOEXEC returned a fresh owned descriptor.
            let owned = unsafe { OwnedFd::from_raw_fd(pinned) };
            if pinned == original_socket || originals.contains(&pinned) {
                return Err(Errno::BADF);
            }
            return Ok(owned);
        }
        let error = Errno::from_raw_os_error(io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO));
        if error != Errno::INTR {
            return Err(error);
        }
    }
}

fn send_control(
    socket: libc::c_int,
    data: &[u8],
    address: Option<&SockAddr>,
    flags: SendFlags,
    originals: &[libc::c_int],
    credentials: bool,
) -> Result<usize, Errno> {
    let pinned_socket = pin_control_fd(socket, socket, originals)?;
    if sockopt::socket_domain(&pinned_socket)? != AddressFamily::UNIX {
        return Err(Errno::AFNOSUPPORT);
    }
    let holders = originals.iter().map(|&fd| pin_control_fd(fd, socket, originals))
        .collect::<Result<Vec<_>, _>>()?;
    let borrowed = holders.iter().map(AsFd::as_fd).collect::<Vec<_>>();
    let mut storage = [MaybeUninit::uninit(); CONTROL_BYTES];
    let mut control = net::SendAncillaryBuffer::new(&mut storage);
    if !borrowed.is_empty() && !control.push(net::SendAncillaryMessage::ScmRights(&borrowed)) {
        return Err(Errno::INVAL);
    }
    if credentials {
        use rustix::process::{getgid, getpid, getuid};
        let identity = net::UCred { pid: getpid(), uid: getuid(), gid: getgid() };
        if !control.push(net::SendAncillaryMessage::ScmCredentials(identity)) {
            return Err(Errno::INVAL);
        }
    }
    let iov = [IoSlice::new(data)];
    loop {
        let result = match address {
            Some(address) => net::sendmsg_addr(&pinned_socket, address, &iov, &mut control, flags),
            None => net::sendmsg(&pinned_socket, &iov, &mut control, flags),
        };
        if !matches!(result, Err(Errno::INTR)) {
            return result;
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Rights {
    Keep,
    Close,
}

fn recvfrom(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let max = args.int(1)?;
    if !(1..=MAX_RECEIVE).contains(&max) {
        return Err(args.invalid(format!("max_bytes must be between 1 and {MAX_RECEIVE}")));
    }
    let flags: u32 = args.int_in_or(2, 0, "flags")?;
    let rights = match args.get(3) {
        None => Rights::Keep,
        Some(Value::Str(name)) if &**name == "keep" => Rights::Keep,
        Some(Value::Str(name)) if &**name == "close" => Rights::Close,
        Some(_) => return Err(args.invalid("rights must be \"keep\" or \"close\"")),
    };
    let mut flags = RecvFlags::from_bits_retain(flags) | RecvFlags::CMSG_CLOEXEC;
    let measures_datagram = sockopt::socket_type(borrow(fd)).is_ok_and(|kind| kind != SocketType::STREAM);
    if measures_datagram {
        flags |= RecvFlags::TRUNC;
    }
    let mut data = vec![0_u8; max as usize];
    let mut control = [0_u64; CONTROL_BYTES / size_of::<u64>()];
    let mut address = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let (bytes, address_len, control_len, returned_flags) = loop {
        let mut data_buffer = libc::iovec {
            iov_base: data.as_mut_ptr().cast(),
            iov_len: data.len(),
        };
        // SAFETY: a C message header contains only pointers, lengths, flags and padding.
        let mut header = unsafe { std::mem::zeroed::<libc::msghdr>() };
        header.msg_name = address.as_mut_ptr().cast();
        header.msg_namelen = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
        header.msg_iov = &mut data_buffer;
        header.msg_iovlen = 1;
        header.msg_control = control.as_mut_ptr().cast();
        header.msg_controllen = CONTROL_BYTES as _;
        // SAFETY: the header points to live writable buffers with the supplied capacities.
        let received = unsafe { libc::recvmsg(fd, &mut header, flags.bits() as libc::c_int) };
        if received >= 0 {
            break (received as usize, header.msg_namelen as usize,
                header.msg_controllen as usize, header.msg_flags as u32);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(args.errno(error));
        }
    };
    let size = if measures_datagram { bytes } else { bytes.min(data.len()) };
    data.truncate(bytes.min(data.len()));
    let address_len = address_len.min(size_of::<libc::sockaddr_storage>());
    // SAFETY: the storage is initialised and the length is bounded by its capacity.
    let address_bytes = unsafe { std::slice::from_raw_parts(address.as_ptr().cast::<u8>(), address_len) };
    let source = SockAddr::from_kernel_bytes(address_bytes);
    let control_len = control_len.min(CONTROL_BYTES);
    // SAFETY: the words are initialised and the length is bounded by their capacity.
    let control_bytes = unsafe {
        std::slice::from_raw_parts(control.as_ptr().cast::<u8>(), control_len)
    };
    let (messages, rights_closed) = match rights {
        Rights::Keep => (control_messages(control_bytes), 0),
        Rights::Close => {
            let closed = close_rights(control_bytes, |descriptor| {
                // SAFETY: the kernel installed this descriptor for this call
                // and nothing else holds its number.
                unsafe { rustix::io::close(descriptor) };
            });
            let messages = control_messages(control_bytes).into_iter()
                .filter(|message| !is_rights(message)).collect();
            match closed {
                Ok(count) => (messages, count),
                Err(count) => {
                    return Err(args.invalid(format!(
                        "malformed control message after closing {count} received descriptors"
                    )));
                }
            }
        }
    };
    ok(record([
        ("data", Value::Bytes(data)),
        ("size", Value::Int(i64::try_from(size).unwrap_or(i64::MAX))),
        ("address", source.to_value()),
        ("flags", Value::Int(i64::from(returned_flags))),
        ("control", Value::List(messages)),
        ("rights_closed", Value::Int(i64::try_from(rights_closed).unwrap_or(i64::MAX))),
    ]))
}

fn is_rights(message: &Value) -> bool {
    let Value::Record(record) = message else { return false };
    matches!(
        (record.get("level"), record.get("type")),
        (Some(Value::Int(level)), Some(Value::Int(kind)))
            if *level == i64::from(SOL_SOCKET) && *kind == i64::from(SCM_RIGHTS)
    )
}

/// Closes every descriptor of every SCM_RIGHTS message in the kernel's control
/// bytes and counts them. A header that cannot be framed ends the walk with
/// `Err` carrying the count closed so far; a length that overruns the buffer
/// still has its complete descriptor slots closed first.
fn close_rights(buffer: &[u8], mut close: impl FnMut(i32)) -> Result<usize, usize> {
    const WORD: usize = size_of::<usize>();
    const HEADER: usize = WORD + 2 * size_of::<i32>();
    let mut closed = 0;
    let mut offset = 0;
    while offset + HEADER <= buffer.len() {
        let length = usize::from_ne_bytes(buffer[offset..offset + WORD].try_into().unwrap());
        if length == 0 {
            return Ok(closed);
        }
        if length < HEADER {
            return Err(closed);
        }
        let end = (offset + length).min(buffer.len());
        let level = i32::from_ne_bytes(buffer[offset + WORD..offset + WORD + 4].try_into().unwrap());
        let kind = i32::from_ne_bytes(buffer[offset + WORD + 4..offset + HEADER].try_into().unwrap());
        if level == SOL_SOCKET && kind == SCM_RIGHTS {
            for slot in buffer[offset + HEADER..end].as_chunks::<{ size_of::<i32>() }>().0 {
                close(i32::from_ne_bytes(*slot));
                closed += 1;
            }
        }
        if offset + length > buffer.len() {
            return Err(closed);
        }
        offset += length.next_multiple_of(WORD);
    }
    Ok(closed)
}

/// Walks the kernel's `cmsghdr` sequence: a native-width length covering the
/// header and data, the level and type as ints, then the data, with each
/// message padded to the native word. The buffer was zeroed, so a zero length
/// ends the sequence.
fn control_messages(buffer: &[u8]) -> Vec<Value> {
    const WORD: usize = size_of::<usize>();
    const HEADER: usize = WORD + 2 * size_of::<i32>();
    let mut messages = Vec::new();
    let mut offset = 0;
    while offset + HEADER <= buffer.len() {
        let length = usize::from_ne_bytes(buffer[offset..offset + WORD].try_into().unwrap());
        if length < HEADER || offset + length > buffer.len() {
            break;
        }
        let level = i32::from_ne_bytes(buffer[offset + WORD..offset + WORD + 4].try_into().unwrap());
        let kind =
            i32::from_ne_bytes(buffer[offset + WORD + 4..offset + HEADER].try_into().unwrap());
        messages.push(record([
            ("level", Value::Int(i64::from(level))),
            ("type", Value::Int(i64::from(kind))),
            ("data", Value::Bytes(buffer[offset + HEADER..offset + length].to_vec())),
        ]));
        offset += length.next_multiple_of(WORD);
    }
    messages
}

fn shutdown(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let how = match args.int(1)? {
        0 => Shutdown::Read,
        1 => Shutdown::Write,
        2 => Shutdown::Both,
        other => return Err(args.invalid(format!("how {other} is not SHUT_RD, SHUT_WR, or SHUT_RDWR"))),
    };
    net::shutdown(fd, how).map_err(|error| args.os(error))?;
    ok(Value::Unit)
}

fn name(args: &Args<'_>, peer: bool) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let address = if peer {
        net::getpeername(fd).map_err(|error| args.os(error))?
    } else {
        Some(net::getsockname(fd).map_err(|error| args.os(error))?)
    };
    let address = address
        .as_ref()
        .map_or_else(SockAddr::unspecified, SockAddr::from_kernel);
    ok(address.to_value())
}

// rustix types the options it knows; a script names any level and option by
// number, so the generic forms use the raw calls with sized buffers.
fn setsockopt_int(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let level: libc::c_int = args.int_in(1, "level")?;
    let option: libc::c_int = args.int_in(2, "option")?;
    let value: libc::c_int = args.int_in(3, "value")?;
    set_option(args, fd, level, option, &value.to_ne_bytes())
}

fn setsockopt_bytes(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let level: libc::c_int = args.int_in(1, "level")?;
    let option: libc::c_int = args.int_in(2, "option")?;
    let value = args.bytes(3)?;
    if value.len() > MAX_OPTION_BYTES {
        return Err(args.invalid(format!("option value is limited to {MAX_OPTION_BYTES} bytes")));
    }
    set_option(args, fd, level, option, value)
}

fn set_option(
    args: &Args<'_>,
    fd: libc::c_int,
    level: libc::c_int,
    option: libc::c_int,
    value: &[u8],
) -> Result<Value, RuntimeError> {
    // SAFETY: `value` is readable for its length for the duration of the call.
    let status = unsafe {
        libc::setsockopt(fd, level, option, value.as_ptr().cast(), value.len() as libc::socklen_t)
    };
    if status < 0 {
        return Err(args.errno(io::Error::last_os_error()));
    }
    ok(Value::Unit)
}

fn get_option(
    args: &Args<'_>,
    fd: libc::c_int,
    level: libc::c_int,
    option: libc::c_int,
    buffer: &mut [u8],
) -> Result<usize, RuntimeError> {
    let mut length = buffer.len() as libc::socklen_t;
    // SAFETY: `buffer` is writable for `length` bytes; the kernel shrinks it.
    let status =
        unsafe { libc::getsockopt(fd, level, option, buffer.as_mut_ptr().cast(), &mut length) };
    if status < 0 {
        return Err(args.errno(io::Error::last_os_error()));
    }
    Ok((length as usize).min(buffer.len()))
}

fn getsockopt_int(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let level: libc::c_int = args.int_in(1, "level")?;
    let option: libc::c_int = args.int_in(2, "option")?;
    let mut buffer = [0_u8; size_of::<libc::c_int>()];
    let length = get_option(args, fd, level, option, &mut buffer)?;
    if length != buffer.len() {
        return Err(args.errno(io::Error::from_raw_os_error(libc::EINVAL)));
    }
    ok(Value::Int(i64::from(libc::c_int::from_ne_bytes(buffer))))
}

fn getsockopt_bytes(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = args.fd(0)?;
    let level: libc::c_int = args.int_in(1, "level")?;
    let option: libc::c_int = args.int_in(2, "option")?;
    let size = args.int(3)?;
    if !(1..=MAX_OPTION_BYTES as i64).contains(&size) {
        return Err(args.invalid(format!("length must be between 1 and {MAX_OPTION_BYTES}")));
    }
    let mut buffer = vec![0_u8; size as usize];
    let length = get_option(args, fd, level, option, &mut buffer)?;
    buffer.truncate(length);
    ok(Value::Bytes(buffer))
}

// The struct timeval width follows the host's time_t, which a script cannot
// know, so the timeout is built by rustix rather than packed as bytes.
fn set_timeout(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let fd = borrow(args.fd(0)?);
    let option = args.int(1)?;
    let which = if option == constant("SO_RCVTIMEO") {
        Timeout::Recv
    } else if option == constant("SO_SNDTIMEO") {
        Timeout::Send
    } else {
        return Err(args.invalid("option must be SO_RCVTIMEO or SO_SNDTIMEO"));
    };
    let millis = args.int(2)?;
    if millis < 0 {
        return Err(args.invalid("timeout_ms must be non-negative"));
    }
    // Zero disables the timeout; the kernel treats a zero timeval the same.
    let timeout = (millis > 0).then(|| Duration::from_millis(millis as u64));
    sockopt::set_socket_timeout(fd, which, timeout).map_err(|error| args.os(error))?;
    ok(Value::Unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD: usize = size_of::<usize>();
    const HEADER: usize = WORD + 8;

    fn message(buffer: &mut Vec<u8>, level: i32, kind: i32, length: usize, data: &[u8]) {
        buffer.extend_from_slice(&length.to_ne_bytes());
        buffer.extend_from_slice(&level.to_ne_bytes());
        buffer.extend_from_slice(&kind.to_ne_bytes());
        buffer.extend_from_slice(data);
        while !buffer.len().is_multiple_of(WORD) {
            buffer.push(0);
        }
    }

    fn descriptors(numbers: &[i32]) -> Vec<u8> {
        numbers.iter().flat_map(|number| number.to_ne_bytes()).collect()
    }

    fn collect(buffer: &[u8]) -> (Result<usize, usize>, Vec<i32>) {
        let mut closed = Vec::new();
        let counted = close_rights(buffer, |descriptor| closed.push(descriptor));
        (counted, closed)
    }

    #[test]
    fn typed_datagram_pair_sends_rights_and_real_credentials() {
        use rustix::fd::AsRawFd;
        use std::io::IoSliceMut;
        let (receiver, sender) = net::socketpair(AddressFamily::UNIX, SocketType::DGRAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK, None).unwrap();
        sockopt::set_socket_passcred(&receiver, true).unwrap();
        let file = std::fs::File::open("/dev/null").unwrap();
        assert_eq!(send_control(sender.as_raw_fd(), b"owned", None, SendFlags::NOSIGNAL,
            &[file.as_raw_fd()], true), Ok(5));
        let mut bytes = [0; 5];
        let mut buffer = [MaybeUninit::uninit(); CONTROL_BYTES];
        let mut incoming = net::RecvAncillaryBuffer::new(&mut buffer);
        let received = net::recvmsg(receiver, &mut [IoSliceMut::new(&mut bytes)],
            &mut incoming, RecvFlags::CMSG_CLOEXEC).unwrap();
        assert_eq!(received.bytes, 5);
        assert_eq!(&bytes, b"owned");
        let mut rights = 0;
        let mut credentials = 0;
        for message in incoming.drain() {
            match message {
                net::RecvAncillaryMessage::ScmRights(fds) => { rights += fds.count(); }
                net::RecvAncillaryMessage::ScmCredentials(identity) => {
                    assert_eq!(identity.pid, rustix::process::getpid());
                    assert_eq!(identity.uid, rustix::process::getuid());
                    assert_eq!(identity.gid, rustix::process::getgid());
                    credentials += 1;
                }
                _ => {}
            }
        }
        assert_eq!((rights, credentials), (1, 1));
        assert!(file.metadata().is_ok());
    }

    #[test]
    fn close_rights_closes_every_descriptor_of_every_rights_message_and_ignores_the_rest() {
        let mut buffer = Vec::new();
        let credentials = [0_u8; 12];
        message(&mut buffer, SOL_SOCKET, 2, HEADER + credentials.len(), &credentials);
        message(&mut buffer, SOL_SOCKET, SCM_RIGHTS, HEADER + 8, &descriptors(&[7, 8]));
        message(&mut buffer, 0, SCM_RIGHTS, HEADER + 4, &descriptors(&[99]));
        message(&mut buffer, SOL_SOCKET, SCM_RIGHTS, HEADER + 4, &descriptors(&[9]));
        buffer.resize(4096, 0);
        assert_eq!(collect(&buffer), (Ok(3), vec![7, 8, 9]));
    }

    #[test]
    fn close_rights_of_an_empty_buffer_closes_nothing() {
        assert_eq!(collect(&[0; 4096]), (Ok(0), Vec::new()));
        assert_eq!(collect(&[]), (Ok(0), Vec::new()));
    }

    #[test]
    fn close_rights_reports_a_length_below_the_header_after_closing_what_precedes_it() {
        let mut buffer = Vec::new();
        message(&mut buffer, SOL_SOCKET, SCM_RIGHTS, HEADER + 4, &descriptors(&[5]));
        message(&mut buffer, SOL_SOCKET, SCM_RIGHTS, 3, &[]);
        buffer.resize(256, 0);
        assert_eq!(collect(&buffer), (Err(1), vec![5]));
    }

    #[test]
    fn close_rights_closes_the_complete_slots_of_a_message_that_overruns_the_buffer() {
        let mut buffer = Vec::new();
        message(&mut buffer, SOL_SOCKET, SCM_RIGHTS, HEADER + 400, &descriptors(&[4, 5, 6]));
        buffer.truncate(HEADER + 10);
        assert_eq!(collect(&buffer), (Err(2), vec![4, 5]));
    }
}
