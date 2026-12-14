//! Portable TCP sockets. Every descriptor is nonblocking and every call here
//! returns at once, so the evaluator owns waiting, deadlines and cancellation.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{AddressFamily, SocketType, ipproto};
use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::{AsFd, OwnedFd};
use std::time::Duration;

#[derive(Debug)]
pub(crate) enum NetSocket {
    TcpListener(TcpListener),
    TcpConnection(TcpStream),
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

fn stream_socket(address: SocketAddr) -> io::Result<OwnedFd> {
    let family = if address.is_ipv4() { AddressFamily::INET } else { AddressFamily::INET6 };
    #[cfg(target_os = "linux")]
    let socket = rustix::net::socket_with(
        family, SocketType::STREAM, rustix::net::SocketFlags::CLOEXEC, Some(ipproto::TCP),
    )?;
    #[cfg(not(target_os = "linux"))]
    let socket = {
        let socket = rustix::net::socket(family, SocketType::STREAM, Some(ipproto::TCP))?;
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
