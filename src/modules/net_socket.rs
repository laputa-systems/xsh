//! Portable TCP and UDP sockets. Every descriptor is nonblocking and every call here
//! returns at once, so the evaluator owns waiting, deadlines and cancellation.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{AddressFamily, SocketType, ipproto};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::time::Duration;

#[derive(Debug)]
pub(crate) enum NetSocket {
    TcpListener(TcpListener),
    TcpConnection(Connection),
    Udp(UdpSocket),
}

/// A connected TCP stream, plain or carrying a TLS session.
#[derive(Debug)]
pub(crate) enum Connection {
    Plain(TcpStream),
    #[cfg(feature = "net")]
    Tls(Box<xsh_net::TlsServerStream>),
}

/// How far one nonblocking call on a connection got.
pub(crate) enum Step<T> {
    Done(T),
    Blocked(Readiness),
}

#[cfg(feature = "net")]
impl<T> From<xsh_net::TlsStep<T>> for Step<T> {
    fn from(step: xsh_net::TlsStep<T>) -> Self {
        match step {
            xsh_net::TlsStep::Done(value) => Self::Done(value),
            xsh_net::TlsStep::WantRead => Self::Blocked(Readiness::Read),
            xsh_net::TlsStep::WantWrite => Self::Blocked(Readiness::Write),
        }
    }
}

impl Connection {
    pub(crate) fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            #[cfg(feature = "net")]
            Self::Tls(session) => session.socket(),
        }
    }

    pub(crate) fn recv(&mut self, buffer: &mut [u8]) -> io::Result<Step<usize>> {
        match self {
            Self::Plain(stream) => match stream.read(buffer) {
                Ok(count) => Ok(Step::Done(count)),
                Err(error) if retries(&error) => Ok(Step::Blocked(Readiness::Read)),
                Err(error) => Err(error),
            },
            #[cfg(feature = "net")]
            Self::Tls(session) => Ok(session.recv(buffer)?.into()),
        }
    }

    /// Sends `data` from `sent` on, advancing `sent` over what was taken.
    pub(crate) fn send(&mut self, data: &[u8], sent: &mut usize) -> io::Result<Step<()>> {
        match self {
            Self::Plain(stream) => {
                while *sent < data.len() {
                    match stream.write(&data[*sent..]) {
                        Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                        Ok(count) => *sent += count,
                        Err(error) if retries(&error) => return Ok(Step::Blocked(Readiness::Write)),
                        Err(error) => return Err(error),
                    }
                }
                Ok(Step::Done(()))
            }
            #[cfg(feature = "net")]
            Self::Tls(session) => Ok(session.send(data, sent)?.into()),
        }
    }

    pub(crate) fn shutdown(&mut self, how: Shutdown) -> io::Result<Step<()>> {
        match self {
            Self::Plain(stream) => stream.shutdown(how).map(Step::Done),
            #[cfg(feature = "net")]
            Self::Tls(session) => Ok(session.shutdown(how)?.into()),
        }
    }
}

fn retries(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

/// Dropping a listener stops it listening even while a child being spawned
/// still holds a copy of the descriptor. Linux needs the explicit shutdown;
/// macOS rejects it on a listening socket, so there the port keeps accepting
/// until that child reaches `exec`.
impl Drop for NetSocket {
    fn drop(&mut self) {
        if let Self::TcpListener(listener) = self {
            let _ = rustix::net::shutdown(listener, rustix::net::Shutdown::Both);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Readiness {
    Read,
    Write,
}

pub(crate) fn resolve(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    Ok((host, port).to_socket_addrs()?.collect())
}

/// Binds the first of `addresses` that accepts it.
pub(crate) fn listen(addresses: &[SocketAddr]) -> io::Result<TcpListener> {
    let listener = TcpListener::bind(addresses)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Starts a connection. The stream is connected once it is writable and
/// [`connect_result`] succeeds.
pub(crate) fn connect_start(address: SocketAddr) -> io::Result<TcpStream> {
    let stream = TcpStream::from(stream_socket(address)?);
    stream.set_nonblocking(true)?;
    match rustix::net::connect(&stream, &address) {
        Ok(()) | Err(rustix::io::Errno::INPROGRESS | rustix::io::Errno::INTR) => Ok(stream),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn connect_result(stream: &TcpStream) -> io::Result<()> {
    stream.take_error()?.map_or(Ok(()), Err)
}

/// Binds a datagram socket to the first of `addresses` that accepts it.
pub(crate) fn udp_bind(addresses: &[SocketAddr], interface: Option<&str>, broadcast: bool) -> io::Result<UdpSocket> {
    let mut refusal = io::Error::new(io::ErrorKind::AddrNotAvailable, "the name has no address");
    for &address in addresses {
        match udp_bind_address(address, interface, broadcast) {
            Ok(socket) => return Ok(socket),
            Err(error) => refusal = error,
        }
    }
    Err(refusal)
}

fn udp_bind_address(address: SocketAddr, interface: Option<&str>, broadcast: bool) -> io::Result<UdpSocket> {
    let socket = new_socket(address, SocketType::DGRAM, ipproto::UDP)?;
    if let Some(interface) = interface {
        // The kernel truncates a longer name, which would bind some other device.
        if interface.is_empty() || interface.len() >= libc::IFNAMSIZ {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not an interface name"));
        }
        bind_interface(&socket, address, interface)?;
    }
    if broadcast {
        rustix::net::sockopt::set_socket_broadcast(&socket, true)?;
    }
    rustix::net::bind(&socket, &address)?;
    let socket = UdpSocket::from(socket);
    socket.set_nonblocking(true)?;
    Ok(socket)
}

#[cfg(target_os = "linux")]
fn bind_interface(socket: &OwnedFd, _address: SocketAddr, interface: &str) -> io::Result<()> {
    set_option(socket, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, interface.as_bytes())
}

#[cfg(target_vendor = "apple")]
fn bind_interface(socket: &OwnedFd, address: SocketAddr, interface: &str) -> io::Result<()> {
    let name = std::ffi::CString::new(interface)?;
    // SAFETY: `name` is NUL-terminated and outlives the call.
    let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
    if index == 0 {
        return Err(io::Error::last_os_error());
    }
    let (level, option) = if address.is_ipv4() {
        (libc::IPPROTO_IP, libc::IP_BOUND_IF)
    } else {
        (libc::IPPROTO_IPV6, libc::IPV6_BOUND_IF)
    };
    set_option(socket, level, option, &index.to_ne_bytes())
}

fn set_option(socket: &OwnedFd, level: libc::c_int, option: libc::c_int, value: &[u8]) -> io::Result<()> {
    // SAFETY: `socket` is open and `value` is readable for the length passed.
    let status = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(), level, option, value.as_ptr().cast(), value.len() as libc::socklen_t,
        )
    };
    if status == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn stream_socket(address: SocketAddr) -> io::Result<OwnedFd> {
    new_socket(address, SocketType::STREAM, ipproto::TCP)
}

fn new_socket(address: SocketAddr, kind: SocketType, protocol: rustix::net::Protocol) -> io::Result<OwnedFd> {
    let family = if address.is_ipv4() { AddressFamily::INET } else { AddressFamily::INET6 };
    #[cfg(target_os = "linux")]
    let socket = rustix::net::socket_with(
        family, kind, rustix::net::SocketFlags::CLOEXEC, Some(protocol),
    )?;
    #[cfg(not(target_os = "linux"))]
    let socket = {
        let socket = rustix::net::socket(family, kind, Some(protocol))?;
        rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC)?;
        socket
    };
    #[cfg(target_vendor = "apple")]
    rustix::net::sockopt::set_socket_nosigpipe(&socket, true)?;
    Ok(socket)
}

/// Waits at most `limit` for `socket`. A signal ends the wait early, which the
/// caller cannot tell from the limit passing.
pub(crate) fn wait_ready(socket: impl AsFd, readiness: Readiness, limit: Duration) -> io::Result<bool> {
    let flags = match readiness {
        Readiness::Read => PollFlags::IN,
        Readiness::Write => PollFlags::OUT,
    };
    let mut fds = [PollFd::new(&socket, flags)];
    let limit = Timespec {
        tv_sec: i64::try_from(limit.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(limit.subsec_nanos()) as _,
    };
    match poll(&mut fds, Some(&limit)) {
        Ok(ready) => Ok(ready > 0),
        Err(rustix::io::Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_listener_refuses_connections_while_a_copy_of_it_is_open() {
        let listener = listen(&resolve("127.0.0.1", 0).unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        let copy = listener.try_clone().unwrap();
        drop(NetSocket::TcpListener(listener));

        let refused = TcpStream::connect(address).map(drop).map_err(|error| error.kind());
        drop(copy);
        assert_eq!(refused, Err(io::ErrorKind::ConnectionRefused));
    }
}
