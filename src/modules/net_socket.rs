//! Portable TCP and UDP sockets. Every descriptor is nonblocking and every call here
//! returns at once, so the evaluator owns waiting, deadlines and cancellation.

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{AddressFamily, SocketType, ipproto};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock};
use std::time::Duration;

#[derive(Debug)]
pub(crate) enum NetSocket {
    TcpListener(Arc<SharedListener>),
    TcpConnection(Connection),
    Udp(UdpSocket),
    #[cfg(feature = "net")]
    HttpStream(xsh_net::ResponseStream),
    #[cfg(feature = "net")]
    Http2(Box<crate::runtime::eval::Http2Socket>),
}

/// A listening socket that several evaluators can accept on. The evaluator that
/// opened it owns it; the others hold weak references.
///
/// Only one evaluator at a time waits on the socket. Were all of them to, every
/// connection would wake them all to contend for it.
#[derive(Debug)]
pub struct SharedListener {
    listener: RwLock<Option<TcpListener>>,
    closing: AtomicBool,
    taken: Mutex<bool>,
    turn: Condvar,
}

/// The right to wait on a shared listener, passed on when dropped.
struct Turn<'a>(&'a SharedListener);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.0.turn.notify_one();
    }
}

impl SharedListener {
    pub(crate) fn new(listener: TcpListener) -> Arc<Self> {
        Arc::new(Self {
            listener: RwLock::new(Some(listener)),
            closing: AtomicBool::new(false),
            taken: Mutex::new(false),
            turn: Condvar::new(),
        })
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.closing.load(Ordering::Acquire)
    }

    /// A copy of the listening socket's descriptor, to wait on.
    pub(crate) fn socket(&self) -> io::Result<OwnedFd> {
        let listener = self.listener.read().unwrap_or_else(PoisonError::into_inner);
        let listener = listener.as_ref().filter(|_| self.is_open());
        listener.ok_or(io::ErrorKind::NotConnected)?.as_fd().try_clone_to_owned()
    }

    fn take_turn(&self, slice: Duration) -> Option<Turn<'_>> {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut taken, _) = self.turn.wait_timeout_while(taken, slice, |taken| *taken).unwrap_or_else(PoisonError::into_inner);
        if *taken {
            return None;
        }
        *taken = true;
        Some(Turn(self))
    }

    /// Takes a waiting connection, or waits for one for about `slice`.
    pub(crate) fn accept(&self, slice: Duration) -> io::Result<Option<(TcpStream, SocketAddr)>> {
        let closed = || io::Error::new(io::ErrorKind::NotConnected, "the socket is closed");
        if !self.is_open() {
            return Err(closed());
        }
        let Some(_turn) = self.take_turn(slice) else {
            return Ok(None);
        };
        let listener = self.listener.read().unwrap_or_else(PoisonError::into_inner);
        let listener = listener.as_ref().ok_or_else(closed)?;
        if !wait_ready(listener, Readiness::Read, slice)? {
            return Ok(None);
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                stream.set_nonblocking(true)?;
                send_at_once(&stream);
                Ok(Some((stream, peer)))
            }
            Err(error) if retries(&error) || error.kind() == io::ErrorKind::ConnectionAborted => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Stops listening once every `accept` in progress has ended its slice.
    /// Returns false when the listener was already closed.
    ///
    /// Shutting down ends the listening even while a child being spawned still
    /// holds a copy of the descriptor. Linux needs the explicit shutdown;
    /// macOS rejects it on a listening socket, so there the port keeps accepting
    /// until that child reaches `exec`.
    pub(crate) fn close(&self) -> bool {
        if self.closing.swap(true, Ordering::AcqRel) {
            return false;
        }
        let listener = self.listener.write().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(listener) = listener {
            let _ = rustix::net::shutdown(&listener, rustix::net::Shutdown::Both);
        }
        true
    }
}

/// A connected TCP stream, plain or carrying a TLS session.
#[derive(Debug)]
pub(crate) enum Connection {
    Plain(TcpStream),
    #[cfg(feature = "net")]
    Tls(Box<xsh_net::TlsStream>),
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

    /// Sends the start of `data` and returns how many bytes were taken.
    pub(crate) fn send_some(&mut self, data: &[u8]) -> io::Result<Step<usize>> {
        match self {
            Self::Plain(stream) => match stream.write(data) {
                Ok(0) if !data.is_empty() => Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => Ok(Step::Done(count)),
                Err(error) if retries(&error) => Ok(Step::Blocked(Readiness::Write)),
                Err(error) => Err(error),
            },
            #[cfg(feature = "net")]
            Self::Tls(session) => Ok(session.send_some(data)?.into()),
        }
    }

    /// Sends what earlier calls left queued. Returns whether nothing is left.
    pub(crate) fn flush(&mut self) -> io::Result<bool> {
        match self {
            Self::Plain(_) => Ok(true),
            #[cfg(feature = "net")]
            Self::Tls(session) => session.flush(),
        }
    }

    /// Whether `recv` has something to report without reading the socket.
    pub(crate) fn has_unread(&self) -> bool {
        match self {
            Self::Plain(_) => false,
            #[cfg(feature = "net")]
            Self::Tls(session) => session.has_unread(),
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

impl Drop for NetSocket {
    fn drop(&mut self) {
        if let Self::TcpListener(listener) = self {
            listener.close();
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Readiness {
    Read,
    Write,
}

impl Readiness {
    pub(crate) fn flags(self) -> PollFlags {
        match self {
            Self::Read => PollFlags::IN,
            Self::Write => PollFlags::OUT,
        }
    }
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
    send_at_once(&stream);
    match rustix::net::connect(&stream, &address) {
        Ok(()) | Err(rustix::io::Errno::INPROGRESS | rustix::io::Errno::INTR) => Ok(stream),
        Err(error) => Err(error.into()),
    }
}

/// Sends what each call is given without waiting for the peer to acknowledge
/// what came before. Otherwise a second small write, such as the first bytes
/// after a TLS handshake, waits for an acknowledgement that the peer delays by
/// about 40 ms.
fn send_at_once(stream: &TcpStream) {
    // The connection works without the option, only later.
    let _ = stream.set_nodelay(true);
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

fn timespec(limit: Duration) -> Timespec {
    Timespec {
        tv_sec: i64::try_from(limit.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(limit.subsec_nanos()) as _,
    }
}

/// Waits at most `limit` until one of `sockets` has an event it is paired with,
/// and returns the events of each. A peer that left or a failure is an event
/// whether asked for or not. A signal ends the wait early with no events.
pub(crate) fn wait_any_ready(sockets: &[(BorrowedFd<'_>, PollFlags)], limit: Duration) -> io::Result<Vec<PollFlags>> {
    let mut fds: Vec<_> = sockets.iter().map(|(socket, events)| PollFd::new(socket, *events)).collect();
    match poll(&mut fds, Some(&timespec(limit))) {
        Ok(_) | Err(rustix::io::Errno::INTR) => Ok(fds.iter().map(PollFd::revents).collect()),
        Err(error) => Err(error.into()),
    }
}

/// Waits at most `limit` for `socket`. A signal ends the wait early, which the
/// caller cannot tell from the limit passing.
pub(crate) fn wait_ready(socket: impl AsFd, readiness: Readiness, limit: Duration) -> io::Result<bool> {
    let mut fds = [PollFd::new(&socket, readiness.flags())];
    match poll(&mut fds, Some(&timespec(limit))) {
        Ok(ready) => Ok(ready > 0),
        Err(rustix::io::Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_evaluator_waits_on_a_shared_listener() {
        let listener = listen(&resolve("127.0.0.1", 0).unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        let shared = SharedListener::new(listener);
        let turn = shared.take_turn(Duration::ZERO).unwrap();
        let _client = TcpStream::connect(address).unwrap();

        assert!(shared.accept(Duration::from_millis(1)).unwrap().is_none());
        drop(turn);
        assert!(shared.accept(Duration::from_secs(5)).unwrap().is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_dropped_listener_refuses_connections_while_a_copy_of_it_is_open() {
        let listener = listen(&resolve("127.0.0.1", 0).unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        let copy = listener.try_clone().unwrap();
        drop(NetSocket::TcpListener(SharedListener::new(listener)));

        let refused = TcpStream::connect(address).map(drop).map_err(|error| error.kind());
        drop(copy);
        assert_eq!(refused, Err(io::ErrorKind::ConnectionRefused));
    }
}
