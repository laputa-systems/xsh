//! Generic Linux kernel boundary: sockets, netlink, ioctl, KVM, and seccomp.
//!
//! These primitives move bytes and addresses between a script and the kernel
//! and nothing more. Packet and message layouts (ICMP, DNS, netlink payloads,
//! ethtool commands) stay with the script, which reads and writes them with
//! the `bytes` module. Every failure is a host error that carries its errno,
//! and every descriptor a primitive creates is returned to the script (which
//! closes it with `unix.close_fd`) or closed before the primitive returns.

use crate::modules::RuntimeOp;
use crate::runtime::value::{RuntimeError, Value};
#[cfg(target_os = "linux")]
use crate::runtime::value::RecordMap;
use crate::source::Span;
use std::sync::Arc;

#[cfg(target_os = "linux")]
mod address;
#[cfg(target_os = "linux")]
mod fake;
#[cfg(target_os = "linux")]
mod ioctl;
#[cfg(target_os = "linux")]
mod netlink;
#[cfg(target_os = "linux")]
mod sockets;

/// Whether `op` is one of these primitives.
pub(crate) fn handles(op: RuntimeOp) -> bool {
    operation_kind(op).is_some()
}

/// Whether a native-test fake with a netlink fixture may answer `op`. The
/// fake answers only for descriptors it opened itself; every other descriptor
/// stays on the real primitive.
pub(crate) fn fakeable(op: RuntimeOp) -> bool {
    matches!(
        op,
        RuntimeOp::LinuxNetlinkOpen
            | RuntimeOp::LinuxNetlinkRequest
            | RuntimeOp::LinuxNetlinkRouteRequest
            | RuntimeOp::LinuxGenlFamilyId
            | RuntimeOp::LinuxRecvfrom
            | RuntimeOp::LinuxSetsockoptInt
            | RuntimeOp::LinuxSetSocketTimeout
    )
}

/// The error kind of an operation, which is also the label in argument errors.
fn operation_kind(op: RuntimeOp) -> Option<&'static str> {
    Some(match op {
        RuntimeOp::LinuxNetConstants => "linux-net-constants",
        RuntimeOp::LinuxSocket => "linux-socket",
        RuntimeOp::LinuxConnect => "linux-connect",
        RuntimeOp::LinuxBind => "linux-bind",
        RuntimeOp::LinuxListen => "linux-listen",
        RuntimeOp::LinuxAccept => "linux-accept",
        RuntimeOp::LinuxSendto => "linux-sendto",
        RuntimeOp::LinuxRecvfrom => "linux-recvfrom",
        RuntimeOp::LinuxShutdown => "linux-shutdown",
        RuntimeOp::LinuxGetsockname => "linux-getsockname",
        RuntimeOp::LinuxGetpeername => "linux-getpeername",
        RuntimeOp::LinuxSetsockoptInt => "linux-setsockopt",
        RuntimeOp::LinuxGetsockoptInt => "linux-getsockopt",
        RuntimeOp::LinuxSetsockoptBytes => "linux-setsockopt",
        RuntimeOp::LinuxGetsockoptBytes => "linux-getsockopt",
        RuntimeOp::LinuxSetSocketTimeout => "linux-set-socket-timeout",
        RuntimeOp::LinuxNetlinkOpen => "linux-netlink-open",
        RuntimeOp::LinuxNetlinkRequest => "linux-netlink-request",
        RuntimeOp::LinuxNetlinkRouteRequest => "linux-netlink-route-request",
        RuntimeOp::LinuxGenlFamilyId => "linux-genl-family-id",
        RuntimeOp::LinuxIoctl => "linux-ioctl",
        RuntimeOp::LinuxKvmDirtyLog => "linux-kvm",
        RuntimeOp::LinuxSetSeccompFilter => "linux-seccomp",
        _ => return None,
    })
}

/// The arguments of one native call. A slot is `None` when the caller left
/// the parameter to its default.
#[cfg(target_os = "linux")]
pub(super) struct Args<'a> {
    kind: &'static str,
    values: &'a [Option<Value>],
    span: Span,
}

#[cfg(target_os = "linux")]
impl<'a> Args<'a> {
    fn get(&self, index: usize) -> Option<&'a Value> {
        match self.values.get(index) {
            Some(Some(Value::Null)) | Some(None) | None => None,
            Some(Some(value)) => Some(value),
        }
    }

    fn type_error(&self, expected: &str, found: &Value) -> RuntimeError {
        RuntimeError::new(
            "type-error",
            format!("{} expected {expected}, found {}", self.kind, found.type_name()),
        )
        .with_span(self.span)
    }

    pub(super) fn invalid(&self, message: impl Into<String>) -> RuntimeError {
        RuntimeError::new("invalid-argument", message.into()).with_span(self.span)
    }

    /// A failed system call, keeping its errno.
    pub(super) fn os(&self, errno: rustix::io::Errno) -> RuntimeError {
        self.errno(errno.into())
    }

    pub(super) fn errno(&self, error: std::io::Error) -> RuntimeError {
        RuntimeError::host(self.kind, &error).with_span(self.span)
    }

    fn missing(&self) -> RuntimeError {
        RuntimeError::new("arity", format!("{} expected an argument", self.kind)).with_span(self.span)
    }

    pub(super) fn int(&self, index: usize) -> Result<i64, RuntimeError> {
        match self.get(index) {
            Some(Value::Int(value)) => Ok(*value),
            Some(other) => Err(self.type_error("Int", other)),
            None => Err(self.missing()),
        }
    }

    pub(super) fn int_or(&self, index: usize, default: i64) -> Result<i64, RuntimeError> {
        match self.get(index) {
            Some(Value::Int(value)) => Ok(*value),
            Some(other) => Err(self.type_error("Int", other)),
            None => Ok(default),
        }
    }

    pub(super) fn bool_or(&self, index: usize, default: bool) -> Result<bool, RuntimeError> {
        match self.get(index) {
            Some(Value::Bool(value)) => Ok(*value),
            Some(other) => Err(self.type_error("Bool", other)),
            None => Ok(default),
        }
    }

    pub(super) fn str(&self, index: usize) -> Result<&'a str, RuntimeError> {
        match self.get(index) {
            Some(Value::Str(value)) => Ok(value),
            Some(other) => Err(self.type_error("Str", other)),
            None => Err(self.missing()),
        }
    }

    pub(super) fn bytes(&self, index: usize) -> Result<&'a [u8], RuntimeError> {
        match self.get(index) {
            Some(Value::Bytes(value)) => Ok(value),
            Some(other) => Err(self.type_error("Bytes", other)),
            None => Err(self.missing()),
        }
    }

    /// An int that must fit the C type the kernel takes.
    pub(super) fn int_in<T: TryFrom<i64>>(&self, index: usize, what: &str) -> Result<T, RuntimeError> {
        let value = self.int(index)?;
        T::try_from(value).map_err(|_| self.invalid(format!("{what} {value} is out of range")))
    }

    pub(super) fn int_in_or<T: TryFrom<i64>>(
        &self,
        index: usize,
        default: i64,
        what: &str,
    ) -> Result<T, RuntimeError> {
        let value = self.int_or(index, default)?;
        T::try_from(value).map_err(|_| self.invalid(format!("{what} {value} is out of range")))
    }

    pub(super) fn fd(&self, index: usize) -> Result<libc::c_int, RuntimeError> {
        match libc::c_int::try_from(self.int(index)?) {
            Ok(fd) if fd >= 0 => Ok(fd),
            _ => Err(self.invalid("fd must be a non-negative descriptor number")),
        }
    }
}

/// A named constant of the shared table; the names used here are static, so a
/// missing one is a programming error.
#[cfg(target_os = "linux")]
pub(super) fn constant(name: &str) -> i64 {
    xsh_registry::records::NET_CONSTANTS
        .iter()
        .find_map(|(constant, value)| (*constant == name).then_some(*value))
        .unwrap_or_else(|| panic!("{name} is not in the network constant table"))
}

pub(super) fn key(name: &str) -> Arc<str> {
    Arc::from(name)
}

#[cfg(target_os = "linux")]
pub(super) fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(RecordMap::from(fields.map(|(name, value)| (key(name), value))))
}

#[cfg(target_os = "linux")]
pub(super) fn ok(value: Value) -> Result<Value, RuntimeError> {
    Ok(Value::ok(value))
}

#[cfg(target_os = "linux")]
pub(crate) fn call(
    op: RuntimeOp,
    values: &[Option<Value>],
    span: Span,
) -> Result<Value, RuntimeError> {
    let kind = operation_kind(op).expect("socket primitive expected");
    let args = Args { kind, values, span };
    match op {
        RuntimeOp::LinuxNetConstants => Ok(constants()),
        RuntimeOp::LinuxIoctl => ioctl::ioctl(&args),
        RuntimeOp::LinuxKvmDirtyLog => kvm_dirty_log(&args),
        RuntimeOp::LinuxSetSeccompFilter => set_seccomp_filter(&args),
        RuntimeOp::LinuxNetlinkOpen
        | RuntimeOp::LinuxNetlinkRequest
        | RuntimeOp::LinuxNetlinkRouteRequest
        | RuntimeOp::LinuxGenlFamilyId => netlink::call(op, &args),
        _ => sockets::call(op, &args),
    }
}

#[cfg(target_os = "linux")]
fn kvm_dirty_log(args: &Args<'_>) -> Result<Value, RuntimeError> {
    let log = super::kvm::dirty_log(args.fd(0)?, args.int_in(1, "slot")?, args.int_in(2, "pages")?);
    ok(Value::Bytes(log.map_err(|error| args.errno(error))?))
}

/// Installs a classic BPF program as a seccomp filter on every thread.
#[cfg(target_os = "linux")]
fn set_seccomp_filter(args: &Args<'_>) -> Result<Value, RuntimeError> {
    const INSTRUCTION: usize = size_of::<libc::sock_filter>();
    let program = args.bytes(0)?;
    let (chunks, rest) = program.as_chunks::<INSTRUCTION>();
    let length = libc::c_ushort::try_from(chunks.len()).ok().filter(|length| *length > 0 && rest.is_empty());
    let length = length.ok_or_else(|| args.invalid(format!("program is a list of {INSTRUCTION}-byte BPF instructions")))?;
    let mut filter: Vec<libc::sock_filter> = chunks
        .iter()
        .map(|&[code0, code1, jt, jf, k0, k1, k2, k3]| libc::sock_filter {
            code: u16::from_ne_bytes([code0, code1]),
            jt,
            jf,
            k: u32::from_ne_bytes([k0, k1, k2, k3]),
        })
        .collect();
    let program = libc::sock_fprog { len: length, filter: filter.as_mut_ptr() };
    // SAFETY: the program points at `length` live instructions, which the kernel copies and verifies.
    let result = unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &raw const program,
        )
    };
    match result {
        0 => ok(Value::Unit),
        thread if thread > 0 => Err(args.invalid(format!("thread {thread} has another seccomp filter"))),
        _ => Err(args.errno(std::io::Error::last_os_error())),
    }
}

/// Answers `op` from the recorded netlink fixture at `fixture`, or returns
/// `None` when the descriptor is not one the fake opened.
#[cfg(target_os = "linux")]
pub(crate) fn fake_call(
    op: RuntimeOp,
    values: &[Option<Value>],
    fixture: &std::path::Path,
    log: &mut fake::Log<'_>,
    span: Span,
) -> Option<Result<Value, RuntimeError>> {
    let kind = operation_kind(op)?;
    let args = Args { kind, values, span };
    fake::call(op, &args, fixture, log)
}

/// Answers the next observation of an ordered network replay at `fixture`:
/// a `netlink_route_request` call or `network_dump`. `next` counts the
/// observations consumed so far.
#[cfg(all(target_os = "linux", feature = "native-tests"))]
pub(crate) fn replay_call(
    op: RuntimeOp,
    values: &[Option<Value>],
    fixture: &std::path::Path,
    next: &std::sync::atomic::AtomicUsize,
    log: &mut fake::Log<'_>,
    span: Span,
) -> Result<Value, RuntimeError> {
    let kind = operation_kind(op).unwrap_or("linux-network-dump");
    let args = Args { kind, values, span };
    if op == RuntimeOp::LinuxNetworkDump {
        fake::replay_network_dump(&args, fixture, next, log)
    } else {
        fake::replay_call(op, &args, fixture, next, log)
    }
}

#[cfg(all(target_os = "linux", feature = "native-tests"))]
pub(crate) use fake::unconsumed as replay_unconsumed;

#[cfg(all(not(target_os = "linux"), feature = "native-tests"))]
pub(crate) fn replay_call(
    _op: RuntimeOp,
    _values: &[Option<Value>],
    _fixture: &std::path::Path,
    _next: &std::sync::atomic::AtomicUsize,
    _log: &mut dyn FnMut(&str, &[(&str, String)]) -> Result<(), RuntimeError>,
    span: Span,
) -> Result<Value, RuntimeError> {
    Err(RuntimeError::new("linux-netlink-replay", "network replay is Linux-only".to_string()).with_span(span))
}

#[cfg(all(not(target_os = "linux"), feature = "native-tests"))]
pub(crate) fn replay_unconsumed(_fixture: &std::path::Path, _consumed: usize) -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn fake_call(
    _op: RuntimeOp,
    _values: &[Option<Value>],
    _fixture: &std::path::Path,
    _log: &mut dyn FnMut(&str, &[(&str, String)]) -> Result<(), RuntimeError>,
    _span: Span,
) -> Option<Result<Value, RuntimeError>> {
    None
}

fn constants() -> Value {
    Value::Record(
        xsh_registry::records::NET_CONSTANTS
            .iter()
            .map(|(name, value)| (key(name), Value::Int(*value)))
            .collect(),
    )
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn call(
    op: RuntimeOp,
    _values: &[Option<Value>],
    span: Span,
) -> Result<Value, RuntimeError> {
    if op == RuntimeOp::LinuxNetConstants {
        return Ok(constants());
    }
    Err(RuntimeError::new(
        "unsupported",
        format!("{} requires Linux", operation_kind(op).expect("socket primitive expected")),
    )
    .with_span(span))
}
