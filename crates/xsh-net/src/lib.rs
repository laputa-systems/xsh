use async_executor::Executor;
use async_io::Async;
use crossbeam_channel::RecvTimeoutError;
use h12tiny_client::{
    Client as H12Client, Connector as H12Connector, Error as H12Error, ErrorKind as H12ErrorKind,
    Protocol as H12Protocol, RequestOptions as H12RequestOptions, TcpConnected, TcpDialFuture, TcpDialer,
};
use hickory_proto::op::{Header, Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use hickory_proto::serialize::binary::{BinDecodable, BinDecoder};
use http::{Request, Response};
use http::header::{HeaderValue, PROXY_AUTHORIZATION, USER_AGENT};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use rustc_hash::FxHashSet;
use rustix::fd::OwnedFd;
use rustix::net as rnet;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use rustls_graviola::default_provider;
use std::ffi::{CStr, CString};
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod http2;
mod proxy;
mod public_address;
mod request_head;
mod response_stream;
mod rooted_download;
mod runtime;
mod tls_stream;
mod trust;
mod url;

pub use http2::{Http2Event, Http2Refusal, Http2Session, Http2Step, Http2Transport, http2_not_agreed};
pub use proxy::ProxyEnvironment;
pub use request_head::{RequestHead, parse_request_head};
pub use response_stream::{BodyRead, ResponseStream};
pub use self::url::{ParsedUrl, parse_url};
pub use runtime::{
    NetOperation, NetOperationMetrics, NetProtocol, NetRuntimeOwner, NetRuntimeSnapshot,
    NetRuntimeState, receive_any,
};
pub use tls_stream::{
    TlsClientTrust, TlsServerCredentials, TlsStep, TlsStream, TlsVersion, client_handshake_error, tls_connect,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetError {
    pub kind: String,
    pub message: String,
    /// The HTTP status of a `net-status` failure.
    pub status: Option<u16>,
}

impl NetError {
    fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            status: None,
        }
    }

    /// A response whose status the request asked to treat as a failure.
    fn http_status(response: &Response<Incoming>) -> Self {
        let status = response.status().as_u16();
        let reason = response_reason(response);
        let mut message = format!("HTTP status {status}");
        if !reason.is_empty() {
            message.push(' ');
            message.push_str(&reason);
        }
        Self {
            status: Some(status),
            ..Self::new("net-status", message)
        }
    }

    fn from_io(prefix: &'static str, error: io::Error) -> Self {
        Self::new(prefix, error.to_string())
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for NetError {}

pub type NetResult<T> = Result<T, NetError>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddressFamily {
    Any,
    V4,
    V6,
}

impl AddressFamily {
    pub fn from_name(name: &str) -> NetResult<Self> {
        match name {
            "any" | "Any" | "ANY" => Ok(Self::Any),
            "4" | "v4" | "V4" | "ipv4" | "IPv4" | "IPV4" => Ok(Self::V4),
            "6" | "v6" | "V6" | "ipv6" | "IPv6" | "IPV6" => Ok(Self::V6),
            _ => Err(NetError::new(
                "dns-family",
                "family must be `any`, `ipv4`, or `ipv6`",
            )),
        }
    }

    fn keeps(self, addr: IpAddr) -> bool {
        matches!(
            (self, addr),
            (Self::Any, _) | (Self::V4, IpAddr::V4(_)) | (Self::V6, IpAddr::V6(_))
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DnsRecord {
    pub name: String,
    pub record: String,
    pub value: String,
    pub ttl: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostAddress {
    pub name: String,
    pub family: String,
    pub addr: String,
}

pub fn lookup(
    name: &str,
    record: &str,
    server: &str,
    timeout: Duration,
) -> NetResult<Vec<DnsRecord>> {
    validate_name(name)?;
    let record = DnsRecordKind::from_name(record)?;
    if !server.is_empty() {
        return lookup_dns_server(name, record, server, timeout);
    }
    let family = record.family();
    let addrs = resolve_socket_addrs(name, 0, family, Some(timeout))?;
    let mut seen = FxHashSet::default();
    let mut records = Vec::new();
    for addr in addrs {
        let ip = addr.ip();
        if seen.insert(ip) {
            records.push(dns_record(name, record.name(), &ip.to_string(), 0));
        }
    }
    if records.is_empty() {
        Err(NetError::new("dns-not-found", "no records found"))
    } else {
        Ok(records)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DnsRecordKind {
    A,
    Aaaa,
}

impl DnsRecordKind {
    fn from_name(name: &str) -> NetResult<Self> {
        match name.to_ascii_uppercase().as_str() {
            "A" => Ok(Self::A),
            "AAAA" => Ok(Self::Aaaa),
            _ => Err(NetError::new("dns-record", "record must be `A` or `AAAA`")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::Aaaa => "AAAA",
        }
    }

    fn family(self) -> AddressFamily {
        match self {
            Self::A => AddressFamily::V4,
            Self::Aaaa => AddressFamily::V6,
        }
    }

    fn qtype(self) -> RecordType {
        match self {
            Self::A => RecordType::A,
            Self::Aaaa => RecordType::AAAA,
        }
    }
}

fn lookup_dns_server(
    name: &str,
    record: DnsRecordKind,
    server: &str,
    timeout: Duration,
) -> NetResult<Vec<DnsRecord>> {
    let server = parse_dns_server(server)?;
    let id = dns_query_id(name, record, server);
    let mut message = Message::new(id, MessageType::Query, OpCode::Query);
    message.metadata.recursion_desired = true;
    message.queries.push(Query::query(dns_query_name(name)?, record.qtype()));
    let packet = message.to_vec().map_err(|error| NetError::new("dns-name", error.to_string()))?;

    let bind_addr = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket =
        UdpSocket::bind(bind_addr).map_err(|error| NetError::from_io("dns-server", error))?;
    socket
        .set_read_timeout(Some(timeout))
        .map_err(|error| NetError::from_io("dns-server", error))?;
    socket
        .set_write_timeout(Some(timeout))
        .map_err(|error| NetError::from_io("dns-server", error))?;
    socket.send_to(&packet, server).map_err(dns_timeout_error)?;

    let mut response = [0_u8; 1232];
    let (len, peer) = socket.recv_from(&mut response).map_err(dns_timeout_error)?;
    if peer != server {
        return Err(NetError::new(
            "dns-response",
            "DNS response came from a different server",
        ));
    }
    parse_dns_response(&response[..len], id, &message.queries[0], name, record)
}

fn parse_dns_server(server: &str) -> NetResult<SocketAddr> {
    validate_name(server)?;
    if let Ok(addr) = server.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(ip) = server.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, 53));
    }
    let has_port = server
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .is_some();
    let target = if has_port {
        server.to_string()
    } else {
        format!("{server}:53")
    };
    target
        .to_socket_addrs()
        .map_err(|error| NetError::from_io("dns-server", error))?
        .next()
        .ok_or_else(|| NetError::new("dns-server", "no server addresses found"))
}

fn dns_query_id(name: &str, record: DnsRecordKind, server: SocketAddr) -> u16 {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    u16::from(record.qtype()).hash(&mut hasher);
    server.hash(&mut hasher);
    std::process::id().hash(&mut hasher);
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        now.as_nanos().hash(&mut hasher);
    }
    hasher.finish() as u16
}

fn dns_query_name(name: &str) -> NetResult<Name> {
    let name = name.trim_end_matches('.');
    if name.is_empty() {
        return Err(NetError::new("dns-name", "name cannot be empty"));
    }
    if name.len() > 253 {
        return Err(NetError::new("dns-name", "DNS name is too long"));
    }
    for label in name.split('.') {
        if label.is_empty() {
            return Err(NetError::new("dns-name", "DNS label cannot be empty"));
        }
        if label.len() > 63 {
            return Err(NetError::new("dns-name", "DNS label is too long"));
        }
    }
    Name::from_labels(name.split('.').map(str::as_bytes))
        .map_err(|error| NetError::new("dns-name", error.to_string()))
}

fn parse_dns_response(
    response: &[u8],
    id: u16,
    query: &Query,
    requested_name: &str,
    record: DnsRecordKind,
) -> NetResult<Vec<DnsRecord>> {
    let mut decoder = BinDecoder::new(response);
    let invalid = |error: hickory_proto::serialize::binary::DecodeError| {
        NetError::new("dns-response", error.to_string())
    };
    let header = Header::read(&mut decoder).map_err(invalid)?;
    if header.id != id {
        return Err(NetError::new("dns-response", "DNS response ID mismatch"));
    }
    if header.message_type != MessageType::Response || header.op_code != OpCode::Query {
        return Err(NetError::new("dns-response", "expected a DNS query response"));
    }
    if header.truncation {
        return Err(NetError::new("dns-truncated", "truncated DNS response"));
    }
    match header.response_code {
        ResponseCode::NoError => {}
        ResponseCode::NXDomain => return Err(NetError::new("dns-not-found", "no records found")),
        ResponseCode::ServFail => return Err(NetError::new("dns-server", "DNS server failure")),
        code => {
            return Err(NetError::new(
                "dns-response",
                format!("DNS response code {}", u16::from(code)),
            ));
        }
    }
    if header.counts.queries != 1 || Query::read(&mut decoder).map_err(invalid)? != *query {
        return Err(NetError::new("dns-response", "DNS response question mismatch"));
    }

    let mut records = Vec::new();
    for _ in 0..header.counts.answers {
        let answer = Record::read(&mut decoder).map_err(invalid)?;
        if answer.dns_class != DNSClass::IN {
            continue;
        }
        let value = match (record, answer.data) {
            (DnsRecordKind::A, RData::A(ip)) => ip.0.to_string(),
            (DnsRecordKind::Aaaa, RData::AAAA(ip)) => ip.0.to_string(),
            _ => continue,
        };
        let name = if answer.name.is_root() {
            requested_name.to_owned()
        } else {
            answer.name.iter().map(String::from_utf8_lossy).collect::<Vec<_>>().join(".")
        };
        records.push(dns_record(&name, record.name(), &value, i64::from(answer.ttl)));
    }
    if records.is_empty() {
        Err(NetError::new("dns-not-found", "no records found"))
    } else {
        Ok(records)
    }
}

pub fn resolve_host(name: &str, family: AddressFamily) -> NetResult<Vec<HostAddress>> {
    validate_name(name)?;
    let addrs = resolve_socket_addrs(name, 0, family, None)?;
    let mut seen = FxHashSet::default();
    let mut records = Vec::new();
    for addr in addrs {
        let ip = addr.ip();
        if seen.insert(ip) {
            let family = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
            records.push(HostAddress {
                name: name.to_string(),
                family: family.to_string(),
                addr: ip.to_string(),
            });
        }
    }
    if records.is_empty() {
        Err(NetError::new("dns-not-found", "no addresses found"))
    } else {
        Ok(records)
    }
}

pub fn reverse(addr: &str) -> NetResult<Vec<String>> {
    let ip = addr
        .parse::<IpAddr>()
        .map_err(|_| NetError::new("dns-address", "invalid IP address"))?;
    let name = reverse_lookup(ip)?;
    Ok(vec![name])
}

pub fn nameservers() -> NetResult<Vec<String>> {
    let text = std::fs::read_to_string("/etc/resolv.conf")
        .map_err(|error| NetError::from_io("dns-nameservers", error))?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let line = line.split('#').next().unwrap_or("").trim();
            let mut parts = line.split_whitespace();
            if parts.next()? != "nameserver" {
                return None;
            }
            parts.next().map(str::to_string)
        })
        .collect())
}

pub fn resolve_socket_addrs(
    host: &str,
    port: u16,
    family: AddressFamily,
    timeout: Option<Duration>,
) -> NetResult<Vec<SocketAddr>> {
    validate_name(host)?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return if family.keeps(ip) {
            Ok(vec![SocketAddr::new(ip, port)])
        } else {
            Err(NetError::new("dns-not-found", "no addresses found"))
        };
    }

    let resolved = match timeout {
        Some(timeout) => resolve_with_timeout(host.to_string(), port, timeout)?,
        None => (host, port)
            .to_socket_addrs()
            .map_err(dns_io_error)?
            .collect(),
    };
    let addrs = resolved
        .into_iter()
        .filter(|addr| family.keeps(addr.ip()))
        .collect::<Vec<_>>();
    if addrs.is_empty() {
        Err(NetError::new("dns-not-found", "no addresses found"))
    } else {
        Ok(addrs)
    }
}

fn resolve_with_timeout(host: String, port: u16, timeout: Duration) -> NetResult<Vec<SocketAddr>> {
    let (tx, rx) = crossbeam_channel::bounded(1);
    thread::spawn(move || {
        let result = (host.as_str(), port)
            .to_socket_addrs()
            .map(|iter| iter.collect::<Vec<_>>());
        let _ = tx.send(result);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(addrs)) => Ok(addrs),
        Ok(Err(error)) => Err(dns_io_error(error)),
        Err(RecvTimeoutError::Timeout) => Err(NetError::new("dns-timeout", "DNS lookup timed out")),
        Err(RecvTimeoutError::Disconnected) => {
            Err(NetError::new("dns", "DNS lookup worker stopped"))
        }
    }
}

async fn async_resolve_socket_addrs(
    host: String,
    port: u16,
    family: AddressFamily,
) -> NetResult<Vec<SocketAddr>> {
    validate_name(&host)?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return if family.keeps(ip) {
            Ok(vec![SocketAddr::new(ip, port)])
        } else {
            Err(NetError::new("dns-not-found", "no addresses found"))
        };
    }

    let resolved = async_net::resolve((host, port))
        .await
        .map_err(dns_io_error)?;
    let addrs = resolved
        .into_iter()
        .filter(|addr| family.keeps(addr.ip()))
        .collect::<Vec<_>>();
    if addrs.is_empty() {
        Err(NetError::new("dns-not-found", "no addresses found"))
    } else {
        Ok(addrs)
    }
}

fn reverse_lookup(ip: IpAddr) -> NetResult<String> {
    let mut host = vec![0 as libc::c_char; 1025];
    let flags = libc::NI_NAMEREQD;
    let result = match ip {
        IpAddr::V4(ip) => {
            let mut sockaddr: libc::sockaddr_in = unsafe { std::mem::zeroed() };
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "openbsd",
                target_os = "netbsd"
            ))]
            {
                sockaddr.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
            };
            sockaddr.sin_family = libc::AF_INET as libc::sa_family_t;
            sockaddr.sin_port = 0;
            sockaddr.sin_addr = libc::in_addr {
                s_addr: u32::from_be_bytes(ip.octets()).to_be(),
            };
            unsafe {
                libc::getnameinfo(
                    (&sockaddr as *const libc::sockaddr_in).cast::<libc::sockaddr>(),
                    std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
                    host.as_mut_ptr(),
                    host.len() as libc::socklen_t,
                    std::ptr::null_mut(),
                    0,
                    flags,
                )
            }
        }
        IpAddr::V6(ip) => {
            let mut sockaddr: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "openbsd",
                target_os = "netbsd"
            ))]
            {
                sockaddr.sin6_len = std::mem::size_of::<libc::sockaddr_in6>() as u8;
            };
            sockaddr.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            sockaddr.sin6_port = 0;
            sockaddr.sin6_flowinfo = 0;
            sockaddr.sin6_addr = libc::in6_addr {
                s6_addr: ip.octets(),
            };
            sockaddr.sin6_scope_id = 0;
            unsafe {
                libc::getnameinfo(
                    (&sockaddr as *const libc::sockaddr_in6).cast::<libc::sockaddr>(),
                    std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
                    host.as_mut_ptr(),
                    host.len() as libc::socklen_t,
                    std::ptr::null_mut(),
                    0,
                    flags,
                )
            }
        }
    };
    if result != 0 {
        let message = unsafe { CStr::from_ptr(libc::gai_strerror(result)) }
            .to_string_lossy()
            .into_owned();
        return Err(NetError::new("dns-reverse", message));
    }
    let name = unsafe { CStr::from_ptr(host.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    Ok(name)
}

fn validate_name(name: &str) -> NetResult<()> {
    if name.is_empty() {
        return Err(NetError::new("dns-name", "name cannot be empty"));
    }
    CString::new(name)
        .map(|_| ())
        .map_err(|_| NetError::new("dns-name", "name cannot contain NUL"))
}

fn dns_record(name: &str, record: &str, value: &str, ttl: i64) -> DnsRecord {
    DnsRecord {
        name: name.to_string(),
        record: record.to_string(),
        value: value.to_string(),
        ttl,
    }
}

fn dns_io_error(error: io::Error) -> NetError {
    let kind = match error.kind() {
        io::ErrorKind::TimedOut => "dns-timeout",
        io::ErrorKind::NotFound => "dns-not-found",
        _ => "dns-lookup",
    };
    NetError::new(kind, error.to_string())
}

fn dns_timeout_error(error: io::Error) -> NetError {
    match error.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            NetError::new("dns-timeout", error.to_string())
        }
        _ => dns_io_error(error),
    }
}

#[derive(Clone)]
pub struct NetAgent {
    h1_client: GuardedClient,
    auto_client: GuardedClient,
}

impl std::fmt::Debug for NetAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetAgent").finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct NetAgentKey {
    pub pool: String,
    pub tls_verify: bool,
    /// A CA file the caller asked for by name; it must be readable when the
    /// agent is built.
    pub ca_certificate: Option<PathBuf>,
    /// The `SSL_CERT_FILE` of the caller's environment. It only names where
    /// the system trust store lives. HTTPS requests snapshot the file and reject
    /// later changes until the client is recreated. Plain HTTP does not read it.
    pub system_ca_file: Option<PathBuf>,
    /// The proxy settings of the caller's environment.
    pub proxy: ProxyEnvironment,
    /// Connect to addresses of the public Internet only. It is part of the key
    /// so that no such call reuses a connection made without the check.
    pub public_only: bool,
    pub max_idle_per_host: usize,
    pub idle_timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct NetPoolOptions {
    pub max_idle_per_host: usize,
    pub idle_timeout: Duration,
}

impl Default for NetPoolOptions {
    fn default() -> Self {
        Self {
            max_idle_per_host: 8,
            idle_timeout: Duration::from_secs(90),
        }
    }
}

/// What a request does with a redirect response it will not follow: one that
/// arrives after `redirects` redirects were followed, or one with no
/// `Location` header.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RedirectLimit {
    /// Fail with `net-redirect`. This is the default.
    Error,
    /// Return the redirect response itself, with its `Location` header, as the
    /// result of the request.
    Return,
}

#[derive(Clone, Debug)]
pub struct NetRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<NetHeader>,
    pub body: NetBody,
    pub timeout: Option<Duration>,
    pub dns_timeout: Option<Duration>,
    pub connect_timeout: Option<Duration>,
    pub tls_timeout: Option<Duration>,
    pub headers_timeout: Option<Duration>,
    pub body_idle_timeout: Option<Duration>,
    pub redirects: usize,
    pub redirect_limit: RedirectLimit,
    pub fail_status: bool,
    pub max_body_bytes: u64,
    /// Cut a response body that exceeds `max_body_bytes` at the limit and
    /// report it in `NetResponse::truncated`, instead of failing.
    pub truncate_body: bool,
}

#[derive(Clone, Debug)]
pub struct NetDownload {
    pub url: String,
    pub dest: PathBuf,
    pub headers: Vec<NetHeader>,
    pub timeout: Option<Duration>,
    pub dns_timeout: Option<Duration>,
    pub connect_timeout: Option<Duration>,
    pub tls_timeout: Option<Duration>,
    pub headers_timeout: Option<Duration>,
    pub body_idle_timeout: Option<Duration>,
    pub redirects: usize,
    pub redirect_limit: RedirectLimit,
    pub fail_status: bool,
    pub max_body_bytes: Option<u64>,
    pub atomic: bool,
    pub overwrite: bool,
}

#[derive(Clone, Debug)]
pub struct NetUpload {
    pub method: String,
    pub url: String,
    pub source: PathBuf,
    pub headers: Vec<NetHeader>,
    pub timeout: Option<Duration>,
    pub dns_timeout: Option<Duration>,
    pub connect_timeout: Option<Duration>,
    pub tls_timeout: Option<Duration>,
    pub headers_timeout: Option<Duration>,
    pub body_idle_timeout: Option<Duration>,
    pub redirects: usize,
    pub redirect_limit: RedirectLimit,
    pub fail_status: bool,
    pub max_body_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetHeader {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug)]
pub enum NetBody {
    Empty,
    Bytes(Vec<u8>),
    File(PathBuf),
}

#[derive(Clone, Debug)]
pub struct NetCallOptions {
    pub pool: String,
    pub tls_verify: bool,
    pub ca_certificate: Option<PathBuf>,
    pub system_ca_file: Option<PathBuf>,
    pub proxy: ProxyEnvironment,
    pub public_only: bool,
}

#[derive(Clone, Debug)]
pub struct NetResponse {
    pub status: i64,
    pub reason: String,
    pub bytes: i64,
    pub headers: Vec<NetHeader>,
    /// The URL the request was submitted with.
    pub url: String,
    /// The URL the response came from: the last URL requested after
    /// following redirects.
    pub effective_url: String,
    /// How many redirects were followed to reach the response.
    pub redirect_count: i64,
    pub body: Option<Vec<u8>>,
    /// The body was cut at `max_body_bytes` under `truncate_body`.
    pub truncated: bool,
}

/// Validates every certificate in a PEM root bundle without reading files or changing trust.
pub fn validate_root_bundle(pem: &[u8]) -> NetResult<()> {
    trust::parse_root_bundle(pem).map(|_| ())
}

/// Validates request fields that never require transport or file I/O.
///
/// Evaluator adapters call this before starting the lazy network driver so a
/// malformed request cannot allocate a thread or consume scheduler capacity.
pub fn validate_request(request: &NetRequest) -> NetResult<()> {
    validate_url(&request.url)?;
    validate_method(&request.method, false)?;
    validate_headers(&request.headers)?;
    Ok(())
}

/// Validates a download before the transport runtime is initialized.
pub fn validate_download(download: &NetDownload) -> NetResult<()> {
    validate_url(&download.url)?;
    validate_headers(&download.headers)
}

/// Validates an upload before the transport runtime is initialized.
pub fn validate_upload(upload: &NetUpload) -> NetResult<()> {
    validate_url(&upload.url)?;
    validate_method(&upload.method, true)?;
    validate_headers(&upload.headers)
}

pub fn make_agent(key: &NetAgentKey, executor: Arc<Executor<'static>>) -> NetResult<NetAgent> {
    agent_that_admits(key.public_only.then_some(public_address::is_public), key, executor)
}

fn agent_that_admits(
    admits: Option<AddressCheck>,
    key: &NetAgentKey,
    executor: Arc<Executor<'static>>,
) -> NetResult<NetAgent> {
    let trust = Arc::new(trust::TrustGuard::new(key)?);
    let tls_config = tls_config_for_key(key, Arc::clone(&trust))?;
    let proxy = Arc::new(key.proxy.clone());
    let h1_client = h12_client(
        Arc::clone(&executor),
        tls_config.clone(),
        Arc::clone(&trust),
        Arc::clone(&proxy),
        admits,
        key.max_idle_per_host,
        key.idle_timeout,
        true,
    );
    let auto_client = h12_client(
        Arc::clone(&executor),
        tls_config.clone(),
        Arc::clone(&trust),
        Arc::clone(&proxy),
        admits,
        key.max_idle_per_host,
        key.idle_timeout,
        false,
    );
    Ok(NetAgent {
        h1_client,
        auto_client,
    })
}

#[derive(Clone)]
struct GuardedClient {
    inner: H12Client<Full<Bytes>>,
    trust: Arc<trust::TrustGuard>,
    proxy: Arc<ProxyEnvironment>,
    admits: Option<AddressCheck>,
    executor: Arc<Executor<'static>>,
}

/// Whether a request may connect to an address.
type AddressCheck = fn(IpAddr) -> bool;

fn unchecked_by_proxy() -> NetError {
    NetError::new("net-private-address", "a proxy resolves the name, so public_only cannot check its address")
}

fn h12_client(
    executor: Arc<Executor<'static>>,
    mut tls_config: ClientConfig,
    trust: Arc<trust::TrustGuard>,
    proxy: Arc<ProxyEnvironment>,
    admits: Option<AddressCheck>,
    max_idle_per_host: usize,
    idle_timeout: Duration,
    http1_only: bool,
) -> GuardedClient {
    if !http1_only {
        tls_config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    }
    let connector = H12Connector::builder()
        .tcp_dialer(ResolvedTcpDialer { proxy: Arc::clone(&proxy), admits })
        .tls_config(tls_config)
        .build();
    let mut builder = H12Client::builder(h12_executor(Arc::clone(&executor)));
    builder.connector(connector);
    if let Some(limit) = NonZeroUsize::new(max_idle_per_host) {
        builder.pool_max_idle_per_host(limit);
    } else {
        builder.disable_pool();
    }
    builder.pool_idle_timeout(idle_timeout).expect("validated pool idle timeout");
    if http1_only {
        builder.protocol(H12Protocol::Http1Only);
    }
    GuardedClient { inner: builder.build(), trust, proxy, admits, executor }
}

type H12Task = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

#[derive(Clone)]
struct H12Executor(Arc<Executor<'static>>);

impl hyper::rt::Executor<H12Task> for H12Executor {
    fn execute(&self, future: H12Task) {
        self.0.spawn(future).detach();
    }
}

fn h12_executor(executor: Arc<Executor<'static>>) -> H12Executor {
    H12Executor(executor)
}

struct ResolvedTcpDialer {
    proxy: Arc<ProxyEnvironment>,
    admits: Option<AddressCheck>,
}

impl TcpDialer for ResolvedTcpDialer {
    fn connect(&self, origin: http::Uri, options: H12RequestOptions) -> TcpDialFuture {
        let environment = Arc::clone(&self.proxy);
        let admits = self.admits;
        Box::pin(async move {
            let host = origin
                .host()
                .ok_or_else(|| -> h12tiny_client::DialError {
                    Box::new(NetError::new("net-url", "URL must include a host"))
                })?
                .strip_prefix('[')
                .and_then(|host| host.strip_suffix(']'))
                .unwrap_or_else(|| origin.host().expect("host was checked above"))
                .to_string();
            let port = match origin.scheme_str() {
                Some("http") => origin.port_u16().unwrap_or(80),
                Some("https") => origin.port_u16().unwrap_or(443),
                Some(_) => {
                    return Err(Box::new(NetError::new(
                        "net-scheme",
                        "URL scheme must be http or https",
                    )) as _);
                }
                None => {
                    return Err(
                        Box::new(NetError::new("net-url", "URL must include a scheme")) as _,
                    );
                }
            };
            // An `http` request through a proxy never gets here: `h12_send`
            // forwards it.
            let proxy = if origin.scheme_str() == Some("https") {
                environment.proxy_for("https", &host)
            } else {
                Ok(None)
            };
            let stream = match proxy {
                Ok(Some(_)) if admits.is_some() => Err(unchecked_by_proxy()),
                Ok(Some(proxy)) => proxy.tunnel(&host, port, options).await,
                Ok(None) => proxy::dial(host, port, admits, options.dns_timeout(), options.connect_timeout()).await,
                Err(error) => Err(error),
            }
            .map_err(|error| -> h12tiny_client::DialError { Box::new(error) })?;
            let local_addr = stream.get_ref().local_addr().ok();
            let peer_addr = stream.get_ref().peer_addr().ok();
            Ok(TcpConnected::new(stream).with_addresses(local_addr, peer_addr))
        })
    }
}

async fn async_connect_resolved_tcp(
    addrs: Vec<SocketAddr>,
) -> io::Result<Async<std::net::TcpStream>> {
    let mut last_error = None;
    for addr in addrs {
        let family = match addr {
            SocketAddr::V4(_) => rnet::AddressFamily::INET,
            SocketAddr::V6(_) => rnet::AddressFamily::INET6,
        };
        let socket = rnet::socket_with(family, rnet::SocketType::STREAM, tcp_socket_flags(), None)?;
        configure_tcp_socket(&socket)?;
        // Without this a request over a new TLS session waits for the server to
        // acknowledge the handshake, which it may delay by about 40 ms.
        rnet::sockopt::set_tcp_nodelay(&socket, true)?;
        match rnet::connect(&socket, &addr) {
            Ok(()) => match Async::new(std::net::TcpStream::from(socket)) {
                Ok(stream) => return Ok(stream),
                Err(error) => last_error = Some(error),
            },
            Err(error) if connect_is_pending(&error.into()) => {
                let stream = match Async::new(std::net::TcpStream::from(socket)) {
                    Ok(stream) => stream,
                    Err(error) => {
                        last_error = Some(error);
                        continue;
                    }
                };
                stream.writable().await?;
                match stream.get_ref().take_error()? {
                    Some(error) => last_error = Some(error),
                    None => return Ok(stream),
                }
            }
            Err(error) => last_error = Some(error.into()),
        }
    }
    Err(last_error.unwrap_or_else(|| io::Error::other("dns-not-found: no addresses found")))
}

#[cfg(not(target_vendor = "apple"))]
fn tcp_socket_flags() -> rnet::SocketFlags {
    rnet::SocketFlags::CLOEXEC | rnet::SocketFlags::NONBLOCK
}

#[cfg(target_vendor = "apple")]
fn tcp_socket_flags() -> rnet::SocketFlags {
    rnet::SocketFlags::empty()
}

#[cfg(not(target_vendor = "apple"))]
fn configure_tcp_socket(_socket: &OwnedFd) -> io::Result<()> {
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn configure_tcp_socket(socket: &OwnedFd) -> io::Result<()> {
    rustix::io::ioctl_fioclex(socket)?;
    rustix::io::ioctl_fionbio(socket, true)?;
    Ok(())
}

fn connect_is_pending(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock
        || matches!(
            error.raw_os_error(),
            Some(libc::EINPROGRESS | libc::EALREADY | libc::EWOULDBLOCK)
        )
}

/// Maps a transport failure to a machine-readable kind. A failure our own
/// connector produced keeps the kind it chose; the rest is classified by what
/// h12tiny reports. A TLS failure is `net-certificate` only when the peer's
/// certificate was rejected, so a caller can tell an untrusted server from a
/// server that does not speak TLS.
fn h12_error(error: H12Error) -> NetError {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&error);
    while let Some(error) = source {
        if let Some(error) = error.downcast_ref::<NetError>() {
            return error.clone();
        }
        source = error.source();
    }
    let tls = rustls_failure(&error);
    let kind = match error.kind() {
        H12ErrorKind::UnsupportedScheme => "net-scheme",
        H12ErrorKind::AbsoluteUriRequired => "net-url",
        H12ErrorKind::DnsTimeout => "net-dns-timeout",
        H12ErrorKind::ConnectTimeout => "net-connect-timeout",
        H12ErrorKind::TlsTimeout => "net-tls-timeout",
        H12ErrorKind::HeadersTimeout => "net-headers-timeout",
        H12ErrorKind::Tls if matches!(tls, Some(rustls::Error::InvalidCertificate(_))) => "net-certificate",
        H12ErrorKind::Tls | H12ErrorKind::Alpn => "net-tls",
        H12ErrorKind::Connect => "net-connect",
        H12ErrorKind::SendRequest => "net-empty-reply",
        H12ErrorKind::Handshake | H12ErrorKind::Canceled => "net-io",
        H12ErrorKind::UnsupportedMethod | H12ErrorKind::UnsupportedVersion => "net-request",
        H12ErrorKind::ProtocolUnavailable => "net-protocol",
        _ => "net-io",
    };
    let message = match tls {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    };
    NetError::new(kind, message)
}

/// The rustls error behind a TLS failure. The
/// handshake error reaches us as an `io::Error` wrapping the rustls error, and
/// `io::Error::source` skips that wrapper, so the wrapped error is inspected
/// explicitly.
fn rustls_failure<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<&'a rustls::Error> {
    let mut source = Some(error);
    while let Some(error) = source {
        if let Some(failure) = error.downcast_ref::<rustls::Error>() {
            return Some(failure);
        }
        if let Some(failure) = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
            .and_then(|inner| rustls_failure(inner))
        {
            return Some(failure);
        }
        source = error.source();
    }
    None
}

fn h12_request(request: &HttpRequest) -> NetResult<Request<Full<Bytes>>> {
    let mut builder = Request::builder()
        .method(request.method.as_str())
        .uri(request.url.absolute());
    let mut has_content_length = false;
    for header in &request.headers {
        if header.name.eq_ignore_ascii_case("content-length") {
            has_content_length = true;
        }
        builder = builder.header(&header.name, &header.value);
    }
    if !request.body.is_empty() && !has_content_length {
        builder = builder.header("Content-Length", request.body.len());
    }
    if let Some(headers) = builder.headers_mut() {
        headers.entry(USER_AGENT)
            .or_insert(HeaderValue::from_static(concat!("xsh/", env!("CARGO_PKG_VERSION"))));
    }
    builder
        .body(Full::new(Bytes::copy_from_slice(&request.body)))
        .map_err(|error| NetError::new("net-request", error.to_string()))
}

async fn h12_send(
    client: &GuardedClient,
    request: &HttpRequest,
    config: &RequestConfig,
) -> NetResult<Response<Incoming>> {
    let https = request.url.scheme == "https";
    if https {
        client.trust.check()?;
    }
    let mut outgoing = h12_request(request)?;
    if !https && let Some(proxy) = client.proxy.proxy_for("http", &request.url.host)? {
        if client.admits.is_some() {
            return Err(unchecked_by_proxy());
        }
        return proxy.forward(&request.url, outgoing, config, &client.executor).await;
    }
    // From here on the server reads the headers itself, through a tunnel or not,
    // so what the caller meant for the proxy stays here.
    if client.proxy.serves(&request.url.scheme) {
        outgoing.headers_mut().remove(PROXY_AUTHORIZATION);
    }
    client.inner
        .request_with_options(outgoing, h12_request_options(config))
        .await
        .map_err(|error| {
            if request.url.scheme == "https"
                && let Err(trust_error) = client.trust.check() { return trust_error; }
            h12_error(error)
        })
}

fn h12_request_options(config: &RequestConfig) -> H12RequestOptions {
    let mut options = H12RequestOptions::new();
    if let Some(timeout) = phase_timeout(config, config.dns_timeout) {
        options = options.with_dns_timeout(timeout).expect("validated DNS timeout");
    }
    if let Some(timeout) = phase_timeout(config, config.connect_timeout) {
        options = options.with_connect_timeout(timeout).expect("validated connect timeout");
    }
    if let Some(timeout) = phase_timeout(config, config.tls_timeout) {
        options = options.with_tls_timeout(timeout).expect("validated TLS timeout");
    }
    if let Some(timeout) = phase_timeout(config, config.headers_timeout) {
        options = options.with_headers_timeout(timeout).expect("validated headers timeout");
    }
    options
}

/// The XSH total deadline has deterministic precedence over a simultaneous
/// h12tiny phase timer. Leaving a phase unset when the remaining total budget
/// is no larger lets the outer total-deadline race report `net-timeout`.
fn phase_timeout(config: &RequestConfig, phase_timeout: Option<Duration>) -> Option<Duration> {
    let phase_timeout = phase_timeout?;
    match remaining_total_timeout(config) {
        Some(remaining) if remaining <= phase_timeout => None,
        None if config.total_deadline.is_some() => None,
        _ => Some(phase_timeout),
    }
}

fn response_reason<B>(response: &Response<B>) -> String {
    let phrase = response.extensions().get::<hyper::ext::ReasonPhrase>();
    let Some(phrase) = phrase.filter(|reason| !reason.as_bytes().is_empty()) else {
        return response.status().canonical_reason().unwrap_or_default().to_owned();
    };
    let mut text = String::new();
    for &byte in phrase.as_bytes() {
        match byte {
            b' '..=b'~' => text.push(char::from(byte)),
            _ => text.extend(byte.escape_ascii().map(char::from)),
        }
    }
    text
}

/// A header value as text. A server may send any byte above 0x7F; one that is
/// not part of UTF-8 text is shown as `\xNN`, as in a reason phrase.
fn header_text(value: &HeaderValue) -> String {
    let mut text = String::new();
    for chunk in value.as_bytes().utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().escape_ascii().map(char::from));
    }
    text
}

fn response_headers(response: &Response<Incoming>) -> Vec<NetHeader> {
    response
        .headers()
        .iter()
        .map(|(name, value)| NetHeader {
            name: response_header_name(name.as_str()),
            value: header_text(value),
        })
        .collect()
}

async fn h12_collect_response(
    response: Response<Incoming>,
    max_body_bytes: u64,
    config: &RequestConfig,
) -> NetResult<HttpResponse> {
    let status = response.status().as_u16();
    let reason = response_reason(&response);
    let headers = response_headers(&response);
    let mut body = response.into_body();
    let mut bytes = Vec::new();
    let mut truncated = false;
    while let Some(frame) = next_response_frame(&mut body, config).await? {
        let frame = frame.map_err(|error| NetError::new("net-io", error.to_string()))?;
        if let Ok(data) = frame.into_data() {
            let total = (bytes.len() as u64).saturating_add(data.len() as u64);
            if total > max_body_bytes {
                if !config.truncate_body {
                    return Err(NetError::new(
                        "net-body-limit",
                        format!("response body exceeds {max_body_bytes} bytes"),
                    ));
                }
                let room = max_body_bytes.saturating_sub(bytes.len() as u64) as usize;
                bytes.extend_from_slice(&data[..room]);
                truncated = true;
                break;
            }
            bytes.extend_from_slice(&data);
        }
    }
    Ok(HttpResponse {
        status,
        reason,
        headers,
        body: bytes,
        effective_url: String::new(),
        redirects: 0,
        truncated,
    })
}

async fn h12_discard_response(
    response: Response<Incoming>,
    config: &RequestConfig,
) -> NetResult<()> {
    let mut body = response.into_body();
    while let Some(frame) = next_response_frame(&mut body, config).await? {
        frame.map_err(|error| NetError::new("net-io", error.to_string()))?;
    }
    Ok(())
}

async fn next_response_frame(
    body: &mut Incoming,
    config: &RequestConfig,
) -> NetResult<Option<Result<hyper::body::Frame<Bytes>, hyper::Error>>> {
    let total_timeout = match remaining_total_timeout(config) {
        Some(remaining) => Some(remaining),
        None if config.total_deadline.is_some() => {
            return Err(NetError::new("net-timeout", "request timed out"));
        }
        None => None,
    };
    let (timeout, kind, message) = match (total_timeout, config.body_idle_timeout) {
        (Some(total), Some(body_idle)) if total <= body_idle => {
            (Some(total), "net-timeout", "request timed out")
        }
        (_, Some(body_idle)) => (
            Some(body_idle),
            "net-body-idle-timeout",
            "response body was idle for too long",
        ),
        (Some(total), None) => (Some(total), "net-timeout", "request timed out"),
        (None, None) => (None, "net-timeout", "request timed out"),
    };
    async_with_timeout_kind(timeout, kind, message, async { Ok(body.frame().await) }).await
}

fn response_header_name(name: &str) -> String {
    name.split('-')
        .map(|part| {
            let mut characters = part.chars();
            let Some(first) = characters.next() else {
                return String::new();
            };
            format!("{}{}", first.to_ascii_uppercase(), characters.as_str())
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// The outcome of looking at one response while following redirects.
enum RedirectStep {
    /// The response is the result of the request.
    Final,
    /// A redirect the request may not follow, handed back under
    /// `RedirectLimit::Return`.
    Returned,
    /// Request this URL next.
    Follow(UrlParts),
}

/// Decides what a response means for a request that follows up to
/// `config.redirects` redirects, `followed` of which are already behind it.
fn redirect_step(
    status: u16,
    location: Option<&str>,
    base: &UrlParts,
    followed: usize,
    config: &RequestConfig,
) -> NetResult<RedirectStep> {
    if !is_redirect(status) {
        return Ok(RedirectStep::Final);
    }
    let returns = config.redirect_limit == RedirectLimit::Return;
    let Some(location) = location else {
        if returns {
            return Ok(RedirectStep::Returned);
        }
        return Err(NetError::new(
            "net-redirect",
            "redirect missing Location header",
        ));
    };
    if followed >= config.redirects {
        if returns {
            return Ok(RedirectStep::Returned);
        }
        return Err(NetError::new("net-redirect", "too many redirects"));
    }
    Ok(RedirectStep::Follow(redirect_url(base, location)?))
}

fn location_header(response: &Response<Incoming>) -> Option<String> {
    response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

/// Turns a followed redirect into the next request. A 301 or 302 answer to a
/// POST, and a 303 answer to anything but HEAD, is requested with GET and no
/// body, as curl does; 307 and 308 repeat the method and body. Credentials and
/// an explicit Host header are dropped when the target is another origin, so
/// they cannot leak to or misname a different server.
fn follow_redirect(request: &mut HttpRequest, status: u16, target: UrlParts) {
    let rewrite = match status {
        301 | 302 => request.method == "POST",
        303 => request.method != "HEAD" && request.method != "GET",
        _ => false,
    };
    if rewrite {
        request.method = "GET".to_string();
        request.body.clear();
        request.headers.retain(|header| {
            !["content-length", "content-type", "content-encoding", "transfer-encoding"]
                .iter()
                .any(|name| header.name.eq_ignore_ascii_case(name))
        });
    }
    let same_origin = request.url.scheme == target.scheme
        && request.url.host == target.host
        && request.url.port == target.port;
    if !same_origin {
        request.headers.retain(|header| {
            !["host", "authorization", "proxy-authorization", "cookie"]
                .iter()
                .any(|name| header.name.eq_ignore_ascii_case(name))
        });
    }
    request.url = target;
}

/// Sends `request`, following redirects, until a response is the result of the
/// request. Returns it with the number of redirects followed and leaves the
/// request that produced it in `request`.
async fn final_response(
    client: &GuardedClient,
    request: &mut HttpRequest,
    config: &RequestConfig,
) -> NetResult<(Response<Incoming>, usize)> {
    let mut followed = 0_usize;
    loop {
        let response = h12_send(client, request, config).await?;
        let status = response.status().as_u16();
        let location = location_header(&response);
        let step = redirect_step(status, location.as_deref(), &request.url, followed, config)?;
        if let RedirectStep::Follow(target) = step {
            h12_discard_response(response, config).await?;
            follow_redirect(request, status, target);
            followed += 1;
            continue;
        }
        if config.fail_status
            && matches!(step, RedirectStep::Final)
            && !(200..300).contains(&status)
        {
            return Err(NetError::http_status(&response));
        }
        return Ok((response, followed));
    }
}

async fn h12_request_with_redirects(
    client: &GuardedClient,
    mut request: HttpRequest,
    config: &RequestConfig,
    max_body_bytes: u64,
) -> NetResult<HttpResponse> {
    let (response, followed) = final_response(client, &mut request, config).await?;
    let mut response = h12_collect_response(response, max_body_bytes, config).await?;
    response.effective_url = request.url.absolute();
    response.redirects = followed;
    Ok(response)
}

async fn h12_response_record(
    client: &GuardedClient,
    request: HttpRequest,
    config: &RequestConfig,
    max_body_bytes: u64,
    url: &str,
    include_body: bool,
) -> NetResult<NetResponse> {
    let response = h12_request_with_redirects(client, request, config, max_body_bytes).await?;
    response_record(response, max_body_bytes, url, include_body)
}

async fn h12_write_download_response(
    runtime: &runtime::NetRuntime,
    response: Response<Incoming>,
    output: DownloadSink,
    limit: u64,
    config: &RequestConfig,
) -> NetResult<NetResponse> {
    let status = response.status().as_u16() as i64;
    let reason = response_reason(&response);
    let headers = response_headers(&response);
    let output_to_open = output.clone();
    runtime.run_file(move || output_to_open.acquire()).await?;
    let mut body = response.into_body();
    let mut bytes = 0_u64;
    while let Some(frame) = next_response_frame(&mut body, config).await? {
        let frame = frame.map_err(|error| NetError::new("net-io", error.to_string()))?;
        if let Ok(data) = frame.into_data() {
            bytes = bytes.saturating_add(data.len() as u64);
            if bytes > limit {
                return Err(NetError::new(
                    "net-body-limit",
                    format!("response body exceeds {limit} bytes"),
                ));
            }
            let output = output.clone();
            let data = data.to_vec();
            runtime
                .run_file(move || output.append(&data))
                .await?;
        }
    }
    Ok(NetResponse {
        status,
        reason,
        bytes: bytes as i64,
        headers,
        url: String::new(),
        effective_url: String::new(),
        redirect_count: 0,
        body: None,
        truncated: false,
    })
}

async fn h12_download_with_redirects(
    runtime: &runtime::NetRuntime,
    client: &GuardedClient,
    request: HttpRequest,
    config: &RequestConfig,
    download: &NetDownload,
    output: DownloadSink,
) -> NetResult<NetResponse> {
    let mut request = request;
    let (response, followed) = final_response(client, &mut request, config).await?;
    let response = h12_write_download_response(
        runtime,
        response,
        output,
        download.max_body_bytes.unwrap_or(u64::MAX),
        config,
    )
    .await?;
    Ok(NetResponse {
        url: download.url.clone(),
        effective_url: request.url.absolute(),
        redirect_count: followed as i64,
        ..response
    })
}

async fn async_with_timeout<T>(
    timeout: Option<Duration>,
    request: impl Future<Output = NetResult<T>>,
) -> NetResult<T> {
    async_with_timeout_kind(timeout, "net-timeout", "request timed out", request).await
}

async fn async_with_timeout_kind<T>(
    timeout: Option<Duration>,
    kind: &'static str,
    message: &'static str,
    request: impl Future<Output = NetResult<T>>,
) -> NetResult<T> {
    match timeout {
        Some(timeout) => {
            futures_lite::future::race(request, async move {
                async_io::Timer::after(timeout).await;
                Err(NetError::new(kind, message))
            })
            .await
        }
        None => request.await,
    }
}

async fn async_with_total_timeout<T>(
    timeout: Option<Duration>,
    accepted_at: Instant,
    operation: impl Future<Output = NetResult<T>>,
) -> NetResult<T> {
    let Some(timeout) = timeout else {
        return operation.await;
    };
    let Some(remaining) = timeout.checked_sub(accepted_at.elapsed()) else {
        return Err(NetError::new("net-timeout", "request timed out"));
    };
    async_with_timeout(Some(remaining), operation).await
}

async fn run_request(
    agent: &NetAgent,
    request: NetRequest,
    protocol: runtime::NetProtocol,
    accepted_at: Instant,
) -> NetResult<NetResponse> {
    validate_url(&request.url)?;
    let config = request_config(&request, accepted_at);
    let client = match protocol {
        runtime::NetProtocol::Http1 => &agent.h1_client,
        runtime::NetProtocol::Auto => &agent.auto_client,
    };
    async_with_total_timeout(config.timeout, accepted_at, async {
        let max_body_bytes = request.max_body_bytes;
        let url = request.url.clone();
        let http_request = request_builder(&request)?;
        h12_response_record(client, http_request, &config, max_body_bytes, &url, true).await
    })
    .await
}

async fn run_download(
    runtime: &runtime::NetRuntime,
    agent: &NetAgent,
    download: NetDownload,
    output: DownloadSink,
    protocol: runtime::NetProtocol,
    accepted_at: Instant,
) -> NetResult<NetResponse> {
    validate_url(&download.url)?;
    let request = NetRequest {
        method: "GET".to_string(),
        url: download.url.clone(),
        headers: download.headers.clone(),
        body: NetBody::Empty,
        timeout: download.timeout,
        dns_timeout: download.dns_timeout,
        connect_timeout: download.connect_timeout,
        tls_timeout: download.tls_timeout,
        headers_timeout: download.headers_timeout,
        body_idle_timeout: download.body_idle_timeout,
        redirects: download.redirects,
        redirect_limit: download.redirect_limit,
        fail_status: download.fail_status,
        max_body_bytes: download.max_body_bytes.unwrap_or(u64::MAX),
        truncate_body: false,
    };
    let config = request_config(&request, accepted_at);
    let client = match protocol {
        runtime::NetProtocol::Http1 => &agent.h1_client,
        runtime::NetProtocol::Auto => &agent.auto_client,
    };
    async_with_total_timeout(config.timeout, accepted_at, async {
        let request = request_builder(&request)?;
        h12_download_with_redirects(runtime, client, request, &config, &download, output).await
    })
    .await
}

async fn run_upload(
    agent: &NetAgent,
    upload: NetUpload,
    body: Vec<u8>,
    accepted_at: Instant,
) -> NetResult<NetResponse> {
    validate_url(&upload.url)?;
    validate_method(&upload.method, true)?;
    async_with_total_timeout(upload.timeout, accepted_at, async {
        let mut request = NetRequest {
            method: upload.method,
            url: upload.url.clone(),
            headers: upload.headers,
            body: NetBody::Bytes(body),
            timeout: upload.timeout,
            dns_timeout: upload.dns_timeout,
            connect_timeout: upload.connect_timeout,
            tls_timeout: upload.tls_timeout,
            headers_timeout: upload.headers_timeout,
            body_idle_timeout: upload.body_idle_timeout,
            redirects: upload.redirects,
            redirect_limit: upload.redirect_limit,
            fail_status: upload.fail_status,
            max_body_bytes: upload.max_body_bytes,
            truncate_body: false,
        };
        if !request
            .headers
            .iter()
            .any(|header| header.name.eq_ignore_ascii_case("content-length"))
        {
            request.headers.push(NetHeader {
                name: "Content-Length".to_string(),
                value: request_body_bytes(&request.body)?.len().to_string(),
            });
        }
        let config = request_config(&request, accepted_at);
        let max_body_bytes = request.max_body_bytes;
        let url = request.url.clone();
        let request = request_builder(&request)?;
        h12_response_record(
            &agent.h1_client,
            request,
            &config,
            max_body_bytes,
            &url,
            false,
        )
        .await
    })
    .await
}

fn request_builder(request: &NetRequest) -> NetResult<HttpRequest> {
    validate_request(request)?;
    Ok(HttpRequest {
        method: request.method.clone(),
        url: UrlParts::parse(&request.url)?,
        headers: request.headers.clone(),
        body: request_body_bytes(&request.body)?,
    })
}

fn request_body_bytes(body: &NetBody) -> NetResult<Vec<u8>> {
    match body {
        NetBody::Empty => Ok(Vec::new()),
        NetBody::Bytes(bytes) => Ok(bytes.clone()),
        NetBody::File(_) => Err(NetError::new(
            "net-runtime",
            "file-backed request body reached transport without file preparation",
        )),
    }
}

fn open_regular_source(path: &Path, kind: &'static str) -> NetResult<File> {
    let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path)
        .map_err(|error| NetError::from_io(kind, error))?;
    require_regular_file(&file, kind)?;
    Ok(file)
}

fn require_regular_file(file: &File, kind: &'static str) -> NetResult<()> {
    let metadata = file.metadata().map_err(|error| NetError::from_io(kind, error))?;
    if !metadata.is_file() {
        return Err(NetError::new(kind, "network file must be a regular file"));
    }
    Ok(())
}

fn clear_nonblocking(file: &File) -> NetResult<()> {
    let fd = file.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) } < 0 {
        return Err(NetError::from_io("net-write", io::Error::last_os_error()));
    }
    Ok(())
}

fn read_source_file(path: &Path, kind: &'static str, canceled: impl Fn() -> bool) -> NetResult<Vec<u8>> {
    let mut file = open_regular_source(path, kind)?;
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if canceled() {
            return Err(NetError::new("net-canceled", "network file operation canceled"));
        }
        let count = file.read(&mut buffer).map_err(|error| NetError::from_io("net-body-file", error))?;
        if count == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

#[derive(Clone)]
enum DownloadSink {
    Ambient(Arc<DownloadOutput>),
    Rooted(Arc<rooted_download::RootedDownload>),
}

impl DownloadSink {
    fn acquire(&self) -> NetResult<()> {
        match self {
            Self::Ambient(output) => output.acquire(),
            Self::Rooted(output) => output.prepare(),
        }
    }

    fn append(&self, data: &[u8]) -> NetResult<()> {
        match self {
            Self::Ambient(output) => output.append(data),
            Self::Rooted(output) => output.append(data),
        }
    }

    fn finish(&self, result: NetResult<NetResponse>) -> NetResult<NetResponse> {
        match self {
            Self::Ambient(output) => output.finish(result),
            Self::Rooted(output) => output.finish(result),
        }
    }
}

/// The destination of one download into an ambient path. File commands that
/// run after `finish` have no effect on the file system.
struct DownloadOutput {
    dest: PathBuf,
    overwrite: bool,
    atomic: bool,
    state: Mutex<OutputState>,
}

#[derive(Default)]
struct OutputState {
    file: Option<File>,
    partial: Option<PathBuf>,
    finished: bool,
}

impl DownloadOutput {
    fn new(download: &NetDownload) -> Self {
        Self {
            dest: download.dest.clone(), overwrite: download.overwrite, atomic: download.atomic,
            state: Mutex::default(),
        }
    }

    fn open_state(&self) -> NetResult<std::sync::MutexGuard<'_, OutputState>> {
        let state = self.state.lock().map_err(|_| NetError::new("net-write", "download file lock poisoned"))?;
        if state.finished {
            return Err(NetError::new("net-canceled", "download already finished"));
        }
        Ok(state)
    }

    fn prepare(&self) -> NetResult<()> {
        let mut state = self.open_state()?;
        if !self.overwrite && self.dest.exists() {
            return Err(NetError::new("net-dest", "destination exists"));
        }
        if let Some(parent) = self.dest.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| NetError::from_io("net-dest", error))?;
        }
        if self.atomic {
            let (path, file) = create_download_staging(&self.dest)
                .map_err(|error| NetError::from_io("net-write", error))?;
            state.partial = Some(path);
            state.file = Some(file);
        }
        Ok(())
    }

    fn acquire(&self) -> NetResult<()> {
        let mut state = self.open_state()?;
        if !self.atomic {
            let file = OpenOptions::new().write(true).create(true).create_new(!self.overwrite)
                .custom_flags(libc::O_NONBLOCK).open(&self.dest)
                .map_err(|error| NetError::from_io("net-write", error))?;
            let file_type = file.metadata().map_err(|error| NetError::from_io("net-write", error))?.file_type();
            if file_type.is_char_device() {
                clear_nonblocking(&file)?;
            } else if !file_type.is_file() {
                return Err(NetError::new("net-write", "download destination must be a regular file or character device"));
            } else {
                if self.overwrite {
                    file.set_len(0).map_err(|error| NetError::from_io("net-write", error))?;
                }
                state.partial = Some(self.dest.clone());
            }
            state.file = Some(file);
        }
        Ok(())
    }

    fn append(&self, data: &[u8]) -> NetResult<()> {
        self.open_state()?
            .file.as_mut().ok_or_else(|| NetError::new("net-write", "download output not acquired"))?
            .write_all(data).map_err(|error| NetError::from_io("net-write", error))
    }

    /// Publishes a completed download or removes a partial one before the
    /// result reaches the caller.
    fn finish(&self, result: NetResult<NetResponse>) -> NetResult<NetResponse> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.finished = true;
        state.file = None;
        let Some(partial) = state.partial.take() else {
            return result;
        };
        let result = result.and_then(|response| {
            if self.atomic {
                finalize_atomic_download(&partial, &self.dest, self.overwrite)?;
            }
            Ok(response)
        });
        if result.is_err() {
            let _ = fs::remove_file(&partial);
        }
        result
    }
}

fn finalize_atomic_download(output: &Path, destination: &Path, overwrite: bool) -> NetResult<()> {
    if overwrite {
        fs::rename(output, destination).map_err(|error| NetError::from_io("net-rename", error))
    } else {
        fs::hard_link(output, destination).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                NetError::new("net-dest", "destination exists")
            } else {
                NetError::from_io("net-rename", error)
            }
        })?;
        fs::remove_file(output).map_err(|error| NetError::from_io("net-rename", error))
    }
}

fn request_config(request: &NetRequest, accepted_at: Instant) -> RequestConfig {
    RequestConfig {
        timeout: request.timeout,
        total_deadline: request
            .timeout
            .and_then(|timeout| accepted_at.checked_add(timeout)),
        dns_timeout: request.dns_timeout,
        connect_timeout: request.connect_timeout,
        tls_timeout: request.tls_timeout,
        headers_timeout: request.headers_timeout,
        body_idle_timeout: request.body_idle_timeout,
        redirects: request.redirects,
        redirect_limit: request.redirect_limit,
        fail_status: request.fail_status,
        truncate_body: request.truncate_body,
    }
}

fn response_record(
    response: HttpResponse,
    max_body_bytes: u64,
    url: &str,
    include_body: bool,
) -> NetResult<NetResponse> {
    let status = response.status as i64;
    let reason = response.reason;
    let headers = response.headers;
    let body = limited_body(response.body, max_body_bytes)?;
    let bytes = body.len() as i64;
    Ok(NetResponse {
        status,
        reason,
        bytes,
        headers,
        url: url.to_string(),
        effective_url: response.effective_url,
        redirect_count: response.redirects as i64,
        body: include_body.then_some(body),
        truncated: response.truncated,
    })
}

fn limited_body(body: Vec<u8>, limit: u64) -> NetResult<Vec<u8>> {
    if body.len() as u64 > limit {
        return Err(NetError::new(
            "net-body-limit",
            "response body exceeds limit",
        ));
    }
    Ok(body)
}

fn validate_url(url: &str) -> NetResult<()> {
    UrlParts::parse(url).map(|_| ())
}

fn validate_method(method: &str, upload: bool) -> NetResult<()> {
    let allowed = if upload {
        matches!(method, "POST" | "PUT" | "PATCH" | "DELETE")
    } else {
        matches!(method, "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE")
    };
    if allowed {
        Ok(())
    } else {
        Err(NetError::new("net-method", "unsupported HTTP method"))
    }
}

fn validate_headers(headers: &[NetHeader]) -> NetResult<()> {
    for header in headers {
        if header.name.trim().is_empty() {
            return Err(NetError::new("net-header", "header name cannot be empty"));
        }
    }
    Ok(())
}

fn create_download_staging(dest: &Path) -> io::Result<(PathBuf, File)> {
    let leaf = dest.file_name().unwrap_or_else(|| std::ffi::OsStr::new("download"));
    let parent = dest.parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let prefix = xsh_root::staging::atomic_temp_prefix(leaf);
    let mut builder = xsh_root::staging::atomic_temp_builder(&prefix);
    // DownloadOutput retains ownership of cancellation and publication.
    builder.disable_cleanup(true);
    let staged = xsh_root::staging::create_temp(&builder, parent, |candidate| {
        OpenOptions::new().write(true).create_new(true).open(candidate)
    })?;
    let path = staged.path().to_path_buf();
    Ok((path, staged.into_parts().0))
}

/// Classifies an I/O failure while establishing a connection. Anything that is
/// not a timeout, a name-resolution failure or a TLS problem is a failure to
/// connect: refused, unreachable, or no route.
fn net_transport_error(error: io::Error) -> NetError {
    let message = error.to_string();
    let kind = if matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) {
        "net-timeout"
    } else if message.contains("dns-not-found") {
        "dns-not-found"
    } else if message.contains("dns-timeout") {
        "dns-timeout"
    } else if message.contains("dns-") {
        "dns-lookup"
    } else if message.contains("certificate")
        || message.contains("invalid peer certificate")
        || message.contains("tls")
    {
        "net-tls"
    } else if message.contains("invalid URL") || message.contains("invalid uri") {
        "net-url"
    } else {
        "net-connect"
    };
    NetError::new(kind, message)
}

fn tls_config_for_key(key: &NetAgentKey, trust: Arc<trust::TrustGuard>) -> NetResult<ClientConfig> {
    graviola_cpu::require().map_err(hardware_error)?;
    let provider = Arc::new(default_provider());
    let builder = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| NetError::new("net-tls", error.to_string()))?;
    let verifier: Arc<dyn ServerCertVerifier> = if !key.tls_verify {
        Arc::new(DisabledVerifier)
    } else if key.ca_certificate.is_some() {
        trust.custom_roots()?;
        Arc::new(LazyTrustRootsVerifier::new(Arc::new(default_provider()), Arc::clone(&trust)))
    } else {
        default_tls_verifier(key.system_ca_file.as_deref(), Arc::clone(&trust))?
    };
    let config = builder.dangerous()
        .with_custom_certificate_verifier(Arc::new(trust::PolicyVerifier { inner: verifier, trust, verification_enabled: key.tls_verify }))
        .with_no_client_auth();
    Ok(config)
}

fn hardware_error(error: graviola_cpu::MissingFeatures) -> NetError {
    NetError::new("net-hardware", error.to_string())
}

fn default_tls_verifier(
    system_ca_file: Option<&Path>,
    trust: Arc<trust::TrustGuard>,
) -> NetResult<Arc<dyn ServerCertVerifier>> {
    graviola_cpu::require().map_err(hardware_error)?;
    #[cfg(target_os = "macos")]
    {
        match system_ca_file {
            Some(_) => Ok(Arc::new(LazyTrustRootsVerifier::new(Arc::new(default_provider()), trust))),
            None => rustls_platform_verifier::Verifier::new(Arc::new(default_provider()))
                .map(|verifier| Arc::new(verifier) as Arc<dyn ServerCertVerifier>)
                .map_err(|error| NetError::new("net-tls", error.to_string())),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = system_ca_file;
        Ok(Arc::new(LazyTrustRootsVerifier::new(Arc::new(default_provider()), trust)))
    }
}

struct LazyTrustRootsVerifier {
    provider: Arc<rustls::crypto::CryptoProvider>,
    trust: Arc<trust::TrustGuard>,
    verifier: std::sync::OnceLock<Result<Arc<dyn ServerCertVerifier>, rustls::Error>>,
}

impl LazyTrustRootsVerifier {
    fn new(
        provider: Arc<rustls::crypto::CryptoProvider>,
        trust: Arc<trust::TrustGuard>,
    ) -> Self {
        Self {
            provider,
            trust,
            verifier: std::sync::OnceLock::new(),
        }
    }

    fn load(&self) -> Result<&Arc<dyn ServerCertVerifier>, rustls::Error> {
        self.verifier
            .get_or_init(|| {
                let roots = self.trust.roots()
                    .map_err(|error| rustls::Error::General(error.message))?;
                let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
                    Arc::new(roots),
                    Arc::clone(&self.provider),
                )
                .build()
                .map_err(|error| rustls::Error::General(error.to_string()))?;
                Ok(verifier as Arc<dyn ServerCertVerifier>)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl std::fmt::Debug for LazyTrustRootsVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LazyTrustRootsVerifier").finish_non_exhaustive()
    }
}

impl ServerCertVerifier for LazyTrustRootsVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.load()?
            .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[derive(Clone, Debug)]
struct RequestConfig {
    timeout: Option<Duration>,
    total_deadline: Option<Instant>,
    dns_timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
    tls_timeout: Option<Duration>,
    headers_timeout: Option<Duration>,
    body_idle_timeout: Option<Duration>,
    redirects: usize,
    redirect_limit: RedirectLimit,
    fail_status: bool,
    truncate_body: bool,
}

fn remaining_total_timeout(config: &RequestConfig) -> Option<Duration> {
    config
        .total_deadline
        .and_then(|deadline| deadline.checked_duration_since(Instant::now()))
}

#[derive(Clone, Debug)]
struct HttpRequest {
    method: String,
    url: UrlParts,
    headers: Vec<NetHeader>,
    body: Vec<u8>,
}

#[derive(Clone, Debug)]
struct HttpResponse {
    status: u16,
    reason: String,
    headers: Vec<NetHeader>,
    body: Vec<u8>,
    effective_url: String,
    redirects: usize,
    truncated: bool,
}

#[derive(Clone, Debug)]
struct UrlParts {
    scheme: String,
    host: String,
    port: u16,
    path: String,
}

impl UrlParts {
    fn parse(url: &str) -> NetResult<Self> {
        let (scheme, rest) = url
            .split_once("://")
            .ok_or_else(|| NetError::new("net-url", "URL must include a scheme"))?;
        if !matches!(scheme, "http" | "https") {
            return Err(NetError::new(
                "net-scheme",
                "URL scheme must be http or https",
            ));
        }
        let (authority, path) = match rest.find(['/', '?', '#']) {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        if authority.is_empty() {
            return Err(NetError::new("net-url", "URL must include a host"));
        }
        let default_port = if scheme == "https" { 443 } else { 80 };
        let (host, port) = parse_authority(authority, default_port)?;
        Ok(Self {
            scheme: scheme.to_string(),
            host,
            port,
            path: path.to_string(),
        })
    }

    fn authority(&self) -> String {
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default_port {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }

    fn absolute(&self) -> String {
        format!("{}://{}{}", self.scheme, self.authority(), self.path)
    }
}

fn parse_authority(authority: &str, default_port: u16) -> NetResult<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, rest) = rest
            .split_once(']')
            .ok_or_else(|| NetError::new("net-url", "invalid IPv6 host"))?;
        let port = if let Some(port) = rest.strip_prefix(':') {
            port.parse::<u16>()
                .map_err(|error| NetError::new("net-url", error.to_string()))?
        } else if rest.is_empty() {
            default_port
        } else {
            return Err(NetError::new("net-url", "invalid URL authority"));
        };
        return Ok((host.to_string(), port));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            let port = port
                .parse::<u16>()
                .map_err(|error| NetError::new("net-url", error.to_string()))?;
            (host, port)
        }
        _ => (authority, default_port),
    };
    if host.is_empty() {
        return Err(NetError::new("net-url", "URL must include a host"));
    }
    Ok((host.to_string(), port))
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn redirect_url(base: &UrlParts, location: &str) -> NetResult<UrlParts> {
    if location.contains("://") {
        return UrlParts::parse(location);
    }
    let path = if location.starts_with('/') {
        location.to_string()
    } else {
        let parent = base
            .path
            .rsplit_once('/')
            .map(|(parent, _)| parent)
            .unwrap_or("");
        format!("{parent}/{location}")
    };
    UrlParts::parse(&format!("{}://{}{}", base.scheme, base.authority(), path))
}

#[derive(Debug)]
struct DisabledVerifier;

impl ServerCertVerifier for DisabledVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA1,
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
            SignatureScheme::ED448,
        ]
    }
}

#[cfg(test)]
mod download_publication_tests {
    use super::*;

    fn directory(name: &str) -> PathBuf {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp")
            .join(format!("xsh-download-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn download(dest: PathBuf, url: String, overwrite: bool, atomic: bool) -> NetDownload {
        NetDownload { url, dest, headers: Vec::new(), timeout: Some(Duration::from_secs(10)),
            dns_timeout: None, connect_timeout: None, tls_timeout: None, headers_timeout: None,
            body_idle_timeout: None, redirects: 1, redirect_limit: RedirectLimit::Error,
            fail_status: false, max_body_bytes: None, atomic, overwrite }
    }

    fn agent(owner: &NetRuntimeOwner) -> NetAgent {
        make_agent(&NetAgentKey { pool: "download-test".into(), tls_verify: false,
            ca_certificate: None, system_ca_file: None, proxy: ProxyEnvironment::default(), public_only: false, max_idle_per_host: 1,
            idle_timeout: Duration::from_secs(1) }, owner.executor()).unwrap()
    }

    #[test]
    fn rooted_download_streams_chunked_loopback_and_cleans_after_limit() {
        use std::net::TcpListener;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("asset");
        let mut owner = NetRuntimeOwner::new().unwrap();
        for limit in [5, 6] {
            fs::write(&dest, b"original").unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                stream.read(&mut request).unwrap();
                stream.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\none\r\n3\r\ntwo\r\n0\r\n\r\n").unwrap();
            });
            let mut spec = download("asset".into(), url, true, true);
            spec.max_body_bytes = Some(limit);
            let op = owner.submit_rooted_download(agent(&owner), spec,
                xsh_root::Root::open(dir.path()).unwrap(), NetProtocol::Http1).unwrap();
            let result = op.receive().unwrap();
            if limit == 6 {
                assert_eq!(result.unwrap().bytes, 6);
                assert_eq!(fs::read(&dest).unwrap(), b"onetwo");
            } else {
                assert_eq!(result.unwrap_err().kind, "net-body-limit");
                assert_eq!(fs::read(&dest).unwrap(), b"original");
            }
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            server.join().unwrap();
        }
    }

    #[test]
    fn rooted_download_terminal_errors_leave_the_original_file() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        for ending in ["cancel", "shutdown", "idle-timeout", "total-timeout"] {
            let dir = tempfile::tempdir().unwrap();
            let dest = dir.path().join("asset");
            fs::write(&dest, b"original").unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", listener.local_addr().unwrap());
            let (ready, started) = mpsc::channel();
            let (release, done) = mpsc::channel();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                stream.read(&mut request).unwrap();
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\npart").unwrap();
                ready.send(()).unwrap();
                done.recv_timeout(Duration::from_secs(10)).unwrap();
            });
            let mut owner = NetRuntimeOwner::new().unwrap();
            let mut spec = download("asset".into(), url, true, true);
            if ending == "idle-timeout" {
                spec.body_idle_timeout = Some(Duration::from_millis(100));
            } else if ending == "total-timeout" {
                spec.timeout = Some(Duration::from_secs(1));
            }
            let op = owner.submit_rooted_download(agent(&owner), spec,
                xsh_root::Root::open(dir.path()).unwrap(), NetProtocol::Http1).unwrap();
            started.recv_timeout(Duration::from_secs(10)).unwrap();
            match ending {
                "cancel" => op.cancel().unwrap(),
                "shutdown" => owner.shutdown(),
                _ => {}
            }
            let error = op.try_receive(Duration::from_secs(5)).unwrap().unwrap().unwrap_err();
            let expected = match ending {
                "idle-timeout" => "net-body-idle-timeout",
                "total-timeout" => "net-timeout",
                _ => "net-canceled",
            };
            assert_eq!(error.kind, expected);
            assert_eq!(fs::read(&dest).unwrap(), b"original");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            release.send(()).unwrap();
            server.join().unwrap();
        }
    }

    #[test]
    fn loopback_destination_created_during_transfer() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        let dir = directory("loopback-race");
        let dest = dir.join("output");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (ready_tx, ready_rx) = mpsc::channel();
        let (go_tx, go_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\ndown").unwrap();
            ready_tx.send(()).unwrap();
            go_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            stream.write_all(b"load").unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_download(agent(&owner), download(dest.clone(), url, false, true), NetProtocol::Http1).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        fs::write(&dest, b"sentinel").unwrap();
        go_tx.send(()).unwrap();
        let err = op.receive().unwrap().unwrap_err();
        assert_eq!(err.kind, "net-dest");
        assert_eq!(fs::read(&dest).unwrap(), b"sentinel");
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn concurrent_downloads_do_not_delete_published_output() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        let dir = directory("concurrent");
        let dest = dir.join("output");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (ready_tx, ready_rx) = mpsc::channel();
        let (first_tx, first_rx) = mpsc::channel();
        let (second_tx, second_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            first.read(&mut request).unwrap();
            ready_tx.send(()).unwrap();
            let (mut second, _) = listener.accept().unwrap();
            second.read(&mut request).unwrap();
            ready_tx.send(()).unwrap();
            first_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            first.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nfirst").unwrap();
            second_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            second.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nsecond").unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let first = owner.submit_download(agent(&owner), download(dest.clone(), url.clone(), true, true), NetProtocol::Http1).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let second = owner.submit_download(agent(&owner), download(dest.clone(), url, true, true), NetProtocol::Http1).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        first_tx.send(()).unwrap();
        first.receive().unwrap().unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"first");
        second_tx.send(()).unwrap();
        second.receive().unwrap().unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"second");
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn canceled_download_removes_its_staging_file() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        let dir = directory("cancel");
        let dest = dir.join("output");
        fs::write(&dest, b"sentinel").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\ndown").unwrap();
            ready_tx.send(()).unwrap();
            done_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_download(agent(&owner), download(dest.clone(), url, true, true), NetProtocol::Http1).unwrap();
        ready_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        op.cancel().unwrap();
        assert_eq!(op.receive().unwrap().unwrap_err().kind, "net-canceled");
        assert_eq!(fs::read(&dest).unwrap(), b"sentinel");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        done_tx.send(()).unwrap();
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn malformed_redirect_does_not_remove_in_place_destination() {
        use std::net::TcpListener;
        let dir = directory("redirect");
        let dest = dir.join("output");
        fs::write(&dest, b"sentinel").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 302 Found\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_download(agent(&owner), download(dest.clone(), url, true, false), NetProtocol::Http1).unwrap();
        assert_eq!(op.receive().unwrap().unwrap_err().kind, "net-redirect");
        assert_eq!(fs::read(&dest).unwrap(), b"sentinel");
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_in_place_download_removes_partial_output() {
        use std::net::TcpListener;
        let dir = directory("in-place-partial");
        let dest = dir.join("output");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\ndown").unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_download(agent(&owner), download(dest.clone(), url, false, false), NetProtocol::Http1).unwrap();
        assert!(op.receive().unwrap().is_err());
        assert!(!dest.exists());
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn destination_created_during_transfer_is_preserved() {
        let dir = directory("no-replace");
        let dest = dir.join("output");
        let (staging, mut file) = create_download_staging(&dest).unwrap();
        file.write_all(b"download").unwrap();
        drop(file);
        fs::write(&dest, b"sentinel").unwrap();
        assert!(finalize_atomic_download(&staging, &dest, false).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"sentinel");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn same_process_downloads_own_distinct_staging_files() {
        let dir = directory("distinct");
        let dest = dir.join("output");
        let (first, mut first_file) = create_download_staging(&dest).unwrap();
        let (second, mut second_file) = create_download_staging(&dest).unwrap();
        assert_ne!(first, second);
        for path in [&first, &second] {
            let name = path.file_name().unwrap().to_str().unwrap();
            assert!(name.starts_with(".output.") && name.ends_with(".tmp"), "{name}");
            assert_eq!(name.len(), ".output.XXXXXX.tmp".len());
        }
        first_file.write_all(b"first").unwrap();
        second_file.write_all(b"second").unwrap();
        drop((first_file, second_file));
        finalize_atomic_download(&first, &dest, true).unwrap();
        finalize_atomic_download(&second, &dest, true).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"second");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn download_staging_truncates_long_names_by_bytes() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};

        let dir = directory("long-staging");
        // APFS refuses a name that is not UTF-8, so the cut falls between two characters there.
        let tail = if cfg!(target_os = "macos") { "é".repeat(7).into_bytes() } else { vec![0xff; 13] };
        let leaf = [vec![b'x'; 255 - tail.len()], tail].concat();
        let dest = dir.join(std::ffi::OsString::from_vec(leaf.clone()));
        let (path, file) = create_download_staging(&dest).unwrap();
        let name = path.file_name().unwrap().as_bytes();
        assert_eq!(name.len(), 255);
        assert_eq!(&name[..1], b".");
        assert_eq!(&name[1..244], &leaf[..243]);
        assert_eq!(&name[244..245], b".");
        assert!(name[245..251].iter().all(u8::is_ascii_alphanumeric));
        assert_eq!(&name[251..], b".tmp");
        drop(file);
        finalize_atomic_download(&path, &dest, false).unwrap();
        assert!(dest.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_publication_preserves_existing_destination() {
        let dir = directory("failed-publish");
        let dest = dir.join("output");
        fs::write(&dest, b"sentinel").unwrap();
        assert!(finalize_atomic_download(&dir.join("missing"), &dest, true).is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"sentinel");
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod body_limit_tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn reason_phrase_uses_safe_text_and_falls_back_without_an_extension() {
        let mut response = Response::builder().status(404).body(()).unwrap();
        assert_eq!(response_reason(&response), "Not Found");
        response.extensions_mut().insert(hyper::ext::ReasonPhrase::from_static(b"Asset\tmissing"));
        assert_eq!(response_reason(&response), r"Asset\tmissing");
    }

    fn serve(response: Vec<u8>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            stream.write_all(&response).unwrap();
        });
        (url, server)
    }

    #[test]
    fn header_values_beyond_ascii_reach_the_caller() {
        let (url, server) = serve(
            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\nX-Utf8: caf\xc3\xa9\r\nX-Latin1: caf\xe9 1\r\n\r\n"
                .to_vec(),
        );
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_request(agent(&owner), request(url, 2), NetProtocol::Http1).unwrap();
        let headers = op.receive().unwrap().unwrap().headers;
        let value = |name: &str| {
            headers.iter().find(|header| header.name.eq_ignore_ascii_case(name)).unwrap().value.clone()
        };
        assert_eq!((value("x-utf8").as_str(), value("x-latin1").as_str()), ("caf\u{e9}", r"caf\xe9 1"));
        server.join().unwrap();
        owner.shutdown();
    }

    fn not_found(body: &[u8]) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        response
    }

    fn agent(owner: &NetRuntimeOwner) -> NetAgent {
        make_agent(&NetAgentKey { pool: "body-limit-test".into(), tls_verify: false,
            ca_certificate: None, system_ca_file: None, proxy: ProxyEnvironment::default(), public_only: false, max_idle_per_host: 1,
            idle_timeout: Duration::from_secs(1) }, owner.executor()).unwrap()
    }

    fn request(url: String, max_body_bytes: u64) -> NetRequest {
        NetRequest { method: "GET".to_string(), url, headers: Vec::new(), body: NetBody::Empty,
            timeout: Some(Duration::from_secs(10)), dns_timeout: None, connect_timeout: None,
            tls_timeout: None, headers_timeout: None, body_idle_timeout: None, redirects: 0,
            redirect_limit: RedirectLimit::Error, fail_status: true, max_body_bytes,
            truncate_body: false }
    }

    #[test]
    fn failing_status_wins_over_the_body_limit_of_a_request() {
        let (url, server) = serve(not_found(&[b'x'; 64]));
        let mut owner = NetRuntimeOwner::new().unwrap();
        let op = owner.submit_request(agent(&owner), request(url, 2), NetProtocol::Http1).unwrap();
        let error = op.receive().unwrap().unwrap_err();
        assert_eq!((error.kind.as_str(), error.status), ("net-status", Some(404)));
        server.join().unwrap();
        owner.shutdown();
    }

    fn serve_ignoring_range(
        body_len: usize,
        stop: Arc<std::sync::atomic::AtomicBool>,
    ) -> (String, thread::JoinHandle<()>) {
        use std::sync::atomic::Ordering;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let mut connections = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                connections.push(thread::spawn(move || {
                    let mut request = [0; 4096];
                    while let Ok(read) = stream.read(&mut request) {
                        if read == 0 {
                            break;
                        }
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nETag: \"v1\"\r\n\r\n"
                        );
                        let mut response = head.into_bytes();
                        response.extend(std::iter::repeat_n(b'z', body_len));
                        if stream.write_all(&response).is_err() {
                            break;
                        }
                    }
                }));
            }
            for connection in connections {
                connection.join().unwrap();
            }
        });
        (url, server)
    }

    #[test]
    fn a_body_over_the_limit_is_cut_when_the_request_asks_for_truncation() {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (url, server) = serve_ignoring_range(262_144, stop.clone());
        let mut owner = NetRuntimeOwner::new().unwrap();
        let agent = agent(&owner);
        let truncating = |limit| NetRequest {
            headers: vec![NetHeader { name: "Range".to_string(), value: "bytes=0-0".to_string() }],
            fail_status: false,
            truncate_body: true,
            ..request(url.clone(), limit)
        };
        let first = owner.submit_request(agent.clone(), truncating(65_536), NetProtocol::Http1)
            .unwrap().receive().unwrap().unwrap();
        assert_eq!((first.status, first.truncated, first.bytes), (200, true, 65_536));
        assert_eq!(first.body.unwrap(), vec![b'z'; 65_536]);
        assert!(first.headers.iter().any(|header| header.name.eq_ignore_ascii_case("etag") && header.value == "\"v1\""));
        let second = owner.submit_request(agent.clone(), truncating(262_144), NetProtocol::Http1)
            .unwrap().receive().unwrap().unwrap();
        assert_eq!((second.status, second.truncated, second.bytes), (200, false, 262_144));
        let plain = NetRequest { truncate_body: false, ..truncating(65_536) };
        let refused = owner.submit_request(agent, plain, NetProtocol::Http1).unwrap().receive().unwrap();
        assert_eq!(refused.unwrap_err().kind, "net-body-limit");
        owner.shutdown();
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        server.join().unwrap();
    }

    #[test]
    fn failing_status_wins_over_the_body_limit_of_a_download() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.work/tmp")
            .join(format!("xsh-body-limit-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (url, server) = serve(not_found(&[b'x'; 64]));
        let mut owner = NetRuntimeOwner::new().unwrap();
        let download = NetDownload { url, dest: dir.join("output"), headers: Vec::new(),
            timeout: Some(Duration::from_secs(10)), dns_timeout: None, connect_timeout: None,
            tls_timeout: None, headers_timeout: None, body_idle_timeout: None, redirects: 0,
            redirect_limit: RedirectLimit::Error, fail_status: true, max_body_bytes: Some(2),
            atomic: true, overwrite: true };
        let op = owner.submit_download(agent(&owner), download, NetProtocol::Http1).unwrap();
        let error = op.receive().unwrap().unwrap_err();
        assert_eq!((error.kind.as_str(), error.status), ("net-status", Some(404)));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        server.join().unwrap();
        owner.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod address_check_tests {
    use super::*;
    use std::net::TcpListener;

    fn get(url: String) -> NetRequest {
        NetRequest { method: "GET".into(), url, headers: Vec::new(), body: NetBody::Empty,
            timeout: Some(Duration::from_secs(10)), dns_timeout: None, connect_timeout: None, tls_timeout: None,
            headers_timeout: None, body_idle_timeout: None, redirects: 1, redirect_limit: RedirectLimit::Error,
            fail_status: false, max_body_bytes: 1024, truncate_body: false }
    }

    fn key(proxy: ProxyEnvironment, public_only: bool) -> NetAgentKey {
        NetAgentKey { pool: "address-check-test".into(), tls_verify: false, ca_certificate: None,
            system_ca_file: None, proxy, public_only, max_idle_per_host: 1, idle_timeout: Duration::from_secs(1) }
    }

    fn outcome(owner: &mut NetRuntimeOwner, agent: NetAgent, url: String) -> NetResult<NetResponse> {
        let operation = owner.submit_request(agent, get(url), NetProtocol::Auto).unwrap();
        operation.try_receive(Duration::from_secs(10)).unwrap().unwrap()
    }

    #[test]
    fn a_redirect_is_checked_like_the_first_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            stream.read(&mut request).unwrap();
            write!(stream, "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.2:{port}/\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let mut owner = NetRuntimeOwner::new().unwrap();
        let first_only: AddressCheck = |address| address == IpAddr::from([127, 0, 0, 1]);
        let agent = agent_that_admits(Some(first_only), &key(ProxyEnvironment::default(), true), owner.executor()).unwrap();
        let error = outcome(&mut owner, agent, format!("http://127.0.0.1:{port}/")).unwrap_err();
        server.join().unwrap();
        assert_eq!(error.kind, "net-private-address");
        owner.shutdown();
    }

    #[test]
    fn a_proxy_is_refused_because_it_resolves_the_name_itself() {
        let proxy = ProxyEnvironment::read(|name| (name == "all_proxy").then(|| "http://127.0.0.1:9".to_string()));
        let mut owner = NetRuntimeOwner::new().unwrap();
        for url in ["http://origin.test/", "https://origin.test/"] {
            let agent = make_agent(&key(proxy.clone(), true), owner.executor()).unwrap();
            let error = outcome(&mut owner, agent, url.to_string()).unwrap_err();
            assert_eq!(error.kind, "net-private-address", "{url}: {}", error.message);
        }
        owner.shutdown();
    }
}
