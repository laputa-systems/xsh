//! Server-side TLS on a connection the caller accepted.
//!
//! `tls_accept` completes the handshake on the caller's thread, so a client
//! that rejects the certificate or speaks something else fails the call. The
//! decrypted stream is then relayed by a helper thread to one end of a Unix
//! socket pair, and the caller reads and writes plaintext on the other end
//! with ordinary descriptor calls. Either side closing ends the relay.

use crate::{NetError, NetResult, default_provider};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;

fn invalid(message: impl Into<String>) -> NetError {
    NetError::new("net-certificate", message)
}

/// Builds a server configuration from a PEM certificate chain (leaf first)
/// and a PEM private key (PKCS#8, PKCS#1 or SEC1).
pub fn tls_server_config(cert_chain_pem: &[u8], key_pem: &[u8]) -> NetResult<Arc<ServerConfig>> {
    let chain: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut &cert_chain_pem[..])
        .collect::<Result<_, _>>()
        .map_err(|error| invalid(format!("certificate chain is not PEM: {error}")))?;
    if chain.is_empty() {
        return Err(invalid("certificate chain holds no CERTIFICATE block"));
    }
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut &key_pem[..])
        .map_err(|error| invalid(format!("private key is not PEM: {error}")))?
        .ok_or_else(|| invalid("key holds no PRIVATE KEY block"))?;
    let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| invalid(error.to_string()))?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|error| invalid(format!("certificate and key do not form a server identity: {error}")))?;
    Ok(Arc::new(config))
}

/// Completes a server handshake on `connection` within `timeout` and returns
/// the plaintext end of the relay. The connection is consumed: it is closed
/// when the handshake fails or the relay ends.
pub fn tls_accept(connection: OwnedFd, config: Arc<ServerConfig>, timeout: Duration) -> NetResult<OwnedFd> {
    let mut socket = TcpStream::from(connection);
    let io_error = |error: io::Error| NetError::from_io("net-io", error);
    socket.set_nonblocking(false).map_err(io_error)?;
    socket.set_read_timeout(Some(timeout)).map_err(io_error)?;
    socket.set_write_timeout(Some(timeout)).map_err(io_error)?;
    let mut session =
        ServerConnection::new(config).map_err(|error| NetError::new("net-tls", error.to_string()))?;
    while session.is_handshaking() {
        match session.complete_io(&mut socket) {
            Ok((0, 0)) if session.is_handshaking() => {
                return Err(NetError::new("net-tls", "peer closed the connection during the TLS handshake"));
            }
            Ok(_) => {}
            Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                return Err(NetError::new("net-tls-timeout", "TLS handshake did not finish within the timeout"));
            }
            Err(error) => return Err(NetError::new("net-tls", error.to_string())),
        }
    }
    socket.set_read_timeout(None).map_err(io_error)?;
    socket.set_write_timeout(None).map_err(io_error)?;
    let (local, remote) = UnixStream::pair().map_err(io_error)?;
    std::thread::Builder::new()
        .name("xsh-tls-relay".into())
        .stack_size(256 * 1024)
        .spawn(move || relay(session, socket, remote))
        .map_err(io_error)?;
    Ok(OwnedFd::from(local))
}

/// Moves bytes both ways until both directions have ended. The peer's
/// close_notify or EOF shuts the plaintext socket for writing, so the caller
/// reads end of stream; the caller's EOF sends close_notify and shuts the TCP
/// socket for writing.
fn relay(mut session: ServerConnection, mut socket: TcpStream, mut plain: UnixStream) {
    let mut peer_open = true;
    let mut caller_open = true;
    let mut buffer = vec![0_u8; 16 * 1024];
    while peer_open || caller_open {
        if flush(&mut session, &mut socket).is_err() {
            return;
        }
        let mut polls = [
            libc::pollfd { fd: socket.as_raw_fd(), events: if peer_open { libc::POLLIN } else { 0 }, revents: 0 },
            libc::pollfd { fd: plain.as_raw_fd(), events: if caller_open { libc::POLLIN } else { 0 }, revents: 0 },
        ];
        // SAFETY: the array holds two initialised pollfd records.
        let ready = unsafe { libc::poll(polls.as_mut_ptr(), 2, -1) };
        if ready < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        if peer_open && polls[0].revents != 0 {
            match session.read_tls(&mut socket) {
                Ok(0) => peer_open = false,
                Ok(_) => {
                    if session.process_new_packets().is_err() {
                        let _ = flush(&mut session, &mut socket);
                        return;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => peer_open = false,
            }
            loop {
                match session.reader().read(&mut buffer) {
                    Ok(0) => {
                        peer_open = false;
                        break;
                    }
                    Ok(count) => {
                        if plain.write_all(&buffer[..count]).is_err() {
                            caller_open = false;
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        peer_open = false;
                        break;
                    }
                }
            }
            if !peer_open {
                let _ = plain.shutdown(Shutdown::Write);
            }
        }
        if caller_open && polls[1].revents != 0 {
            match plain.read(&mut buffer) {
                Ok(0) | Err(_) => {
                    caller_open = false;
                    session.send_close_notify();
                    let _ = flush(&mut session, &mut socket);
                    let _ = socket.shutdown(Shutdown::Write);
                }
                Ok(count) => {
                    if session.writer().write_all(&buffer[..count]).is_err() {
                        return;
                    }
                }
            }
        }
    }
    let _ = flush(&mut session, &mut socket);
}

fn flush(session: &mut ServerConnection, socket: &mut TcpStream) -> io::Result<()> {
    while session.wants_write() {
        session.write_tls(socket)?;
    }
    Ok(())
}
