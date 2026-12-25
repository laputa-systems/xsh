#![allow(clippy::single_call_fn)]

#[cfg(feature = "ssh")]
use std::collections::BTreeMap;
#[cfg(feature = "ssh")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "ssh")]
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(feature = "ssh")]
use std::sync::{Mutex, OnceLock};

use crate::runtime::value::{RecordMap, RuntimeError, SshSessionValue, Value};
use crate::source::Span;
use crate::symbol::Name;

#[cfg(feature = "ssh")]
use oxish_client::{
    Certainty, ClientConfig, Connection, Error as SshError, ExecOptions, Fingerprint, HostTrust,
    Identity, KnownHosts,
};

#[cfg(feature = "ssh")]
struct RegistrySession {
    owner: Arc<()>,
    scope: u64,
    connection: Arc<Mutex<Connection>>,
}

#[cfg(feature = "ssh")]
fn sessions() -> &'static Mutex<BTreeMap<u64, RegistrySession>> {
    static SESSIONS: OnceLock<Mutex<BTreeMap<u64, RegistrySession>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

#[cfg(feature = "ssh")]
fn record_field<'a>(record: &'a RecordMap, name: &str, span: Span) -> Result<&'a Value, RuntimeError> {
    record.get(name).ok_or_else(|| {
        failure("Options", format!("missing {name} option")).with_span(span)
    })
}

#[cfg(feature = "ssh")]
fn text_field(record: &RecordMap, name: &str, span: Span) -> Result<String, RuntimeError> {
    match record_field(record, name, span)? {
        Value::Str(value) => Ok(value.to_string()),
        _ => Err(failure("Options", format!("{name} must be Str")).with_span(span)),
    }
}

#[cfg(feature = "ssh")]
fn optional_int(record: &RecordMap, name: &str, span: Span) -> Result<Option<i64>, RuntimeError> {
    match record.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Int(value)) => Ok(Some(*value)),
        Some(_) => Err(failure("Options", format!("{name} must be Int")).with_span(span)),
    }
}

#[cfg(feature = "ssh")]
fn int_field(record: &RecordMap, name: &str, span: Span) -> Result<i64, RuntimeError> {
    optional_int(record, name, span)?.ok_or_else(|| {
        failure("Options", format!("missing {name} option")).with_span(span)
    })
}

#[cfg(feature = "ssh")]
fn path_field(record: &RecordMap, name: &str, span: Span) -> Result<PathBuf, RuntimeError> {
    match record_field(record, name, span)? {
        Value::Path(path) => {
            use std::os::unix::ffi::OsStrExt;
            Ok(PathBuf::from(std::ffi::OsStr::from_bytes(&path.bytes)))
        }
        _ => Err(failure("Options", format!("{name} must be Path")).with_span(span)),
    }
}

#[cfg(feature = "ssh")]
fn optional_path(record: &RecordMap, name: &str, span: Span) -> Result<Option<PathBuf>, RuntimeError> {
    match record.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Path(_)) => path_field(record, name, span).map(Some),
        Some(_) => Err(failure("Options", format!("{name} must be Path")).with_span(span)),
    }
}

#[cfg(feature = "ssh")]
fn optional_bytes(record: &RecordMap, name: &str, span: Span) -> Result<Option<Vec<u8>>, RuntimeError> {
    match record.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bytes(value)) => Ok(Some(value.clone())),
        Some(_) => Err(failure("Options", format!("{name} must be Bytes")).with_span(span)),
    }
}

/// Reports that a signal arrived while ssh work was running. Work begun after the first signal,
/// such as cleanup in a `defer`, is not cancelled by it; only a second signal cancels that.
#[cfg(feature = "ssh")]
fn interrupt() -> oxish_client::Interrupt {
    let already_pending = crate::runtime::process::signal_snapshot().primary.is_some();
    Arc::new(move || {
        let snapshot = crate::runtime::process::signal_snapshot();
        snapshot.escalation.is_some() || (snapshot.primary.is_some() && !already_pending)
    })
}

fn structured(
    variant: &'static str,
    message: String,
    certainty: &'static str,
) -> RuntimeError {
    let facets = xsh_registry::errors::SSH_ERROR_VARIANTS
        .iter()
        .find(|candidate| candidate.name == variant)
        .unwrap_or_else(|| panic!("`{variant}` is not an SshError variant"))
        .facets
        .iter()
        .map(|facet| facet.name().to_string())
        .collect();
    let payload = RecordMap::from([
        (Arc::from("message"), Value::Str(message.as_str().into())),
        (Arc::from("certainty"), certainty_value(certainty)),
    ]);
    RuntimeError::structured("SshError", variant, payload, facets, message)
}

fn certainty_value(variant: &'static str) -> Value {
    Value::Tag {
        type_name: Name::intern(xsh_registry::enums::SSH_CERTAINTY),
        name: Arc::from(variant),
        fields: Vec::new(),
        wire: Some(crate::sema::wire_enums::builtin_wire_mapping(xsh_registry::enums::SSH_CERTAINTY)),
    }
}

/// The execution certainty carried by every `SshError` variant.
pub(crate) fn certainty(error: &RuntimeError, span: Span) -> Result<Value, RuntimeError> {
    match error.payload.get("certainty") {
        Some(tag @ Value::Tag { .. }) if error.family == "SshError" => Ok(tag.clone()),
        _ => Err(RuntimeError::new("type-error", "ssh.certainty expected SshError").with_span(span)),
    }
}

/// A failure that never reached the server.
fn failure(variant: &'static str, message: impl Into<String>) -> RuntimeError {
    structured(variant, message.into(), "NotSubmitted")
}

#[cfg(feature = "ssh")]
fn ssh_error(error: SshError, span: Span) -> RuntimeError {
    let variant = ssh_variant(&error);
    let certainty = match error.certainty() {
        Certainty::NotSubmitted => "NotSubmitted",
        Certainty::Submitted => "Submitted",
    };
    structured(variant, error.to_string(), certainty).with_span(span)
}

/// The `SshError` variant of a client failure; a failure after submission keeps its cause's variant.
#[cfg(feature = "ssh")]
fn ssh_variant(error: &SshError) -> &'static str {
    match error {
        SshError::AfterSubmission { cause } => ssh_variant(cause),
        SshError::InvalidFingerprint { .. }
        | SshError::UnsupportedTrust { .. }
        | SshError::InvalidTrust { .. } => "TrustMaterial",
        SshError::HostKeyMismatch { .. } => "HostKeyMismatch",
        SshError::UnknownHostKey { .. } => "HostKeyUnknown",
        SshError::RevokedHostKey { .. } => "HostKeyRevoked",
        SshError::HostKey { .. } => "HostKeyInvalid",
        SshError::UnsupportedAlgorithm { .. } | SshError::StrictKexUnsupported => "Algorithm",
        SshError::UnsupportedHardware { .. } => "Hardware",
        SshError::KeyFile { .. } | SshError::EncryptedKey | SshError::Agent { .. } => "Key",
        SshError::Authentication { .. } => "Authentication",
        SshError::Rejected { .. } => "Rejected",
        SshError::InvalidEnvironment { .. } => "Options",
        SshError::Channel { .. } => "Channel",
        SshError::Protocol { .. } => "Protocol",
        SshError::NotSubmitted { .. } | SshError::Submitted { .. } => "Transport",
        SshError::Timeout { .. } => "Timeout",
        SshError::Cancelled { .. } => "Canceled",
        SshError::OutputLimit { .. } => "OutputLimit",
        SshError::Unusable => "Unusable",
    }
}

#[cfg(feature = "ssh")]
fn result_value(result: oxish_client::ExecResult) -> Value {
    let (exit_code, signal, missing) = match &result.status {
        oxish_client::ExecStatus::Exited(code) => (i64::from(*code), String::new(), false),
        oxish_client::ExecStatus::Signaled(signal) => (-1, signal.clone(), false),
        oxish_client::ExecStatus::Missing => (-1, String::new(), true),
    };
    Value::Record(RecordMap::from([
        (Arc::from("exit_code"), Value::Int(exit_code)),
        (Arc::from("signal"), Value::Str(signal.into())),
        (Arc::from("missing"), Value::Bool(missing)),
        (Arc::from("stdout"), Value::Bytes(result.stdout)),
        (Arc::from("stderr"), Value::Bytes(result.stderr)),
    ]))
}

#[cfg(feature = "ssh")]
fn environment(options: &RecordMap, span: Span) -> Result<Vec<(String, String)>, RuntimeError> {
    match options.get("env") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Record(record)) => record
            .iter()
            .map(|(name, value)| match value {
                Value::Str(text) => Ok((name.to_string(), text.to_string())),
                _ => Err(failure("Options", format!("env.{name} must be Str")).with_span(span)),
            })
            .collect(),
        Some(_) => Err(failure("Options", "env must be a Record of Str").with_span(span)),
    }
}

#[cfg(feature = "ssh")]
fn config_from_options(options: &RecordMap, span: Span) -> Result<ClientConfig, RuntimeError> {
    let host = text_field(options, "host", span)?;
    let port = int_field(options, "port", span)?;
    if !(1..=65535).contains(&port) {
        return Err(failure("Options", "port must be 1..=65535").with_span(span));
    }
    let port = port as u16;
    let user = text_field(options, "user", span)?;
    let timeout_ms = optional_int(options, "timeout_ms", span)?.unwrap_or(10_000);
    if timeout_ms <= 0 {
        return Err(failure("Options", "timeout_ms must be positive").with_span(span));
    }
    let identity = match (
        optional_path(options, "key", span)?,
        optional_path(options, "agent", span)?,
        options.get("agent_identity"),
    ) {
        (Some(key), None, None | Some(Value::Null)) => Identity::KeyFile(key),
        (None, Some(socket), Some(Value::Str(fingerprint))) => Identity::Agent {
            socket,
            fingerprint: Fingerprint::parse(fingerprint).map_err(|error| ssh_error(error, span))?,
        },
        (None, Some(_), _) => {
            return Err(failure("Options", "agent requires agent_identity, a SHA256 fingerprint")
                .with_span(span));
        }
        _ => {
            return Err(failure(
                "Options",
                "provide exactly one of key, or agent with agent_identity",
            )
            .with_span(span));
        }
    };
    let trust = match (
        options.get("host_key").filter(|value| !matches!(value, Value::Null)),
        optional_path(options, "known_hosts", span)?,
    ) {
        (Some(Value::Str(pin)), None) => {
            HostTrust::Pinned(Fingerprint::parse(pin).map_err(|error| ssh_error(error, span))?)
        }
        (Some(_), None) => {
            return Err(failure("Options", "host_key must be Str").with_span(span));
        }
        (None, Some(path)) => HostTrust::KnownHosts(
            KnownHosts::from_file(&path).map_err(|error| ssh_error(error, span))?,
        ),
        _ => {
            return Err(failure("Options", "provide exactly one of host_key or known_hosts")
                .with_span(span));
        }
    };
    let mut config = ClientConfig::new(
        host,
        port,
        user,
        identity,
        trust,
        std::time::Duration::from_millis(timeout_ms as u64),
    );
    config.interrupt = Some(interrupt());
    Ok(config)
}

#[cfg(feature = "ssh")]
fn open(config: &ClientConfig) -> Result<Connection, SshError> {
    let mut connection = Connection::connect(config)?;
    connection.authenticate()?;
    Ok(connection)
}

#[cfg(feature = "ssh")]
fn register(
    connection: Connection,
    owner: Arc<()>,
    scope: u64,
    span: Span,
) -> Result<Value, RuntimeError> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    sessions()
        .lock()
        .map_err(|_| failure("Session", "session registry is poisoned").with_span(span))?
        .insert(
            id,
            RegistrySession {
                owner,
                scope,
                connection: Arc::new(Mutex::new(connection)),
            },
        );
    Ok(Value::SshSession(SshSessionValue { id }))
}

/// Connect, authenticate, and register a session capability.
#[cfg(feature = "ssh")]
pub(crate) fn connect(
    options: &RecordMap,
    owner: Arc<()>,
    scope: u64,
    span: Span,
) -> Result<Value, RuntimeError> {
    let config = config_from_options(options, span)?;
    let connection = open(&config).map_err(|error| ssh_error(error, span))?;
    register(connection, owner, scope, span)
}

/// The most hosts `connect_all` opens at once.
#[cfg(feature = "ssh")]
const CONNECT_ALL_JOBS: usize = 16;

/// Connect to several hosts in parallel and register each success in the calling scope.
///
/// The result lists one `Ok` session or `Err` failure per target, in order, so a
/// failure on one host never hides the others.
#[cfg(feature = "ssh")]
pub(crate) fn connect_all(
    batch: &RecordMap,
    owner: &Arc<()>,
    scope: u64,
    span: Span,
) -> Result<Vec<Value>, RuntimeError> {
    let Some(Value::List(targets)) = batch.get("targets") else {
        return Err(failure("Options", "targets must be List[Record]").with_span(span));
    };
    let jobs = match optional_int(batch, "jobs", span)? {
        None => 4,
        Some(jobs) if (1..=CONNECT_ALL_JOBS as i64).contains(&jobs) => jobs as usize,
        Some(_) => {
            return Err(
                failure("Options", format!("jobs must be 1..={CONNECT_ALL_JOBS}")).with_span(span)
            );
        }
    };
    let configs: Vec<Result<ClientConfig, RuntimeError>> = targets
        .iter()
        .map(|target| match target {
            Value::Record(record) => config_from_options(record, span),
            _ => Err(failure("Options", "targets must be List[Record]").with_span(span)),
        })
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let opened: Vec<Mutex<Option<Result<Connection, SshError>>>> =
        configs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|workers| {
        for _ in 0..jobs.min(configs.len()) {
            workers.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(Ok(config)) = configs.get(index) else {
                        if index >= configs.len() {
                            return;
                        }
                        continue;
                    };
                    let outcome = open(config);
                    if let Ok(mut slot) = opened[index].lock() {
                        *slot = Some(outcome);
                    }
                }
            });
        }
    });
    let mut results = Vec::with_capacity(configs.len());
    for (config, slot) in configs.into_iter().zip(opened) {
        let outcome = match config {
            Err(error) => Err(error),
            Ok(_) => match slot.into_inner().ok().flatten() {
                Some(Ok(connection)) => register(connection, Arc::clone(owner), scope, span),
                Some(Err(error)) => Err(ssh_error(error, span)),
                None => Err(failure("Session", "connection worker did not finish").with_span(span)),
            },
        };
        results.push(match outcome {
            Ok(value) => Value::ok(value),
            Err(error) => Value::err(Value::Error(Box::new(error))),
        });
    }
    Ok(results)
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn connect(
    _options: &RecordMap,
    _owner: Arc<()>,
    _scope: u64,
    span: Span,
) -> Result<Value, RuntimeError> {
    Err(failure("Disabled", "ssh feature is disabled").with_span(span))
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn connect_all(
    _batch: &RecordMap,
    _owner: &Arc<()>,
    _scope: u64,
    span: Span,
) -> Result<Vec<Value>, RuntimeError> {
    Err(failure("Disabled", "ssh feature is disabled").with_span(span))
}

#[cfg(feature = "ssh")]
fn session(handle: SshSessionValue, span: Span) -> Result<Arc<Mutex<Connection>>, RuntimeError> {
    let registry = sessions()
        .lock()
        .map_err(|_| failure("Session", "session registry is poisoned").with_span(span))?;
    let Some(session) = registry.get(&handle.id) else {
        return Err(failure("Session", "session is closed or unknown").with_span(span));
    };
    Ok(Arc::clone(&session.connection))
}

/// Execute one command through a registered session.
#[cfg(feature = "ssh")]
pub(crate) fn exec(
    handle: SshSessionValue,
    command: &str,
    options: &RecordMap,
    owner: &Arc<()>,
    span: Span,
) -> Result<Value, RuntimeError> {
    let _ = owner;
    if command.contains('\0') {
        return Err(failure("Options", "command must not contain NUL").with_span(span));
    }
    let connection = session(handle, span)?;
    let timeout = match optional_int(options, "timeout_ms", span)? {
        Some(millis) if millis > 0 => Some(std::time::Duration::from_millis(millis as u64)),
        Some(_) => {
            return Err(failure("Options", "timeout_ms must be positive").with_span(span));
        }
        None => None,
    };
    let max_output = match optional_int(options, "max_output", span)? {
        Some(value) if value > 0 => Some(usize::try_from(value).unwrap_or(usize::MAX)),
        Some(_) => {
            return Err(failure("Options", "max_output must be positive").with_span(span));
        }
        None => None,
    };
    let stdin = optional_bytes(options, "stdin", span)?;
    let stdin_path = optional_path(options, "stdin_path", span)?;
    let env = environment(options, span)?;
    let stdout_path = optional_path(options, "stdout_path", span)?;
    let stderr_path = optional_path(options, "stderr_path", span)?;
    let mut connection = connection.try_lock().map_err(|_| {
        failure("Busy", "session is already in use").with_span(span)
    })?;

    let create = |path: &PathBuf| {
        oxish_client::exec::create_output_file(path).map_err(|error| {
            failure("Local", format!("cannot create {}: {error}", path.display())).with_span(span)
        })
    };
    let stdin_file = match &stdin_path {
        Some(path) => Some(oxish_client::exec::open_stdin_file(path).map_err(|error| {
            failure("Local", format!("cannot open {}: {error}", path.display())).with_span(span)
        })?),
        None => None,
    };
    let stdout_file = stdout_path.as_ref().map(create).transpose()?;
    let stderr_file = stderr_path.as_ref().map(create).transpose()?;
    let result = connection
        .exec(
            command,
            &ExecOptions {
                stdin,
                stdin_file,
                stdout_file,
                stderr_file,
                timeout,
                max_output: max_output.unwrap_or(oxish_client::exec::DEFAULT_MAX_OUTPUT),
                interrupt: Some(interrupt()),
                env,
            },
        )
        .map_err(|error| ssh_error(error, span))?;
    Ok(result_value(result))
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn exec(
    _session: SshSessionValue,
    _command: &str,
    _options: &RecordMap,
    _owner: &Arc<()>,
    span: Span,
) -> Result<Value, RuntimeError> {
    Err(failure("Disabled", "ssh feature is disabled").with_span(span))
}

/// Describe the authenticated host identity and negotiated algorithms of a session.
#[cfg(feature = "ssh")]
pub(crate) fn info(handle: SshSessionValue, span: Span) -> Result<Value, RuntimeError> {
    let registry = sessions()
        .lock()
        .map_err(|_| failure("Session", "session registry is poisoned").with_span(span))?;
    let session = registry
        .get(&handle.id)
        .ok_or_else(|| failure("Session", "session is closed or unknown").with_span(span))?;
    let connection = session
        .connection
        .try_lock()
        .map_err(|_| failure("Busy", "session is already in use").with_span(span))?;
    let algorithms = connection.algorithms();
    let text = |value: &str| Value::Str(value.into());
    Ok(Value::Record(RecordMap::from([
        (Arc::from("host"), text(connection.host())),
        (Arc::from("port"), Value::Int(i64::from(connection.port()))),
        (Arc::from("user"), text(connection.user())),
        (Arc::from("usable"), Value::Bool(connection.is_usable())),
        (Arc::from("host_key"), text(connection.fingerprint())),
        (Arc::from("kex"), text(&algorithms.kex)),
        (Arc::from("host_key_algorithm"), text(&algorithms.host_key)),
        (
            Arc::from("cipher_client_to_server"),
            text(&algorithms.cipher_client_to_server),
        ),
        (
            Arc::from("cipher_server_to_client"),
            text(&algorithms.cipher_server_to_client),
        ),
    ])))
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn info(_session: SshSessionValue, span: Span) -> Result<Value, RuntimeError> {
    Err(failure("Disabled", "ssh feature is disabled").with_span(span))
}

/// Close a session and return its owning scope, if it was live.
#[cfg(feature = "ssh")]
pub(crate) fn close(
    handle: SshSessionValue,
    owner: &Arc<()>,
    if_open: bool,
    span: Span,
) -> Result<Option<u64>, RuntimeError> {
    let mut registry = sessions()
        .lock()
        .map_err(|_| failure("Session", "session registry is poisoned").with_span(span))?;
    let Some(session) = registry.get(&handle.id) else {
        return if if_open {
            Ok(None)
        } else {
            Err(failure("Session", "session is already closed").with_span(span))
        };
    };
    let _ = owner;
    if session.connection.try_lock().is_err() {
        return Err(
            failure("Busy", "session is already in use").with_span(span),
        );
    }
    let session = registry.remove(&handle.id).expect("live session");
    let scope = session.scope;
    Ok(Some(scope))
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn close(
    _session: SshSessionValue,
    _owner: &Arc<()>,
    _if_open: bool,
    span: Span,
) -> Result<Option<u64>, RuntimeError> {
    Err(failure("Disabled", "ssh feature is disabled").with_span(span))
}

/// Remove every session owned by `owner` in `scope`.
#[cfg(feature = "ssh")]
pub(crate) fn take_scope(owner: &Arc<()>, scope: u64) -> Vec<u64> {
    let Ok(mut registry) = sessions().lock() else {
        return Vec::new();
    };
    let ids: Vec<u64> = registry
        .iter()
        .filter(|(_, session)| session.scope == scope && Arc::ptr_eq(&session.owner, owner))
        .map(|(id, _)| *id)
        .collect();
    for id in &ids {
        registry.remove(id);
    }
    ids
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn take_scope(_owner: &Arc<()>, _scope: u64) -> Vec<u64> {
    Vec::new()
}

/// The scope that currently owns a session.
#[cfg(feature = "ssh")]
pub(crate) fn owner_scope(id: u64, owner: &Arc<()>) -> Option<u64> {
    let registry = sessions().lock().ok()?;
    let session = registry.get(&id)?;
    if !Arc::ptr_eq(&session.owner, owner) {
        return None;
    }
    Some(session.scope)
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn owner_scope(_id: u64, _owner: &Arc<()>) -> Option<u64> {
    None
}

/// Move a session to a descendant scope and return its previous scope.
#[cfg(feature = "ssh")]
pub(crate) fn transfer(id: u64, owner: &Arc<()>, target: u64) -> Option<u64> {
    let mut registry = sessions().lock().ok()?;
    let session = registry.get_mut(&id)?;
    if !Arc::ptr_eq(&session.owner, owner) {
        return None;
    }
    let previous = session.scope;
    session.scope = target;
    Some(previous)
}

#[cfg(not(feature = "ssh"))]
pub(crate) fn transfer(_id: u64, _owner: &Arc<()>, _target: u64) -> Option<u64> {
    None
}

/// The client crate's scripted SSH server, so session tests run without a real server.
#[cfg(all(test, feature = "ssh"))]
#[path = "../../crates/oxish-client/tests/support/mod.rs"]
#[allow(clippy::all, clippy::wildcard_imports, unused_imports)]
mod scripted_peer;

#[cfg(all(test, feature = "ssh"))]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use super::scripted_peer as peer;
    use oxish_client::RemoteStop;

    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
    const ANY_PIN: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    fn certainty_name(error: &RuntimeError) -> &str {
        match error.payload.get("certainty") {
            Some(Value::Tag { name, .. }) => name.as_ref(),
            other => panic!("SshError without a certainty: {other:?}"),
        }
    }

    fn variant_and_certainty(error: &RuntimeError) -> (&str, &str) {
        assert_eq!(error.family, "SshError");
        (error.variant.as_str(), certainty_name(error))
    }

    /// The position of a client error's kind; no wildcard, so a new client variant fails to
    /// compile here until the mapping table below covers it.
    fn kind(error: &SshError) -> usize {
        match error {
            SshError::InvalidFingerprint { .. } => 0,
            SshError::HostKeyMismatch { .. } => 1,
            SshError::UnknownHostKey { .. } => 2,
            SshError::RevokedHostKey { .. } => 3,
            SshError::UnsupportedTrust { .. } => 4,
            SshError::InvalidTrust { .. } => 5,
            SshError::HostKey { .. } => 6,
            SshError::UnsupportedAlgorithm { .. } => 7,
            SshError::StrictKexUnsupported => 8,
            SshError::KeyFile { .. } => 9,
            SshError::Agent { .. } => 10,
            SshError::EncryptedKey => 11,
            SshError::Authentication { .. } => 12,
            SshError::Channel { .. } => 13,
            SshError::NotSubmitted { .. } => 14,
            SshError::Submitted { .. } => 15,
            SshError::AfterSubmission { .. } => 16,
            SshError::Protocol { .. } => 17,
            SshError::Timeout { .. } => 18,
            SshError::Cancelled { .. } => 19,
            SshError::InvalidEnvironment { .. } => 20,
            SshError::Rejected { .. } => 21,
            SshError::OutputLimit { .. } => 22,
            SshError::UnsupportedHardware { .. } => 23,
            SshError::Unusable => 24,
        }
    }

    #[test]
    fn every_client_error_maps_to_its_ssh_error_variant_and_certainty() {
        let detail = || "detail".to_owned();
        let not_submitted = "NotSubmitted";
        let submitted = "Submitted";
        let rows: Vec<(SshError, &str, &str)> = vec![
            (SshError::InvalidFingerprint { detail: detail() }, "TrustMaterial", not_submitted),
            (SshError::HostKeyMismatch { expected: "SHA256:a".into(), actual: "SHA256:b".into() }, "HostKeyMismatch", not_submitted),
            (SshError::UnknownHostKey { host: "h".into(), fingerprint: "SHA256:b".into() }, "HostKeyUnknown", not_submitted),
            (SshError::RevokedHostKey { fingerprint: "SHA256:b".into() }, "HostKeyRevoked", not_submitted),
            (SshError::UnsupportedTrust { detail: detail() }, "TrustMaterial", not_submitted),
            (SshError::InvalidTrust { detail: detail() }, "TrustMaterial", not_submitted),
            (SshError::HostKey { detail: detail() }, "HostKeyInvalid", not_submitted),
            (SshError::UnsupportedAlgorithm { category: "host key", name: "ssh-rsa".into() }, "Algorithm", not_submitted),
            (SshError::StrictKexUnsupported, "Algorithm", not_submitted),
            (SshError::KeyFile { detail: detail() }, "Key", not_submitted),
            (SshError::Agent { detail: detail() }, "Key", not_submitted),
            (SshError::EncryptedKey, "Key", not_submitted),
            (SshError::Authentication { detail: detail() }, "Authentication", not_submitted),
            (SshError::Channel { detail: detail() }, "Channel", not_submitted),
            (SshError::NotSubmitted { detail: detail() }, "Transport", not_submitted),
            (SshError::Submitted { detail: detail() }, "Transport", submitted),
            (
                SshError::AfterSubmission { cause: Box::new(SshError::Protocol { detail: detail() }) },
                "Protocol",
                submitted,
            ),
            (SshError::Protocol { detail: detail() }, "Protocol", not_submitted),
            (SshError::Timeout { certainty: Certainty::NotSubmitted }, "Timeout", not_submitted),
            (SshError::Timeout { certainty: Certainty::Submitted }, "Timeout", submitted),
            (
                SshError::Cancelled { certainty: Certainty::NotSubmitted, remote: RemoteStop::Unacknowledged },
                "Canceled",
                not_submitted,
            ),
            (
                SshError::Cancelled { certainty: Certainty::Submitted, remote: RemoteStop::Unacknowledged },
                "Canceled",
                submitted,
            ),
            (SshError::InvalidEnvironment { detail: detail() }, "Options", not_submitted),
            (SshError::Rejected { request: "env" }, "Rejected", not_submitted),
            (SshError::OutputLimit { stream: "stdout" }, "OutputLimit", submitted),
            (SshError::UnsupportedHardware { features: "aes, avx2".into() }, "Hardware", not_submitted),
            (SshError::Unusable, "Unusable", not_submitted),
        ];
        let mut covered: Vec<usize> = rows.iter().map(|(error, _, _)| kind(error)).collect();
        covered.sort_unstable();
        covered.dedup();
        assert_eq!(covered, (0..=24).collect::<Vec<_>>(), "every client error kind has a row");

        let mut produced = std::collections::BTreeSet::from(["Busy", "Session", "Local", "Disabled"]);
        for (error, variant, certainty) in rows {
            let mapped = ssh_error(error.clone(), span());
            assert_eq!(variant_and_certainty(&mapped), (variant, certainty), "{error:?}");
            assert_eq!(mapped.message, error.to_string());
            let after = ssh_error(SshError::AfterSubmission { cause: Box::new(error.clone()) }, span());
            assert_eq!(variant_and_certainty(&after), (variant, submitted), "after submission: {error:?}");
            produced.insert(variant);
        }
        let registry: std::collections::BTreeSet<&str> =
            xsh_registry::errors::SSH_ERROR_VARIANTS.iter().map(|variant| variant.name).collect();
        assert_eq!(produced, registry, "every SshError variant has a source");
    }

    fn options(fields: &[(&str, Value)]) -> RecordMap {
        RecordMap::from_iter(fields.iter().map(|(name, value)| (Arc::from(*name), value.clone())))
    }

    fn text(value: &str) -> Value {
        Value::Str(value.into())
    }

    fn path(value: &str) -> Value {
        Value::Path(crate::runtime::value::PathValue::new(value.as_bytes().to_vec()).unwrap())
    }

    /// Options that pass validation and would connect to 127.0.0.1:22.
    fn valid() -> Vec<(&'static str, Value)> {
        vec![
            ("host", text("127.0.0.1")),
            ("port", Value::Int(22)),
            ("user", text("nobody")),
            ("key", path("/nonexistent/key")),
            ("host_key", text(ANY_PIN)),
        ]
    }

    fn with(changes: &[(&'static str, Option<Value>)]) -> RecordMap {
        let mut fields = valid();
        for (name, value) in changes {
            fields.retain(|(field, _)| field != name);
            if let Some(value) = value {
                fields.push((name, value.clone()));
            }
        }
        options(&fields)
    }

    #[test]
    fn connect_options_are_refused_before_any_network_io() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _entered = symbols.enter();
        let root = tempfile::tempdir().unwrap();
        let known_hosts = |name: &str, line: &str| {
            let file = root.path().join(name);
            std::fs::write(&file, format!("{line}\n")).unwrap();
            path(file.to_str().unwrap())
        };
        let key_line = "127.0.0.1 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEhJZW5lZ2VyZ2VyZ2VyZ2VyZ2VyZ2VyZ2VyZ2VyZ2Vy";
        let options_cases: Vec<(&str, RecordMap)> = vec![
            ("missing host", with(&[("host", None)])),
            ("missing port", with(&[("port", None)])),
            ("missing user", with(&[("user", None)])),
            ("host not Str", with(&[("host", Some(Value::Int(1)))])),
            ("port 0", with(&[("port", Some(Value::Int(0)))])),
            ("port 65536", with(&[("port", Some(Value::Int(65_536)))])),
            ("timeout_ms 0", with(&[("timeout_ms", Some(Value::Int(0)))])),
            ("timeout_ms negative", with(&[("timeout_ms", Some(Value::Int(-1)))])),
            ("key not Path", with(&[("key", Some(text("/key")))])),
            ("no identity", with(&[("key", None)])),
            ("key and agent", with(&[("agent", Some(path("/agent.sock"))), ("agent_identity", Some(text(ANY_PIN)))])),
            ("key and agent_identity", with(&[("agent_identity", Some(text(ANY_PIN)))])),
            ("agent without agent_identity", with(&[("key", None), ("agent", Some(path("/agent.sock")))])),
            ("no trust", with(&[("host_key", None)])),
            ("host_key and known_hosts", with(&[("known_hosts", Some(known_hosts("both", key_line)))])),
            ("host_key not Str", with(&[("host_key", Some(Value::Int(1)))])),
            ("known_hosts not Path", with(&[("host_key", None), ("known_hosts", Some(text("/known_hosts")))])),
        ];
        for (case, options) in options_cases {
            let error = config_from_options(&options, span()).err().unwrap_or_else(|| panic!("{case}: accepted"));
            assert_eq!(variant_and_certainty(&error), ("Options", "NotSubmitted"), "{case}: {}", error.message);
        }
        let trust_cases: Vec<(&str, RecordMap)> = vec![
            ("malformed pin", with(&[("host_key", Some(text("SHA256:bad")))])),
            ("padded pin", with(&[("host_key", Some(text(&format!("{ANY_PIN}="))))])),
            ("pin without SHA256", with(&[("host_key", Some(text("AAAA")))])),
            ("malformed agent_identity", with(&[("key", None), ("agent", Some(path("/agent.sock"))), ("agent_identity", Some(text("SHA256:bad")))])),
            ("missing known_hosts", with(&[("host_key", None), ("known_hosts", Some(path("/nonexistent/known_hosts")))])),
            ("hashed known_hosts", with(&[("host_key", None), ("known_hosts", Some(known_hosts("hashed", "|1|c2FsdA==|aGFzaA== ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA==")))])),
            ("cert-authority known_hosts", with(&[("host_key", None), ("known_hosts", Some(known_hosts("ca", &format!("@cert-authority {key_line}"))))])),
            ("malformed known_hosts", with(&[("host_key", None), ("known_hosts", Some(known_hosts("malformed", "127.0.0.1 ssh-ed25519")))])),
        ];
        for (case, options) in trust_cases {
            let error = config_from_options(&options, span()).err().unwrap_or_else(|| panic!("{case}: accepted"));
            assert_eq!(variant_and_certainty(&error), ("TrustMaterial", "NotSubmitted"), "{case}: {}", error.message);
        }
        for (case, options) in [
            ("key and host_key", with(&[])),
            ("key and known_hosts", with(&[("host_key", None), ("known_hosts", Some(known_hosts("listed", key_line)))])),
            ("agent and host_key", with(&[("key", None), ("agent", Some(path("/agent.sock"))), ("agent_identity", Some(text(ANY_PIN)))])),
        ] {
            let config = config_from_options(&options, span()).unwrap_or_else(|error| panic!("{case}: {}", error.message));
            assert_eq!(config.timeout, std::time::Duration::from_millis(10_000), "{case}: default timeout_ms");
        }
    }

    #[test]
    fn connect_all_options_are_refused_before_any_network_io() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _entered = symbols.enter();
        let owner = Arc::new(());
        let batch = |fields: &[(&str, Value)]| options(fields);
        let targets = |list: Vec<Value>| Value::List(list.into());
        for (case, record) in [
            ("no targets", batch(&[])),
            ("targets not a list", batch(&[("targets", text("host"))])),
            ("jobs 0", batch(&[("targets", targets(Vec::new())), ("jobs", Value::Int(0))])),
            ("jobs 17", batch(&[("targets", targets(Vec::new())), ("jobs", Value::Int(17))])),
        ] {
            let error = connect_all(&record, &owner, 1, span()).err().unwrap_or_else(|| panic!("{case}: accepted"));
            assert_eq!(variant_and_certainty(&error), ("Options", "NotSubmitted"), "{case}");
        }
        let entries = connect_all(
            &batch(&[("targets", targets(vec![Value::Int(1), Value::Record(with(&[("port", Some(Value::Int(0)))])), Value::Record(with(&[("host_key", Some(text("SHA256:bad")))]))]))]),
            &owner,
            1,
            span(),
        )
        .unwrap();
        let variants: Vec<String> = entries
            .iter()
            .map(|entry| match entry {
                Value::Result(crate::runtime::value::ResultValue::Err(error)) => match error.as_ref() {
                    Value::Error(error) => error.variant.clone(),
                    other => panic!("not an error: {other:?}"),
                },
                other => panic!("not an Err entry: {other:?}"),
            })
            .collect();
        assert_eq!(variants, ["Options", "Options", "TrustMaterial"], "one entry per target, in order");
    }

    fn connected(peer: &peer::Peer) -> (SshSessionValue, Arc<()>) {
        let owner = Arc::new(());
        let Value::SshSession(handle) = register(peer.connect(TIMEOUT), Arc::clone(&owner), 1, span()).unwrap() else {
            panic!("register returns a session");
        };
        (handle, owner)
    }

    fn usable(handle: SshSessionValue) -> bool {
        let Value::Record(info) = info(handle, span()).unwrap() else { panic!("info is a record") };
        matches!(info.get("usable"), Some(Value::Bool(true)))
    }

    fn exit_code(value: &Value) -> i64 {
        let Value::Record(result) = value else { panic!("exec returns a record") };
        let Some(Value::Int(code)) = result.get("exit_code") else { panic!("exit_code") };
        *code
    }

    #[test]
    fn failures_before_the_request_starts_leave_the_session_usable() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _entered = symbols.enter();
        let (commands, received) = std::sync::mpsc::channel();
        let peer = peer::spawn(peer::Behavior::default(), move |link| {
            link.accept_authentication();
            let opened = link.accept_exec(1 << 20, 32 * 1024);
            let _ = commands.send(opened.command);
            link.exit_status(opened.client_channel, 0);
            link.eof(opened.client_channel);
            link.close(opened.client_channel);
            link.expect_close();
        });
        let (handle, owner) = connected(&peer);
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing");
        let cases: Vec<(&str, &str, RecordMap, &str)> = vec![
            ("NUL in the command", "a\0b", options(&[]), "Options"),
            ("timeout_ms 0", "true", options(&[("timeout_ms", Value::Int(0))]), "Options"),
            ("max_output 0", "true", options(&[("max_output", Value::Int(0))]), "Options"),
            ("stdin not Bytes", "true", options(&[("stdin", text("x"))]), "Options"),
            ("env value not Str", "true", options(&[("env", Value::Record(options(&[("A", Value::Int(1))])))]), "Options"),
            ("env name with =", "true", options(&[("env", Value::Record(options(&[("A=B", text("x"))])))]), "Options"),
            ("unopenable stdin_path", "true", options(&[("stdin_path", path(missing.to_str().unwrap()))]), "Local"),
            (
                "uncreatable stdout_path",
                "true",
                options(&[("stdout_path", path(missing.join("out").to_str().unwrap()))]),
                "Local",
            ),
        ];
        for (case, command, exec_options, variant) in cases {
            let error = exec(handle, command, &exec_options, &owner, span()).err().unwrap_or_else(|| panic!("{case}: ran"));
            assert_eq!(variant_and_certainty(&error), (variant, "NotSubmitted"), "{case}: {}", error.message);
            assert!(usable(handle), "{case} left the session unusable");
        }
        {
            let connection = session(handle, span()).unwrap();
            let _held = connection.lock().unwrap();
            for error in [
                exec(handle, "true", &options(&[]), &owner, span()).err().expect("busy exec"),
                info(handle, span()).err().expect("busy info"),
                close(handle, &owner, false, span()).err().expect("busy close"),
            ] {
                assert_eq!(variant_and_certainty(&error), ("Busy", "NotSubmitted"));
            }
        }
        assert!(usable(handle), "Busy left the session unusable");
        let result = exec(handle, "command", &options(&[]), &owner, span()).unwrap();
        assert_eq!(exit_code(&result), 0);
        assert_eq!(received.recv_timeout(TIMEOUT).unwrap(), "command", "no earlier request reached the server");
        assert_eq!(close(handle, &owner, false, span()).unwrap(), Some(1));
        let error = close(handle, &owner, false, span()).err().expect("closed twice");
        assert_eq!(variant_and_certainty(&error), ("Session", "NotSubmitted"));
        let error = exec(handle, "true", &options(&[]), &owner, span()).err().expect("closed session");
        assert_eq!(variant_and_certainty(&error), ("Session", "NotSubmitted"));
        assert_eq!(close(handle, &owner, true, span()).unwrap(), None);
        peer.finish();
    }

    fn unusable_after(script: impl FnOnce(&mut peer::Link) + Send + 'static, exec_options: RecordMap, expected: (&str, &str)) {
        let peer = peer::spawn(peer::Behavior::default(), move |link| {
            link.accept_authentication();
            script(link);
        });
        let (handle, owner) = connected(&peer);
        let error = exec(handle, "command", &exec_options, &owner, span()).err().expect("the command fails");
        assert_eq!(variant_and_certainty(&error), expected, "{}", error.message);
        assert!(!usable(handle), "{expected:?} left the session usable");
        let later = exec(handle, "true", &options(&[]), &owner, span()).err().expect("an unusable session refuses");
        assert_eq!(variant_and_certainty(&later), ("Unusable", "NotSubmitted"));
        close(handle, &owner, false, span()).unwrap();
        peer.finish();
    }

    #[test]
    fn failures_once_the_request_started_leave_the_session_unusable() {
        let symbols = crate::symbol::SymbolOwner::new();
        let _entered = symbols.enter();
        // The connection ends after the command was submitted.
        unusable_after(
            |link| {
                link.accept_exec(1 << 20, 32 * 1024);
                link.hangup();
            },
            options(&[]),
            ("Transport", "Submitted"),
        );
        // The command outlives its deadline.
        unusable_after(
            |link| {
                link.accept_exec(1 << 20, 32 * 1024);
                link.linger();
            },
            options(&[("timeout_ms", Value::Int(200))]),
            ("Timeout", "Submitted"),
        );
        // The server refuses an environment variable: the command did not run, yet the
        // channel was opened, so the connection's state is no longer known.
        unusable_after(
            |link| {
                let open = link.expect(peer::CHANNEL_OPEN);
                let client = open.u32_at(4 + open.u32_at(0) as usize);
                link.send(&peer::message(
                    peer::CHANNEL_CONFIRMATION,
                    &[&peer::number(client), &peer::number(peer::SERVER_CHANNEL), &peer::number(1 << 20), &peer::number(32768)],
                ));
                link.expect(peer::CHANNEL_REQUEST);
                link.send(&peer::message(peer::CHANNEL_FAILURE, &[&peer::number(client)]));
                link.linger();
            },
            options(&[("env", Value::Record(options(&[("LANG", text("C"))])))]),
            ("Rejected", "NotSubmitted"),
        );
    }

    #[test]
    fn a_failure_after_submission_keeps_its_variant_and_reports_submitted() {
        let mismatch = SshError::HostKeyMismatch { expected: "SHA256:a".into(), actual: "SHA256:b".into() };
        let error = ssh_error(SshError::AfterSubmission { cause: Box::new(mismatch) }, Span::new(SourceId::new(0), 0, 0));
        assert_eq!(error.variant, "HostKeyMismatch");
        assert!(matches!(
            error.payload.get("certainty"),
            Some(Value::Tag { name, .. }) if name.as_ref() == "Submitted"
        ));
        assert!(error.message.contains("host key mismatch"), "{}", error.message);
    }

    #[test]
    fn path_options_keep_native_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let bytes = b"/tmp/keys/id-\xff\xfe".to_vec();
        let record = RecordMap::from([(
            Arc::from("key"),
            Value::Path(crate::runtime::value::PathValue::new(bytes.clone()).unwrap()),
        )]);
        let path = path_field(&record, "key", Span::new(SourceId::new(0), 0, 0)).unwrap();
        assert_eq!(path.as_os_str().as_bytes(), bytes.as_slice());
    }
}
