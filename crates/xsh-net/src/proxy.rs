//! HTTP proxies named by the caller's environment: which requests use one, and
//! how a request reaches its server through one.
//!
//! The variables mean what they mean to curl. `https_proxy` and `HTTPS_PROXY`
//! serve `https` URLs. Only the lowercase `http_proxy` serves `http` URLs: a CGI
//! server puts a client's `Proxy` header into `HTTP_PROXY`, so a request could
//! choose the proxy. `all_proxy` and `ALL_PROXY` serve both where the variable
//! of the scheme is unset. The lowercase name wins, and an empty value counts as
//! unset. Unlike curl, a loopback host never uses a proxy, whatever `no_proxy`
//! says.
//!
//! A proxy that is named but unusable fails the request. Nothing falls back to a
//! direct connection.

use super::{
    Async, Bytes, Duration, Executor, Full, H12RequestOptions, HeaderValue, Incoming, IpAddr, NetError, NetResult,
    PROXY_AUTHORIZATION, Request, RequestConfig, Response, SocketAddr, AddressFamily, UrlParts, async_connect_resolved_tcp,
    async_resolve_socket_addrs, async_with_timeout_kind, net_transport_error, parse_authority, phase_timeout,
};
use data_encoding::BASE64;
use futures_lite::{AsyncReadExt, AsyncWriteExt};
use h12tiny_core::io::FuturesIo;
use http::header::HOST;
use std::fmt;
use std::sync::Arc;

type Socket = Async<std::net::TcpStream>;

/// curl's port for a proxy URL that has none.
const DEFAULT_PORT: u16 = 1080;
/// The longest answer to CONNECT that is read.
const ANSWER_LIMIT: usize = 16 * 1024;
const ANSWER_HEADERS: usize = 64;

/// The proxy settings of one environment. A value may hold a password, so
/// nothing formats one.
#[derive(Clone, Default, Eq, Hash, PartialEq)]
pub struct ProxyEnvironment {
    https: Option<Setting>,
    http: Option<Setting>,
    no_proxy: Option<String>,
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct Setting {
    variable: &'static str,
    value: String,
}

/// One usable proxy.
pub(crate) struct Proxy {
    host: String,
    port: u16,
    authorization: Option<HeaderValue>,
}

impl fmt::Debug for ProxyEnvironment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |setting: &Option<Setting>| setting.as_ref().map(|setting| setting.variable);
        formatter
            .debug_struct("ProxyEnvironment")
            .field("https", &name(&self.https))
            .field("http", &name(&self.http))
            .field("no_proxy", &self.no_proxy)
            .finish()
    }
}

impl ProxyEnvironment {
    /// Reads the settings through `variable`, which looks one up by name.
    pub fn read(variable: impl Fn(&str) -> Option<String>) -> Self {
        let first = |names: &[&'static str]| {
            names.iter().find_map(|&name| {
                let value = variable(name).filter(|value| !value.is_empty())?;
                Some(Setting { variable: name, value })
            })
        };
        Self {
            https: first(&["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"]),
            http: first(&["http_proxy", "all_proxy", "ALL_PROXY"]),
            no_proxy: first(&["no_proxy", "NO_PROXY"]).map(|setting| setting.value),
        }
    }

    fn setting(&self, scheme: &str) -> Option<&Setting> {
        if scheme == "https" { self.https.as_ref() } else { self.http.as_ref() }
    }

    /// Whether the environment names a proxy for `scheme`, whatever the host.
    pub(crate) fn serves(&self, scheme: &str) -> bool {
        self.setting(scheme).is_some()
    }

    /// The proxy a request to `host` uses, or `None` for a direct connection.
    pub(crate) fn proxy_for(&self, scheme: &str, host: &str) -> NetResult<Option<Proxy>> {
        let Some(setting) = self.setting(scheme) else {
            return Ok(None);
        };
        let host = Host::parse(host);
        if host.is_loopback() || self.no_proxy.as_deref().is_some_and(|list| host.is_listed(list)) {
            return Ok(None);
        }
        Proxy::parse(setting).map(Some)
    }
}

/// A request's host as `no_proxy` compares it.
enum Host {
    Address(IpAddr),
    Name(String),
}

impl Host {
    fn parse(host: &str) -> Self {
        let bare = host.strip_prefix('[').and_then(|host| host.strip_suffix(']')).unwrap_or(host);
        match bare.parse::<IpAddr>() {
            Ok(address) => Self::Address(address.to_canonical()),
            Err(_) => Self::Name(bare.strip_suffix('.').unwrap_or(bare).to_ascii_lowercase()),
        }
    }

    fn is_loopback(&self) -> bool {
        match self {
            Self::Address(address) => address.is_loopback(),
            Self::Name(name) => name == "localhost" || name.ends_with(".localhost"),
        }
    }

    /// Whether curl's `no_proxy` syntax names this host: `*` alone names every
    /// host, and otherwise commas or blanks separate addresses, address ranges
    /// and domains, which include their subdomains.
    fn is_listed(&self, list: &str) -> bool {
        if list.trim() == "*" {
            return true;
        }
        list.split([',', ' ', '\t']).filter(|entry| !entry.is_empty()).any(|entry| match self {
            Self::Address(address) => address_matches(*address, entry),
            Self::Name(name) => {
                let domain = entry.strip_prefix('.').unwrap_or(entry);
                let domain = domain.strip_suffix('.').unwrap_or(domain).to_ascii_lowercase();
                !domain.is_empty()
                    && name.strip_suffix(domain.as_str()).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            }
        })
    }
}

fn address_matches(address: IpAddr, entry: &str) -> bool {
    let (network, bits) = match entry.split_once('/') {
        Some((network, bits)) => (network, bits.parse::<u32>().ok()),
        None => (entry, Some(u32::MAX)),
    };
    let (Ok(network), Some(bits)) = (network.parse::<IpAddr>(), bits) else {
        return false;
    };
    let ranged = bits != u32::MAX;
    match (address, network) {
        (IpAddr::V4(address), IpAddr::V4(network)) => {
            let bits = if ranged { bits } else { 32 };
            bits <= 32 && (u32::from(address) ^ u32::from(network)).checked_shr(32 - bits).unwrap_or(0) == 0
        }
        (IpAddr::V6(address), IpAddr::V6(network)) => {
            let bits = if ranged { bits } else { 128 };
            bits <= 128 && (u128::from(address) ^ u128::from(network)).checked_shr(128 - bits).unwrap_or(0) == 0
        }
        _ => false,
    }
}

fn setting_error(setting: &Setting, problem: &str) -> NetError {
    NetError::new("net-proxy", format!("{} {problem}", setting.variable))
}

impl Proxy {
    /// Parses a proxy URL. No error repeats any part of the value, which may
    /// hold a password.
    fn parse(setting: &Setting) -> NetResult<Self> {
        let rest = match setting.value.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
            Some(_) => return Err(setting_error(setting, "names a proxy that is not an http:// proxy")),
            None => setting.value.as_str(),
        };
        let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
        let (credentials, address) = match authority.rsplit_once('@') {
            Some((credentials, address)) => (Some(credentials), address),
            None => (None, authority),
        };
        let (host, port) = parse_authority(address, DEFAULT_PORT)
            .map_err(|_| setting_error(setting, "is not a valid proxy URL"))?;
        let authorization = credentials.map(basic_authorization);
        Ok(Self { host, port, authorization })
    }

    /// `host:port`, without credentials.
    fn address(&self) -> String {
        if self.host.contains(':') { format!("[{}]:{}", self.host, self.port) } else { format!("{}:{}", self.host, self.port) }
    }

    async fn connect(&self, dns_timeout: Option<Duration>, connect_timeout: Option<Duration>) -> NetResult<Socket> {
        dial(self.host.clone(), self.port, None, dns_timeout, connect_timeout).await.map_err(|error| {
            NetError::new(error.kind, format!("proxy {}: {}", self.address(), error.message))
        })
    }

    /// Connects to `host:port` through the proxy. The proxy resolves the name,
    /// and `connect_timeout` limits the connection to the proxy and the wait for
    /// its answer separately.
    pub(crate) async fn tunnel(&self, host: &str, port: u16, options: H12RequestOptions) -> NetResult<Socket> {
        let mut socket = self.connect(options.dns_timeout(), options.connect_timeout()).await?;
        let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
        let target = format!("{host}:{port}");
        async_with_timeout_kind(
            options.connect_timeout(),
            "net-connect-timeout",
            "the proxy did not open a tunnel in time",
            self.open(&mut socket, &target),
        )
        .await?;
        Ok(socket)
    }

    async fn open(&self, socket: &mut Socket, target: &str) -> NetResult<()> {
        let failed = |problem: String| NetError::new("net-proxy", format!("proxy {} {problem} {target}", self.address()));
        let mut request = format!(
            "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nUser-Agent: xsh/{}\r\n",
            env!("CARGO_PKG_VERSION"),
        )
        .into_bytes();
        if let Some(authorization) = &self.authorization {
            request.extend_from_slice(b"Proxy-Authorization: ");
            request.extend_from_slice(authorization.as_bytes());
            request.extend_from_slice(b"\r\n");
        }
        request.extend_from_slice(b"\r\n");
        let closed = "closed the connection before it opened a tunnel to";
        socket.write_all(&request).await.map_err(|_| failed(closed.into()))?;

        let mut answer = Vec::new();
        let mut chunk = [0_u8; 1024];
        loop {
            let count = socket.read(&mut chunk).await.map_err(|_| failed(closed.into()))?;
            if count == 0 {
                return Err(failed(closed.into()));
            }
            answer.extend_from_slice(&chunk[..count]);
            while let Some((status, length)) = parse_answer(&answer)
                .map_err(|()| failed("did not answer with HTTP when asked for a tunnel to".into()))?
            {
                match status {
                    100..=199 => drop(answer.drain(..length)),
                    // A server speaks only after the TLS client does, so anything
                    // past the answer did not come through the tunnel.
                    200..=299 if length != answer.len() => {
                        return Err(failed("sent data before it opened a tunnel to".into()));
                    }
                    200..=299 => return Ok(()),
                    _ => return Err(failed(format!("answered HTTP {status} when asked for a tunnel to"))),
                }
            }
            if answer.len() > ANSWER_LIMIT {
                return Err(failed("sent too long an answer when asked for a tunnel to".into()));
            }
        }
    }

    /// Sends a plain `http` request to the proxy, which forwards it. Each request
    /// has its own connection. Its driver ends with the request: hyper closes the
    /// connection when the caller drops the unanswered call or the unread body.
    pub(crate) async fn forward(
        &self,
        url: &UrlParts,
        mut request: Request<Full<Bytes>>,
        config: &RequestConfig,
        executor: &Arc<Executor<'static>>,
    ) -> NetResult<Response<Incoming>> {
        let socket = self
            .connect(phase_timeout(config, config.dns_timeout), phase_timeout(config, config.connect_timeout))
            .await?;
        let headers = request.headers_mut();
        if !headers.contains_key(HOST) {
            let host = HeaderValue::from_str(&url.authority()).map_err(|error| NetError::new("net-url", error.to_string()))?;
            headers.insert(HOST, host);
        }
        // The caller's own header wins, as in curl.
        if let Some(authorization) = &self.authorization {
            headers.entry(PROXY_AUTHORIZATION).or_insert_with(|| authorization.clone());
        }
        let failed = |kind: &str, error: hyper::Error| NetError::new(kind, format!("proxy {}: {error}", self.address()));
        let (mut sender, connection) = hyper::client::conn::http1::handshake(FuturesIo::new(socket))
            .await
            .map_err(|error| failed("net-io", error))?;
        executor.spawn(async move { drop(connection.await) }).detach();
        async_with_timeout_kind(
            phase_timeout(config, config.headers_timeout),
            "net-headers-timeout",
            "request dispatch or response headers timed out",
            async { sender.send_request(request).await.map_err(|error| failed("net-empty-reply", error)) },
        )
        .await
    }
}

/// The status and length of a complete response head at the start of `bytes`.
fn parse_answer(bytes: &[u8]) -> Result<Option<(u16, usize)>, ()> {
    let mut headers = [httparse::EMPTY_HEADER; ANSWER_HEADERS];
    let mut response = httparse::Response::new(&mut headers);
    match response.parse(bytes) {
        Ok(httparse::Status::Complete(length)) => Ok(Some((response.code.ok_or(())?, length))),
        Ok(httparse::Status::Partial) => Ok(None),
        Err(_) => Err(()),
    }
}

fn basic_authorization(credentials: &str) -> HeaderValue {
    let (user, password) = credentials.split_once(':').unwrap_or((credentials, ""));
    let mut plain = percent_decoded(user);
    plain.push(b':');
    plain.extend(percent_decoded(password));
    let mut value = HeaderValue::try_from(format!("Basic {}", BASE64.encode(&plain))).expect("base64 is a header value");
    value.set_sensitive(true);
    value
}

fn percent_decoded(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escape = bytes.get(index + 1..index + 3).filter(|_| bytes[index] == b'%');
        let value = escape.and_then(|hex| {
            let digit = |byte: u8| char::from(byte).to_digit(16);
            u8::try_from(digit(hex[0])? * 16 + digit(hex[1])?).ok()
        });
        decoded.push(value.unwrap_or(bytes[index]));
        index += if value.is_some() { 3 } else { 1 };
    }
    decoded
}

/// Resolves `host` and connects to it, each within its own limit. Only the
/// addresses that `admits` allows are tried, and the connection goes to the
/// address that was checked.
pub(crate) async fn dial(
    host: String,
    port: u16,
    admits: Option<crate::AddressCheck>,
    dns_timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
) -> NetResult<Socket> {
    let mut addresses: Vec<SocketAddr> = async_with_timeout_kind(
        dns_timeout,
        "net-dns-timeout",
        "DNS resolution timed out",
        async_resolve_socket_addrs(host.clone(), port, AddressFamily::Any),
    )
    .await?;
    if let Some(admits) = admits {
        addresses.retain(|address| admits(address.ip()));
        if addresses.is_empty() {
            return Err(NetError::new("net-private-address", format!("{host} has no public address")));
        }
    }
    async_with_timeout_kind(
        connect_timeout,
        "net-connect-timeout",
        "TCP connection establishment timed out",
        async move { async_connect_resolved_tcp(addresses).await.map_err(net_transport_error) },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(variables: &[(&str, &str)]) -> ProxyEnvironment {
        ProxyEnvironment::read(|name| {
            variables.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value).to_string())
        })
    }

    fn chosen(variables: &[(&str, &str)], scheme: &str, host: &str) -> Option<String> {
        environment(variables).proxy_for(scheme, host).expect("usable proxy").map(|proxy| proxy.address())
    }

    #[test]
    fn each_scheme_reads_the_variables_curl_reads() {
        let direct = None;
        let proxy = |address: &str| Some(address.to_string());
        for (variables, https, http) in [
            (&[][..], direct.clone(), direct.clone()),
            (&[("HTTPS_PROXY", "http://upper:1")][..], proxy("upper:1"), direct.clone()),
            (&[("HTTPS_PROXY", "http://upper:1"), ("https_proxy", "http://lower:2")][..], proxy("lower:2"), direct.clone()),
            (&[("https_proxy", ""), ("HTTPS_PROXY", "http://upper:1")][..], proxy("upper:1"), direct.clone()),
            // A CGI server fills HTTP_PROXY from the client's Proxy header.
            (&[("HTTP_PROXY", "http://upper:1")][..], direct.clone(), direct.clone()),
            (&[("http_proxy", "http://lower:2")][..], direct.clone(), proxy("lower:2")),
            (&[("ALL_PROXY", "http://all:3"), ("https_proxy", "http://lower:2")][..], proxy("lower:2"), proxy("all:3")),
        ] {
            assert_eq!(chosen(variables, "https", "example.com"), https, "https with {variables:?}");
            assert_eq!(chosen(variables, "http", "example.com"), http, "http with {variables:?}");
        }
    }

    #[test]
    fn loopback_and_listed_hosts_connect_directly() {
        for host in ["localhost", "LOCALHOST.", "a.localhost", "127.0.0.1", "127.9.9.9", "::1", "[::1]", "::ffff:127.0.0.1"] {
            assert_eq!(chosen(&[("https_proxy", "http://p:1")], "https", host), None, "{host}");
        }
        for (list, host, listed) in [
            ("*", "example.com", true),
            ("*, other.test", "example.com", false),
            ("example.com", "example.com", true),
            ("example.com", "EXAMPLE.com.", true),
            ("example.com", "www.example.com", true),
            (".example.com", "example.com", true),
            ("example.com", "badexample.com", false),
            ("www.example.com", "example.com", false),
            ("*.example.com", "www.example.com", false),
            ("example.com:443", "example.com", false),
            ("other.test, example.com", "example.com", true),
            ("other.test example.com", "example.com", true),
            ("10.0.0.0/8", "10.1.2.3", true),
            ("10.0.0.0/8", "11.1.2.3", false),
            ("192.0.2.7", "192.0.2.7", true),
            ("192.0.2.7", "192.0.2.70", false),
            ("192.0.2.0/33", "192.0.2.1", false),
            ("2001:db8::/32", "[2001:db8::5]", true),
            ("2001:db8::/32", "2001:db9::5", false),
            ("0.0.0.0/0", "192.0.2.7", true),
            ("::", "192.0.2.7", false),
            ("2.7", "192.0.2.7", false),
        ] {
            let found = chosen(&[("https_proxy", "http://p:1"), ("no_proxy", list)], "https", host);
            assert_eq!(found.is_none(), listed, "no_proxy {list:?} for {host}");
        }
    }

    #[test]
    fn a_proxy_url_is_read_as_curl_reads_it() {
        for (url, address, authorization) in [
            ("proxy.test", "proxy.test:1080", None),
            ("proxy.test:8080", "proxy.test:8080", None),
            ("HTTP://proxy.test:8080/ignored", "proxy.test:8080", None),
            ("http://[2001:db8::1]:3128", "[2001:db8::1]:3128", None),
            ("http://user:pass@proxy.test:1", "proxy.test:1", Some("Basic dXNlcjpwYXNz")),
            ("http://us%40er:p%3Ass%zz@proxy.test:1", "proxy.test:1", Some("Basic dXNAZXI6cDpzcyV6eg==")),
            ("http://user@proxy.test:1", "proxy.test:1", Some("Basic dXNlcjo=")),
        ] {
            let proxy = Proxy::parse(&Setting { variable: "https_proxy", value: url.into() }).expect(url);
            assert_eq!(proxy.address(), address, "{url}");
            assert_eq!(proxy.authorization.as_ref().map(|value| value.to_str().unwrap()), authorization, "{url}");
        }
    }

    #[test]
    fn an_unusable_proxy_fails_without_naming_its_value() {
        for url in [
            "https://user:hunter2@proxy.test:1", "socks5://user:hunter2@proxy.test:1", "http://user:hunter2@",
            "http://user:hunter2@proxy.test:port", "user:hunter2",
        ] {
            let error = environment(&[("https_proxy", url)]).proxy_for("https", "example.com").err().expect(url);
            assert_eq!(error.kind, "net-proxy", "{url}");
            assert!(error.message.starts_with("https_proxy "), "{}", error.message);
            assert!(!error.message.contains("hunter2") && !error.message.contains("user"), "{}", error.message);
        }
        let shown = format!("{:?}", environment(&[("https_proxy", "http://user:hunter2@proxy.test:1")]));
        assert!(!shown.contains("hunter2") && !shown.contains("proxy.test"), "{shown}");
    }

    /// Sends one request to a proxy that answers `answer` and then says nothing.
    /// Returns the failure, with the settings' `Debug` text, once the proxy saw
    /// the connection close and the executor has no task left.
    fn abandoned(answer: &'static [u8], limits: fn(&mut crate::NetRequest), cancel: bool) -> String {
        use std::io::{Read as _, Write as _};
        let second = Duration::from_secs(5);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind proxy");
        let port = listener.local_addr().expect("proxy address").port();
        let (asked, was_asked) = crossbeam_channel::bounded(1);
        let proxy = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            stream.set_read_timeout(Some(second)).expect("limit reads");
            let mut head = Vec::new();
            let mut chunk = [0_u8; 1024];
            while !head.ends_with(b"\r\n\r\n") {
                let count = stream.read(&mut chunk).expect("read request");
                assert_ne!(count, 0, "the request ended early");
                head.extend_from_slice(&chunk[..count]);
            }
            stream.write_all(answer).expect("answer");
            asked.send(()).expect("report request");
            // Zero is a closed connection. One that stays open fails at the limit.
            match stream.read(&mut chunk) {
                Ok(count) => count == 0,
                Err(error) => error.kind() == std::io::ErrorKind::ConnectionReset,
            }
        });
        let mut owner = crate::NetRuntimeOwner::new().expect("create runtime owner");
        let key = crate::NetAgentKey {
            pool: "abandoned".into(),
            tls_verify: false,
            ca_certificate: None,
            system_ca_file: None,
            public_only: false,
            proxy: environment(&[("http_proxy", &format!("http://user:hunter2@127.0.0.1:{port}"))]),
            max_idle_per_host: 1,
            idle_timeout: second,
        };
        let agent = crate::make_agent(&key, owner.executor()).expect("make agent");
        let mut request = crate::NetRequest {
            method: "GET".into(),
            url: "http://origin.test/".into(),
            headers: Vec::new(),
            body: crate::NetBody::Empty,
            timeout: Some(second),
            dns_timeout: None,
            connect_timeout: None,
            tls_timeout: None,
            headers_timeout: None,
            body_idle_timeout: None,
            redirects: 0,
            redirect_limit: crate::RedirectLimit::Error,
            fail_status: false,
            max_body_bytes: 1024,
            truncate_body: false,
        };
        limits(&mut request);
        let shown = format!("{key:?} {agent:?}");
        let operation = owner.submit_request(agent, request, crate::NetProtocol::Http1).expect("submit request");
        was_asked.recv_timeout(second).expect("the proxy reads the request");
        if cancel {
            operation.cancel().expect("cancel request");
        }
        let error = operation.receive().expect("runtime answers").expect_err("the request fails");
        assert!(proxy.join().expect("proxy"), "the connection stayed open after {}", error.kind);
        let executor = owner.executor();
        let give_up = std::time::Instant::now() + second;
        while !executor.is_empty() {
            assert!(std::time::Instant::now() < give_up, "a task was left after {}", error.kind);
            std::thread::sleep(Duration::from_millis(5));
        }
        owner.shutdown();
        assert!(!format!("{shown} {error:?}").contains("hunter2"), "{shown} {error:?}");
        error.kind
    }

    #[test]
    fn an_abandoned_forward_closes_its_connection_and_leaves_no_task() {
        const PART: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\npart";
        const SOON: Option<Duration> = Some(Duration::from_millis(100));
        assert_eq!(abandoned(b"", |request| request.headers_timeout = SOON, false), "net-headers-timeout");
        assert_eq!(abandoned(PART, |request| request.body_idle_timeout = SOON, false), "net-body-idle-timeout");
        assert_eq!(abandoned(b"", |request| request.timeout = SOON, false), "net-timeout");
        assert_eq!(abandoned(PART, |request| request.timeout = SOON, false), "net-timeout");
        abandoned(b"", |_| (), true);
        abandoned(PART, |_| (), true);
    }
}
