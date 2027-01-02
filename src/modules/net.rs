use crate::runtime::value::RecordMap;
use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
#[cfg(not(feature = "net"))]
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "net")]
pub(crate) use xsh_net::{
    NetAgent, NetAgentKey, NetBody, NetCallOptions, NetDownload, NetHeader, NetOperation,
    NetOperationMetrics, NetPoolOptions, NetProtocol, NetRequest, NetRuntimeOwner, NetUpload,
    ProxyEnvironment, RedirectLimit,
};

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
pub(crate) struct NetAgent;

#[cfg(not(feature = "net"))]
#[derive(Debug)]
pub(crate) struct NetRuntimeOwner;

#[cfg(not(feature = "net"))]
impl NetRuntimeOwner {
    pub(crate) fn new() -> Result<Self, &'static str> {
        Err("net feature is disabled")
    }

    pub(crate) fn shutdown(&mut self) {}
}

#[cfg(not(feature = "net"))]
#[derive(Debug)]
pub(crate) struct NetOperation;

#[cfg(not(feature = "net"))]
#[derive(Clone, Copy, Debug)]
pub(crate) enum NetProtocol {
    Http1,
    Auto,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Copy, Debug)]
pub(crate) enum RedirectLimit {
    Error,
    Return,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) struct NetAgentKey {
    pub(crate) pool: String,
    pub(crate) tls_verify: bool,
    pub(crate) ca_certificate: Option<PathBuf>,
    pub(crate) system_ca_file: Option<PathBuf>,
    pub(crate) proxy: ProxyEnvironment,
    pub(crate) public_only: bool,
    pub(crate) max_idle_per_host: usize,
    pub(crate) idle_timeout: Duration,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) struct ProxyEnvironment;

#[cfg(not(feature = "net"))]
impl ProxyEnvironment {
    pub(crate) fn read(_variable: impl Fn(&str) -> Option<String>) -> Self {
        Self
    }
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
pub(crate) struct NetPoolOptions {
    pub(crate) max_idle_per_host: usize,
    pub(crate) idle_timeout: Duration,
}

#[cfg(not(feature = "net"))]
impl Default for NetPoolOptions {
    fn default() -> Self {
        Self {
            max_idle_per_host: 8,
            idle_timeout: Duration::from_secs(90),
        }
    }
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct NetRequest {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) headers: Vec<NetHeader>,
    pub(crate) body: NetBody,
    pub(crate) timeout: Option<Duration>,
    pub(crate) dns_timeout: Option<Duration>,
    pub(crate) connect_timeout: Option<Duration>,
    pub(crate) tls_timeout: Option<Duration>,
    pub(crate) headers_timeout: Option<Duration>,
    pub(crate) body_idle_timeout: Option<Duration>,
    pub(crate) redirects: usize,
    pub(crate) redirect_limit: RedirectLimit,
    pub(crate) fail_status: bool,
    pub(crate) max_body_bytes: u64,
    pub(crate) truncate_body: bool,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct NetDownload {
    pub(crate) url: String,
    pub(crate) dest: PathBuf,
    pub(crate) headers: Vec<NetHeader>,
    pub(crate) timeout: Option<Duration>,
    pub(crate) dns_timeout: Option<Duration>,
    pub(crate) connect_timeout: Option<Duration>,
    pub(crate) tls_timeout: Option<Duration>,
    pub(crate) headers_timeout: Option<Duration>,
    pub(crate) body_idle_timeout: Option<Duration>,
    pub(crate) redirects: usize,
    pub(crate) redirect_limit: RedirectLimit,
    pub(crate) fail_status: bool,
    pub(crate) max_body_bytes: Option<u64>,
    pub(crate) atomic: bool,
    pub(crate) overwrite: bool,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct NetUpload {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) source: PathBuf,
    pub(crate) headers: Vec<NetHeader>,
    pub(crate) timeout: Option<Duration>,
    pub(crate) dns_timeout: Option<Duration>,
    pub(crate) connect_timeout: Option<Duration>,
    pub(crate) tls_timeout: Option<Duration>,
    pub(crate) headers_timeout: Option<Duration>,
    pub(crate) body_idle_timeout: Option<Duration>,
    pub(crate) redirects: usize,
    pub(crate) redirect_limit: RedirectLimit,
    pub(crate) fail_status: bool,
    pub(crate) max_body_bytes: u64,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct NetHeader {
    pub(crate) name: String,
    pub(crate) value: String,
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum NetBody {
    Empty,
    Bytes(Vec<u8>),
    File(PathBuf),
}

#[cfg(not(feature = "net"))]
#[derive(Clone, Debug)]
pub(crate) struct NetCallOptions {
    pub(crate) pool: String,
    pub(crate) tls_verify: bool,
    pub(crate) ca_certificate: Option<PathBuf>,
    pub(crate) system_ca_file: Option<PathBuf>,
    pub(crate) proxy: ProxyEnvironment,
    pub(crate) public_only: bool,
}

#[cfg(feature = "net")]
pub(crate) fn validate_root_bundle(pem: &[u8], span: Span) -> Result<(), RuntimeError> {
    xsh_net::validate_root_bundle(pem).map_err(|error| runtime_error(error, span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn validate_root_bundle(_pem: &[u8], span: Span) -> Result<(), RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn parse_request_head(bytes: &[u8], span: Span) -> Result<Value, RuntimeError> {
    let Some(head) = xsh_net::parse_request_head(bytes).map_err(|error| runtime_error(error, span))? else {
        return Ok(Value::Null);
    };
    Ok(Value::Record(RecordMap::from([
        (Arc::from("method"), Value::Str(head.method.into())),
        (Arc::from("target"), Value::Str(head.target.into())),
        (Arc::from("version"), Value::Str(head.version.into())),
        (Arc::from("headers"), headers_value(head.headers)),
        (Arc::from("consumed"), Value::Int(head.consumed as i64)),
    ])))
}

#[cfg(not(feature = "net"))]
pub(crate) fn parse_request_head(_bytes: &[u8], span: Span) -> Result<Value, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn parse_url(text: &str, base: Option<&str>, span: Span) -> Result<Value, RuntimeError> {
    let url = xsh_net::parse_url(text, base).map_err(|error| runtime_error(error, span))?;
    let optional = |text: Option<String>| text.map_or(Value::Null, |text| Value::Str(text.into()));
    let params = url.params.into_iter().map(|(name, value)| named_value(name, value)).collect();
    Ok(Value::Record(RecordMap::from([
        (Arc::from("href"), Value::Str(url.href.into())),
        (Arc::from("origin"), optional(url.origin)),
        (Arc::from("scheme"), Value::Str(url.scheme.into())),
        (Arc::from("username"), Value::Str(url.username.into())),
        (Arc::from("password"), Value::Str(url.password.into())),
        (Arc::from("host"), optional(url.host)),
        (Arc::from("port"), url.port.map_or(Value::Null, |port| Value::Int(port.into()))),
        (Arc::from("path"), Value::Str(url.path.into())),
        (Arc::from("query"), optional(url.query)),
        (Arc::from("params"), Value::List(params)),
        (Arc::from("fragment"), optional(url.fragment)),
    ])))
}

#[cfg(not(feature = "net"))]
pub(crate) fn parse_url(_text: &str, _base: Option<&str>, span: Span) -> Result<Value, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn make_agent(
    key: &NetAgentKey,
    runtime: &NetRuntimeOwner,
    span: Span,
) -> Result<NetAgent, RuntimeError> {
    xsh_net::make_agent(key, runtime.executor()).map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn validate_request(request: &NetRequest, span: Span) -> Result<(), RuntimeError> {
    xsh_net::validate_request(request).map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn validate_download(download: &NetDownload, span: Span) -> Result<(), RuntimeError> {
    xsh_net::validate_download(download).map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn validate_upload(upload: &NetUpload, span: Span) -> Result<(), RuntimeError> {
    xsh_net::validate_upload(upload).map_err(|error| runtime_error(error, span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn validate_request(_request: &NetRequest, span: Span) -> Result<(), RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn validate_download(_download: &NetDownload, span: Span) -> Result<(), RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn validate_upload(_upload: &NetUpload, span: Span) -> Result<(), RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn make_agent(
    _key: &NetAgentKey,
    _runtime: &NetRuntimeOwner,
    span: Span,
) -> Result<NetAgent, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn submit_request(
    runtime: &mut NetRuntimeOwner,
    agent: NetAgent,
    request: NetRequest,
    protocol: NetProtocol,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    runtime
        .submit_request(agent, request, protocol)
        .map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn open_response(
    runtime: &mut NetRuntimeOwner, agent: NetAgent, request: NetRequest, span: Span,
) -> Result<xsh_net::ResponseStream, RuntimeError> {
    runtime.open_response(agent, request).map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn submit_rooted_download(
    runtime: &mut NetRuntimeOwner, agent: NetAgent, download: NetDownload, parent: xsh_root::Root, span: Span,
) -> Result<NetOperation, RuntimeError> {
    runtime.submit_rooted_download(agent, download, parent, NetProtocol::Http1)
        .map_err(|error| runtime_error(error, span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn submit_rooted_download(
    _runtime: &mut NetRuntimeOwner, _agent: NetAgent, _download: NetDownload, _parent: xsh_root::Root, span: Span,
) -> Result<NetOperation, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn submit_download(
    runtime: &mut NetRuntimeOwner,
    agent: NetAgent,
    download: NetDownload,
    protocol: NetProtocol,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    runtime
        .submit_download(agent, download, protocol)
        .map_err(|error| runtime_error(error, span))
}

#[cfg(feature = "net")]
pub(crate) fn submit_upload(
    runtime: &mut NetRuntimeOwner,
    agent: NetAgent,
    upload: NetUpload,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    runtime
        .submit_upload(agent, upload)
        .map_err(|error| runtime_error(error, span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn submit_request(
    _runtime: &mut NetRuntimeOwner,
    _agent: NetAgent,
    _request: NetRequest,
    _protocol: NetProtocol,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn submit_download(
    _runtime: &mut NetRuntimeOwner,
    _agent: NetAgent,
    _download: NetDownload,
    _protocol: NetProtocol,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(not(feature = "net"))]
pub(crate) fn submit_upload(
    _runtime: &mut NetRuntimeOwner,
    _agent: NetAgent,
    _upload: NetUpload,
    span: Span,
) -> Result<NetOperation, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn receive_any(
    operations: &[&NetOperation],
    timeout: Duration,
    span: Span,
) -> Result<Option<(usize, Result<Value, RuntimeError>)>, RuntimeError> {
    xsh_net::receive_any(operations, timeout)
        .map(|completion| {
            completion.map(|(index, result)| {
                (
                    index,
                    result
                        .map(response_value)
                        .map_err(|error| runtime_error(error, span)),
                )
            })
        })
        .map_err(|error| runtime_error(error, span))
}

#[cfg(not(feature = "net"))]
#[allow(dead_code)]
pub(crate) fn receive_any(
    _operations: &[&NetOperation],
    _timeout: Duration,
    span: Span,
) -> Result<Option<(usize, Result<Value, RuntimeError>)>, RuntimeError> {
    Err(net_disabled(span))
}

#[cfg(feature = "net")]
pub(crate) fn response_value(response: xsh_net::NetResponse) -> Value {
    Value::Record(response_record(response))
}

#[cfg(feature = "net")]
fn headers_value(headers: Vec<NetHeader>) -> Value {
    Value::List(headers.into_iter().map(|header| named_value(header.name, header.value)).collect())
}

#[cfg(feature = "net")]
fn named_value(name: String, value: String) -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("name"), Value::Str(name.into())),
        (Arc::from("value"), Value::Str(value.into())),
    ]))
}

#[cfg(feature = "net")]
pub(crate) fn response_record(response: xsh_net::NetResponse) -> RecordMap {
    let mut fields = std::collections::BTreeMap::from([
        (Arc::from("status"), Value::Int(response.status)),
        (Arc::from("reason"), Value::Str(response.reason.into())),
        (Arc::from("bytes"), Value::Int(response.bytes)),
        (Arc::from("headers"), headers_value(response.headers)),
        (Arc::from("url"), Value::Str(response.url.into())),
        (
            Arc::from("effective_url"),
            Value::Str(response.effective_url.into()),
        ),
        (Arc::from("redirect_count"), Value::Int(response.redirect_count)),
    ]);
    if let Some(body) = response.body {
        fields.insert(Arc::from("body"), Value::Bytes(body));
        fields.insert(Arc::from("truncated"), Value::Bool(response.truncated));
    }
    RecordMap::from(fields)
}

/// The ways a socket operation fails.
#[derive(Clone, Copy)]
pub(crate) enum SocketFailure {
    Resolve,
    Connect,
    ConnectTimeout,
    Timeout,
    Tls,
    #[cfg(feature = "net")]
    Certificate,
    Io,
    Closed,
}

impl SocketFailure {
    fn kind(self) -> &'static str {
        match self {
            Self::Resolve => "dns-lookup",
            Self::Connect => "net-connect",
            Self::ConnectTimeout => "net-connect-timeout",
            Self::Timeout => "net-timeout",
            Self::Tls => "net-tls",
            #[cfg(feature = "net")]
            Self::Certificate => "net-certificate",
            Self::Io => "net-io",
            Self::Closed => "net-closed",
        }
    }
}

pub(crate) fn socket_error(failure: SocketFailure, message: String, span: Span) -> RuntimeError {
    net_error(failure.kind(), message, None, span)
}

/// A head HTTP/2 does not allow.
#[cfg(feature = "net")]
pub(crate) fn header_error(message: String, span: Span) -> RuntimeError {
    net_error("net-header", message, None, span)
}

/// The `NetError` variant a transport failure kind belongs to. The engine's
/// kind string stays on the error as its payload `kind`, which traces and
/// `test.error_kind` report.
fn net_error_variant(kind: &str) -> &'static str {
    match kind {
        "dns-not-found" | "dns-lookup" => "Dns",
        "dns-timeout" | "net-dns-timeout" | "net-connect-timeout" => "ConnectTimeout",
        "net-timeout" | "net-headers-timeout" | "net-tls-timeout" | "net-body-idle-timeout" => {
            "Timeout"
        }
        "net-connect" | "net-proxy" | "net-private-address" => "Connect",
        "net-tls" => "Tls",
        "net-hardware" => "Hardware",
        "net-certificate" => "Certificate",
        "net-ca-certificate" => "TrustStore",
        "net-credentials" => "Credentials",
        "net-empty-reply" => "EmptyReply",
        "net-status" => "Status",
        "net-redirect" => "Redirect",
        "net-scheme" | "net-method" => "Unsupported",
        "net-write" | "net-dest" | "net-rename" => "Write",
        "net-io" | "net-closed" => "Io",
        "net-malformed-head" => "MalformedHead",
        "net-head-too-large" => "HeadTooLarge",
        "net-malformed-url" => "MalformedUrl",
        _ => "Other",
    }
}

/// Converts an engine failure to the `NetError` value scripts match on.
#[cfg(feature = "net")]
pub(crate) fn runtime_error(error: xsh_net::NetError, span: Span) -> RuntimeError {
    net_error(&error.kind, error.message, error.status, span)
}

fn net_error(kind: &str, message: String, status: Option<u16>, span: Span) -> RuntimeError {
    let variant = net_error_variant(kind);
    let facets = xsh_registry::errors::net_error_facets(variant)
        .iter()
        .map(|facet| facet.name().to_string())
        .collect();
    let payload = RecordMap::from([
        (Arc::from("message"), Value::Str(message.as_str().into())),
        (
            Arc::from("status"),
            status.map_or(Value::Null, |status| Value::Int(i64::from(status))),
        ),
        (Arc::from("kind"), Value::Str(kind.into())),
    ]);
    RuntimeError::structured("NetError", variant, payload, facets, message).with_span(span)
}

#[cfg(not(feature = "net"))]
fn net_disabled(span: Span) -> RuntimeError {
    RuntimeError::new("net-disabled", "net feature is disabled").with_span(span)
}
