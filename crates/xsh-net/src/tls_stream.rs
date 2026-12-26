use super::{
    Arc, CertificateDer, Duration, NetAgentKey, NetError, NetResult, Path, PathBuf, Read, ServerName, Write,
    default_provider, fs, hardware_error, io, tls_config_for_key, trust,
};
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject;
use rustls::client::Resumption;
use rustls::{ClientConnection, Connection, ServerConfig, ServerConnection};
use std::net::{Shutdown, TcpStream};

/// The TLS protocol version a server is limited to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TlsVersion {
    Tls12,
    Tls13,
}

/// A certificate chain and the private key of its first certificate, ready to
/// serve TLS handshakes.
pub struct TlsServerCredentials(Arc<ServerConfig>);

impl std::fmt::Debug for TlsServerCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("TlsServerCredentials").finish_non_exhaustive()
    }
}

impl TlsServerCredentials {
    /// Reads a PEM certificate chain, leaf first, and the PEM private key of
    /// the leaf. A file that cannot be read, holds no usable item, or a key
    /// that does not match the leaf fails with `net-credentials`. `version`
    /// limits the handshake to one protocol version; without it the client
    /// chooses between TLS 1.2 and TLS 1.3. `alpn` are the application
    /// protocols to agree on one of, most wanted first.
    pub fn load(cert_chain: &Path, key: &Path, version: Option<TlsVersion>, alpn: Vec<Vec<u8>>) -> NetResult<Self> {
        graviola_cpu::require().map_err(hardware_error)?;
        let chain = CertificateDer::pem_slice_iter(&read_pem(cert_chain)?)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| credentials_error(cert_chain, error))?;
        if chain.is_empty() {
            return Err(credentials_error(cert_chain, "no certificate in the PEM file"));
        }
        let private_key = PrivateKeyDer::from_pem_slice(&read_pem(key)?)
            .map_err(|error| credentials_error(key, error))?;
        let versions = match version {
            Some(TlsVersion::Tls12) => &[&rustls::version::TLS12][..],
            Some(TlsVersion::Tls13) => &[&rustls::version::TLS13][..],
            None => rustls::DEFAULT_VERSIONS,
        };
        let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(versions)
            .map_err(|error| NetError::new("net-tls", error.to_string()))?
            .with_no_client_auth()
            .with_single_cert(chain, private_key)
            .map_err(|error| {
                NetError::new(
                    "net-credentials",
                    format!("{} with {}: {error}", cert_chain.display(), key.display()),
                )
            })?;
        // Every handshake builds its own configuration, so no ticket could
        // ever be redeemed, and unread tickets make a closing client reset.
        config.send_tls13_tickets = 0;
        config.alpn_protocols = alpn;
        Ok(Self(Arc::new(config)))
    }

    /// Takes the server side of `socket`, which must be nonblocking.
    pub fn accept(&self, socket: TcpStream) -> NetResult<TlsStream> {
        let connection = ServerConnection::new(Arc::clone(&self.0))
            .map_err(|error| NetError::new("net-tls", error.to_string()))?;
        Ok(TlsStream { connection: connection.into(), socket, write_closed: false })
    }
}

/// Which certificates a client accepts from the server it connects to.
#[derive(Clone, Debug)]
pub struct TlsClientTrust {
    /// The only roots to trust, in place of the system's.
    pub ca_certificate: Option<PathBuf>,
    /// The `SSL_CERT_FILE` of the caller's environment.
    pub system_ca_file: Option<PathBuf>,
}

/// Takes the client side of `socket`, which must be nonblocking and connected
/// to the server that `server_name`, a host name or an IP address, identifies.
/// Certificates are checked as for an HTTPS request.
pub fn tls_connect(socket: TcpStream, server_name: &str, trust: TlsClientTrust, alpn: Vec<Vec<u8>>) -> NetResult<TlsStream> {
    let name = ServerName::try_from(server_name.to_string())
        .map_err(|error| NetError::new("net-tls", format!("{server_name}: {error}")))?;
    let key = NetAgentKey {
        pool: String::new(),
        tls_verify: true,
        ca_certificate: trust.ca_certificate,
        system_ca_file: trust.system_ca_file,
        proxy: crate::ProxyEnvironment::default(),
        max_idle_per_host: 0,
        idle_timeout: Duration::ZERO,
    };
    let guard = Arc::new(trust::TrustGuard::new(&key)?);
    let mut config = tls_config_for_key(&key, Arc::clone(&guard))?;
    guard.check()?;
    // Every session builds its own configuration, so no ticket could be used.
    config.resumption = Resumption::disabled();
    config.alpn_protocols = alpn;
    let connection = ClientConnection::new(Arc::new(config), name)
        .map_err(|error| NetError::new("net-tls", error.to_string()))?;
    Ok(TlsStream { connection: connection.into(), socket, write_closed: false })
}

/// Classifies a failed client handshake: `net-certificate` when the server's
/// certificate was rejected, `net-tls` for any other protocol failure and
/// `net-io` for a failure of the socket.
pub fn client_handshake_error(error: &io::Error) -> NetError {
    let kind = match super::rustls_failure(error) {
        Some(rustls::Error::InvalidCertificate(_)) => "net-certificate",
        Some(_) => "net-tls",
        None => "net-io",
    };
    NetError::new(kind, error.to_string())
}

fn read_pem(path: &Path) -> NetResult<Vec<u8>> {
    fs::read(path).map_err(|error| credentials_error(path, error))
}

fn credentials_error(path: &Path, error: impl std::fmt::Display) -> NetError {
    NetError::new("net-credentials", format!("{}: {error}", path.display()))
}

/// How far one nonblocking TLS call got.
#[derive(Debug, Eq, PartialEq)]
pub enum TlsStep<T> {
    Done(T),
    /// Call again once the socket is readable.
    WantRead,
    /// Call again once the socket is writable.
    WantWrite,
}

/// Either side of a TLS session over a nonblocking socket. No call blocks,
/// so the caller owns waiting, deadlines and cancellation. Dropping an
/// established session tries once to tell the peer it ended.
pub struct TlsStream {
    connection: Connection,
    socket: TcpStream,
    write_closed: bool,
}

impl std::fmt::Debug for TlsStream {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("TlsStream").field("socket", &self.socket).finish_non_exhaustive()
    }
}

/// Keeps rustls on `send`. `TcpStream::write_vectored` is `writev`, which
/// raises SIGPIPE on a closed peer where `send` returns an error.
struct SendOnly<'a>(&'a TcpStream);

impl Write for SendOnly<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl TlsStream {
    pub fn socket(&self) -> &TcpStream {
        &self.socket
    }

    /// The application protocol the handshake agreed on.
    pub fn alpn(&self) -> Option<&[u8]> {
        self.connection.alpn_protocol()
    }

    /// Advances the handshake. A peer that leaves before it ends fails with
    /// `UnexpectedEof`, and a TLS protocol failure with `InvalidData`.
    pub fn handshake(&mut self) -> io::Result<TlsStep<()>> {
        loop {
            if !self.flush()? {
                return Ok(TlsStep::WantWrite);
            }
            if !self.connection.is_handshaking() {
                return Ok(TlsStep::Done(()));
            }
            match self.receive_records() {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(TlsStep::WantRead),
                Err(error) => return Err(error),
            }
        }
    }

    /// Receives into `buffer`. `Done(0)` means the peer ended the session; a
    /// socket that closes without ending it fails with `UnexpectedEof`.
    pub fn recv(&mut self, buffer: &mut [u8]) -> io::Result<TlsStep<usize>> {
        loop {
            match self.connection.reader().read(buffer) {
                Ok(count) => return Ok(TlsStep::Done(count)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error),
            }
            self.flush()?;
            match self.receive_records() {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(TlsStep::WantRead),
                Err(error) => return Err(error),
            }
        }
    }

    /// Sends `data` from `sent` on, advancing `sent` over what the session
    /// took. `Done` means the host accepted every record.
    pub fn send(&mut self, data: &[u8], sent: &mut usize) -> io::Result<TlsStep<()>> {
        if self.write_closed {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the write side is shut down"));
        }
        loop {
            if !self.flush()? {
                return Ok(TlsStep::WantWrite);
            }
            if *sent == data.len() {
                return Ok(TlsStep::Done(()));
            }
            match self.connection.writer().write(&data[*sent..])? {
                0 => return Err(io::ErrorKind::WriteZero.into()),
                count => *sent += count,
            }
        }
    }

    /// Sends the start of `data` and returns how much of it the session took.
    /// The host may not have accepted all of that yet: the next call on the
    /// session goes on with it.
    pub fn send_some(&mut self, data: &[u8]) -> io::Result<TlsStep<usize>> {
        if self.write_closed {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the write side is shut down"));
        }
        if !self.flush()? {
            return Ok(TlsStep::WantWrite);
        }
        let count = self.connection.writer().write(data)?;
        self.flush()?;
        Ok(TlsStep::Done(count))
    }

    /// Whether `recv` has something to report without reading the socket.
    pub fn has_unread(&self) -> bool {
        !self.connection.wants_read()
    }

    /// Ends the session and then the socket in the directions `how` names.
    pub fn shutdown(&mut self, how: Shutdown) -> io::Result<TlsStep<()>> {
        if how != Shutdown::Read {
            self.close_session();
            if !self.flush()? {
                return Ok(TlsStep::WantWrite);
            }
        }
        self.socket.shutdown(how)?;
        Ok(TlsStep::Done(()))
    }

    fn close_session(&mut self) {
        if !self.write_closed {
            self.connection.send_close_notify();
            self.write_closed = true;
        }
    }

    /// Whether every queued record reached the socket.
    pub fn flush(&mut self) -> io::Result<bool> {
        while self.connection.wants_write() {
            match self.connection.write_tls(&mut SendOnly(&self.socket)) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }

    fn receive_records(&mut self) -> io::Result<usize> {
        let count = loop {
            match self.connection.read_tls(&mut &self.socket) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                result => break result?,
            }
        };
        if let Err(error) = self.connection.process_new_packets() {
            // The alert that names the failure is best effort: the peer may
            // already be gone, and the protocol error is what to report.
            let _ = self.flush();
            return Err(io::Error::new(io::ErrorKind::InvalidData, error));
        }
        Ok(count)
    }
}

impl Drop for TlsStream {
    fn drop(&mut self) {
        if !self.connection.is_handshaking() && !self.write_closed {
            self.close_session();
            // A drop cannot wait or report, and the socket closes either way.
            let _ = self.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{ClientConfig, ProtocolVersion, RootCertStore, StreamOwned};
    use std::net::TcpListener;
    use std::thread;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/tests/fixtures/http-tls").join(name)
    }

    /// Runs `client` over an established session and returns what the server
    /// receives after the bytes `ping`, once the client is done with it.
    fn receive_after_ping(
        version: Option<TlsVersion>,
        client: impl FnOnce(StreamOwned<ClientConnection, TcpStream>) + Send + 'static,
    ) -> io::Result<TlsStep<usize>> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let peer = thread::spawn(move || {
            let mut roots = RootCertStore::empty();
            for certificate in CertificateDer::pem_slice_iter(&fs::read(fixture("ca.pem")).unwrap()) {
                roots.add(certificate.unwrap()).unwrap();
            }
            let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth();
            let name = ServerName::try_from("localhost").unwrap();
            let session = ClientConnection::new(Arc::new(config), name).unwrap();
            let mut stream = StreamOwned::new(session, TcpStream::connect(address).unwrap());
            stream.write_all(b"ping").unwrap();
            client(stream);
        });
        let (socket, _) = listener.accept().unwrap();
        socket.set_nonblocking(true).unwrap();
        let credentials = TlsServerCredentials::load(&fixture("leaf.pem"), &fixture("leaf.key"), version, Vec::new()).unwrap();
        let mut server = credentials.accept(socket).unwrap();
        while server.handshake().unwrap() != TlsStep::Done(()) {
            thread::yield_now();
        }
        let mut receive = || loop {
            let mut buffer = [0; 16];
            match server.recv(&mut buffer) {
                Ok(TlsStep::Done(count)) => break Ok(TlsStep::Done(count)),
                Ok(_) => thread::yield_now(),
                Err(error) => break Err(error),
            }
        };
        assert_eq!(receive().unwrap(), TlsStep::Done(4));
        peer.join().unwrap();
        receive()
    }

    #[test]
    fn a_pinned_version_is_the_one_the_client_negotiates() {
        for (pinned, negotiated) in [
            (Some(TlsVersion::Tls12), ProtocolVersion::TLSv1_2),
            (Some(TlsVersion::Tls13), ProtocolVersion::TLSv1_3),
            (None, ProtocolVersion::TLSv1_3),
        ] {
            let end = receive_after_ping(pinned, move |mut stream| {
                assert_eq!(stream.conn.protocol_version(), Some(negotiated));
                stream.conn.send_close_notify();
                stream.flush().unwrap();
            });
            assert_eq!(end.unwrap(), TlsStep::Done(0));
        }
    }

    #[test]
    fn a_session_the_peer_ended_reads_as_the_end_of_the_stream() {
        let end = receive_after_ping(None, |mut stream| {
            stream.conn.send_close_notify();
            stream.flush().unwrap();
        });
        assert_eq!(end.unwrap(), TlsStep::Done(0));
    }

    #[test]
    fn a_socket_closed_without_ending_the_session_is_an_error() {
        let end = receive_after_ping(None, drop);
        assert_eq!(end.map_err(|error| error.kind()), Err(io::ErrorKind::UnexpectedEof));
    }
}
