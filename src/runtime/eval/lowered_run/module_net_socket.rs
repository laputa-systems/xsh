use std::io::{self, ErrorKind};
use std::net::{Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::os::fd::AsFd;
use std::collections::BTreeMap;

use super::{
    Arc, ControlFlow, Duration, Evaluator, Instant, LoweredValue, NativeArgumentValues,
    RuntimeError, RuntimeOp, Span, lowered_bool_arg_or, lowered_duration_arg, lowered_int_arg, lowered_result_err_value,
    lowered_result_ok, lowered_str_arg_owned,
};
#[cfg(feature = "net")]
use crate::modules::net;
use crate::modules::net::{SocketFailure, socket_error};
#[cfg(feature = "net")]
use xsh_net::BodyRead;
use crate::modules::net_socket::{self, Connection, NetSocket, Readiness, SharedListener, Step};
use crate::runtime::value::{NetEndpoint, NetSocketValue};
use crate::symbol::Name;

#[cfg(feature = "net")]
mod http2;
#[cfg(feature = "net")]
pub(crate) use http2::Http2Socket;

const WAIT_SLICE: Duration = Duration::from_millis(20);
const MAX_READ: usize = 1 << 20;
const MAX_DATAGRAM: usize = 1 << 16;

/// How a cancellable wait on a socket ended.
enum Waited<T> {
    Ready(T),
    TimedOut,
    Failed(io::Error),
}

fn deadline(value: Option<&LoweredValue>, operation: &str, span: Span) -> Result<Option<Instant>, RuntimeError> {
    value
        .map(|value| {
            let duration = lowered_duration_arg(Some(value.clone()), operation, span)?;
            Ok(Instant::now().checked_add(Duration::from_millis(duration.millis)))
        })
        .transpose()
        .map(Option::flatten)
}

fn port(value: Option<LoweredValue>, operation: &str, span: Span) -> Result<u16, RuntimeError> {
    let port = lowered_int_arg(value, operation, span)?;
    u16::try_from(port).map_err(|_| {
        RuntimeError::new("invalid-argument", format!("{operation} port {port} is not between 0 and 65535"))
            .with_span(span)
    })
}

fn max_bytes_arg(value: Option<&LoweredValue>, operation: &str, span: Span) -> Result<usize, RuntimeError> {
    let max = lowered_int_arg(value.cloned(), operation, span)?;
    usize::try_from(max).ok().filter(|max| *max > 0).map(|max| max.min(MAX_READ)).ok_or_else(|| {
        RuntimeError::new("invalid-argument", format!("{operation} max_bytes must be positive")).with_span(span)
    })
}

/// The protocols to offer in a handshake, most wanted first.
#[cfg(feature = "net")]
fn alpn_arg(value: Option<&LoweredValue>, operation: &str, span: Span) -> Result<Vec<Vec<u8>>, RuntimeError> {
    let mismatch = |message: &str| RuntimeError::new("invalid-argument", format!("{operation} {message}")).with_span(span);
    let protocols = match value {
        None => return Ok(Vec::new()),
        Some(LoweredValue::List(protocols)) => protocols.as_slice(),
        Some(LoweredValue::SharedList(protocols)) => protocols.as_slice(),
        Some(_) => return Err(mismatch("expected alpn as a list of names")),
    };
    protocols.iter().map(|protocol| match protocol {
        LoweredValue::Str(name) if (1..=255).contains(&name.len()) => Ok(name.as_bytes().to_vec()),
        LoweredValue::StrView(view) if (1..=255).contains(&view.as_str().len()) => Ok(view.as_str().as_bytes().to_vec()),
        _ => Err(mismatch("alpn names must have 1 to 255 bytes")),
    }).collect()
}

fn failed(operation: &str, failure: SocketFailure, error: impl std::fmt::Display, span: Span) -> LoweredValue {
    lowered_result_err_value(socket_error(failure, format!("{operation}: {error}"), span))
}

fn closed(operation: &str, span: Span) -> LoweredValue {
    failed(operation, SocketFailure::Closed, "the socket is closed", span)
}

/// The listener a value names, whichever evaluator opened it.
fn shared_listener(value: Option<&LoweredValue>) -> Option<Arc<SharedListener>> {
    match value {
        Some(LoweredValue::NetSocket(handle)) => match &handle.endpoint {
            NetEndpoint::TcpListener { listener, .. } => listener.upgrade().filter(|listener| listener.is_open()),
            _ => None,
        },
        _ => None,
    }
}

impl Evaluator {
    pub(super) fn eval_lowered_net_socket(
        &mut self, op: RuntimeOp, mut values: NativeArgumentValues, span: Span,
    ) -> Result<ControlFlow<LoweredValue, LoweredValue>, RuntimeError> {
        self.service_pending_signal(span)?;
        let value = match op {
            RuntimeOp::NetListen => self.net_listen(&mut values, span)?,
            RuntimeOp::NetConnect => self.net_connect(&mut values, span)?,
            RuntimeOp::NetOpen => self.net_open(&mut values, span)?,
            RuntimeOp::NetHttpRead => self.net_http_read(&values, span)?,
            RuntimeOp::NetTcpAccept => self.net_tcp_accept(&values, span)?,
            RuntimeOp::NetTcpRecv => self.net_tcp_recv(&values, span)?,
            RuntimeOp::NetTcpSend => self.net_tcp_send(&values, span)?,
            RuntimeOp::NetTcpSendSome => self.net_tcp_send_some(&values, span)?,
            RuntimeOp::NetWaitReady => self.net_wait_ready(&values, span)?,
            RuntimeOp::NetWaitAny => self.net_wait_any(&values, span)?,
            RuntimeOp::NetTcpShutdown => self.net_tcp_shutdown(&values, span)?,
            RuntimeOp::NetTcpTlsAccept => self.net_tcp_tls_accept(&values, span)?,
            RuntimeOp::NetTcpTlsConnect => self.net_tcp_tls_connect(&values, span)?,
            RuntimeOp::NetTcpAlpn => self.net_tcp_alpn(&values, span),
            #[cfg(feature = "net")]
            RuntimeOp::NetHttp2Client | RuntimeOp::NetHttp2Server => self.net_http2_start(&values, op == RuntimeOp::NetHttp2Server, span)?,
            #[cfg(feature = "net")]
            RuntimeOp::NetHttp2NextEvent | RuntimeOp::NetHttp2Request | RuntimeOp::NetHttp2Respond | RuntimeOp::NetHttp2Send
            | RuntimeOp::NetHttp2SendSome | RuntimeOp::NetHttp2SendTrailers | RuntimeOp::NetHttp2Reset
            | RuntimeOp::NetHttp2Pause | RuntimeOp::NetHttp2Finish => self.net_http2_call(op, &values, span)?,
            #[cfg(not(feature = "net"))]
            RuntimeOp::NetHttp2Client | RuntimeOp::NetHttp2Server => {
                failed("http2", SocketFailure::Io, "network support is disabled in this build", span)
            }
            RuntimeOp::NetUdpBind => self.net_udp_bind(&values, span)?,
            RuntimeOp::NetUdpSendTo => self.net_udp_send_to(&values, span)?,
            RuntimeOp::NetUdpRecvFrom => self.net_udp_recv_from(&values, span)?,
            RuntimeOp::NetSocketClose | RuntimeOp::NetSocketCloseIfOpen => {
                let listener = shared_listener(values.first()).map(|listener| listener.close());
                let owned = self.socket_index(values.first()).and_then(|index| self.take_host_capability(index));
                let ended = match owned {
                    Some(super::super::HostCapability::Socket(NetSocket::TcpListener(_))) | None => listener == Some(true),
                    Some(_) => true,
                };
                if ended || op == RuntimeOp::NetSocketCloseIfOpen {
                    lowered_result_ok(LoweredValue::Unit)
                } else {
                    closed("close", span)
                }
            }
            _ => unreachable!("socket operation expected"),
        };
        Ok(ControlFlow::Continue(value))
    }

    fn net_listen(&mut self, values: &mut NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let port = port(values.pop(), "net.listen", span)?;
        let host = lowered_str_arg_owned(values.pop(), "", "net.listen", span)?;
        let addresses = match net_socket::resolve(&host, port) {
            Ok(addresses) => addresses,
            Err(error) => return Ok(failed("net.listen", SocketFailure::Resolve, error, span)),
        };
        let bound = net_socket::listen(&addresses)
            .and_then(|listener| Ok((listener.local_addr()?, listener)));
        Ok(match bound {
            Ok((local, listener)) => {
                let listener = SharedListener::new(listener);
                let endpoint = NetEndpoint::TcpListener { local, listener: Arc::downgrade(&listener) };
                self.own_socket(NetSocket::TcpListener(listener), endpoint)
            }
            Err(error) => failed("net.listen", SocketFailure::Io, error, span),
        })
    }

    fn net_connect(&mut self, values: &mut NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let timeout = if values.len() > 2 { values.pop() } else { None };
        let port = port(values.pop(), "net.connect", span)?;
        let host = lowered_str_arg_owned(values.pop(), "", "net.connect", span)?;
        let addresses = match net_socket::resolve(&host, port) {
            Ok(addresses) => addresses,
            Err(error) => return Ok(failed("net.connect", SocketFailure::Resolve, error, span)),
        };
        let deadline = deadline(timeout.as_ref(), "net.connect", span)?;
        let mut refusal = io::Error::new(ErrorKind::AddrNotAvailable, "the name has no address");
        for address in addresses {
            let stream = match net_socket::connect_start(address) {
                Ok(stream) => stream,
                Err(error) => {
                    refusal = error;
                    continue;
                }
            };
            match self.wait_socket(deadline, span, |_, slice| {
                if !net_socket::wait_ready(&stream, Readiness::Write, slice)? {
                    return Ok(None);
                }
                net_socket::connect_result(&stream)?;
                Ok(Some(()))
            })? {
                Waited::Ready(()) => return Ok(self.own_connection(stream, address, "net.connect", span)),
                Waited::TimedOut => {
                    return Ok(failed("net.connect", SocketFailure::ConnectTimeout, format!("{address}: timed out"), span));
                }
                Waited::Failed(error) => refusal = error,
            }
        }
        Ok(failed("net.connect", SocketFailure::Connect, format!("{host}:{port}: {refusal}"), span))
    }

    fn net_tcp_accept(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let Some(listener) = shared_listener(values.first()) else {
            return Ok(closed("accept", span));
        };
        let deadline = deadline(values.get(1), "accept", span)?;
        let accepted = self.wait_socket(deadline, span, |_, slice| listener.accept(slice))?;
        Ok(match accepted {
            Waited::Failed(_) if !listener.is_open() => closed("accept", span),
            Waited::Ready((stream, peer)) => self.own_connection(stream, peer, "accept", span),
            Waited::TimedOut => failed("accept", SocketFailure::Timeout, "no connection arrived in time", span),
            Waited::Failed(error) => failed("accept", SocketFailure::Io, error, span),
        })
    }

    #[cfg(feature = "net")]
    fn net_open(&mut self, values: &mut NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let record = super::lowered_record_arg(values.pop(), "net.open", span)?;
        let options = self.net_call_options(&record, span)?;
        let limited = record.contains_key("max_body_bytes");
        let mut request = self.net_request_from_record(record, span)?;
        if request.truncate_body {
            return Err(RuntimeError::new("invalid-argument", "net.open does not take truncate_body").with_span(span));
        }
        if !limited {
            request.max_body_bytes = u64::MAX;
        }
        if let Err(error) = net::validate_request(&request, span) {
            return Ok(lowered_result_err_value(error));
        }
        let opened = self.net_agent(&options, span).and_then(|agent| {
            net::open_response(self.net_runtime.as_mut().expect("net agent initializes runtime"), agent, request, span)
        });
        let response = match opened {
            Ok(response) => response,
            Err(error) => return Ok(lowered_result_err_value(error)),
        };
        Ok(match self.wait_socket(None, span, |_, slice| Ok(response.wait_head(slice)))? {
            Waited::Ready(Ok(head)) => {
                let head = Arc::new(net::response_record(head));
                self.own_socket(NetSocket::HttpStream(response), NetEndpoint::HttpStream { head })
            }
            Waited::Ready(Err(error)) => lowered_result_err_value(net::runtime_error(error, span)),
            Waited::TimedOut | Waited::Failed(_) => unreachable!("the request bounds the wait for its head"),
        })
    }

    #[cfg(not(feature = "net"))]
    fn net_open(&mut self, _values: &mut NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        Ok(failed("net.open", SocketFailure::Io, "network support is disabled in this build", span))
    }

    #[cfg(feature = "net")]
    fn net_http_read(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let max_bytes = max_bytes_arg(values.get(1), "read", span)?;
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "read", span));
        };
        let deadline = deadline(values.get(2), "read", span)?;
        let read = self.wait_socket(deadline, span, |evaluator, slice| match evaluator.socket(index)? {
            NetSocket::HttpStream(response) => Ok(response.read(max_bytes, slice)),
            _ => Err(ErrorKind::NotConnected.into()),
        })?;
        Ok(match read {
            Waited::Ready(Ok(BodyRead::Bytes(bytes))) => lowered_result_ok(LoweredValue::Bytes(bytes.into())),
            Waited::Ready(Ok(BodyRead::End)) => lowered_result_ok(LoweredValue::Null),
            Waited::Ready(Err(error)) => lowered_result_err_value(net::runtime_error(error, span)),
            Waited::TimedOut => failed("read", SocketFailure::Timeout, "no body bytes arrived in time", span),
            Waited::Failed(error) => failed("read", SocketFailure::Io, error, span),
        })
    }

    #[cfg(not(feature = "net"))]
    fn net_http_read(&mut self, _values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        Ok(closed("read", span))
    }

    fn net_tcp_recv(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let max_bytes = max_bytes_arg(values.get(1), "recv", span)?;
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "recv", span));
        };
        let deadline = deadline(values.get(2), "recv", span)?;
        let mut buffer = vec![0; max_bytes];
        let read = self.wait_socket(deadline, span, |evaluator, slice| {
            evaluator.attempt_connection(index, slice, |connection| connection.recv(&mut buffer))
        })?;
        Ok(match read {
            Waited::Ready(count) => {
                buffer.truncate(count);
                lowered_result_ok(LoweredValue::Bytes(buffer.as_slice().into()))
            }
            Waited::TimedOut => failed("recv", SocketFailure::Timeout, "no bytes arrived in time", span),
            Waited::Failed(error) => failed("recv", SocketFailure::Io, error, span),
        })
    }

    fn net_tcp_send(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let data = match values.get(1) {
            Some(value) => super::lowered_bytes_arg(value, "send", span)?.to_vec(),
            None => return Err(RuntimeError::new("arity", "send expected data").with_span(span)),
        };
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "send", span));
        };
        let deadline = deadline(values.get(2), "send", span)?;
        let mut sent = 0;
        let written = self.wait_socket(deadline, span, |evaluator, slice| {
            evaluator.attempt_connection(index, slice, |connection| connection.send(&data, &mut sent))
        })?;
        Ok(match written {
            Waited::Ready(()) => lowered_result_ok(LoweredValue::Unit),
            Waited::TimedOut => failed("send", SocketFailure::Timeout, format!("sent {sent} of {} bytes", data.len()), span),
            Waited::Failed(error) => failed("send", SocketFailure::Io, error, span),
        })
    }

    fn net_tcp_send_some(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let data = match values.get(1) {
            Some(value) => super::lowered_bytes_arg(value, "send_some", span)?.to_vec(),
            None => return Err(RuntimeError::new("arity", "send_some expected data").with_span(span)),
        };
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "send_some", span));
        };
        let deadline = deadline(values.get(2), "send_some", span)?;
        let written = self.wait_socket(deadline, span, |evaluator, slice| {
            evaluator.attempt_connection(index, slice, |connection| connection.send_some(&data))
        })?;
        Ok(match written {
            Waited::Ready(count) => lowered_result_ok(LoweredValue::Int(count as i64)),
            Waited::TimedOut => failed("send_some", SocketFailure::Timeout, "no byte was taken in time", span),
            Waited::Failed(error) => failed("send_some", SocketFailure::Io, error, span),
        })
    }

    fn net_wait_ready(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        const OPERATION: &str = "net.wait_ready";
        let sockets = |position: usize| match values.get(position) {
            None => Ok(&[][..]),
            Some(LoweredValue::List(sockets)) => Ok(sockets.as_slice()),
            Some(LoweredValue::SharedList(sockets)) => Ok(sockets.as_slice()),
            Some(_) => Err(RuntimeError::new("type-error", "net.wait_ready expected lists of sockets").with_span(span)),
        };
        let mut connections = Vec::new();
        let mut counts = [0, 0];
        for (position, readiness) in [(0, Readiness::Read), (1, Readiness::Write)] {
            for socket in sockets(position)? {
                let Some(index) = self.socket_index(Some(socket)) else {
                    return Ok(self.unusable_socket(Some(socket), OPERATION, span));
                };
                connections.push((index, readiness));
                counts[position] += 1;
            }
        }
        let mut listeners = Vec::new();
        for socket in sockets(2)? {
            let Some(listener) = shared_listener(Some(socket)) else {
                return Ok(closed(OPERATION, span));
            };
            listeners.push(listener);
        }
        let sessions = sockets(4)?.iter().map(|socket| self.socket_index(Some(socket)).ok_or(socket)).collect::<Result<Vec<_>, _>>();
        let sessions = match sessions {
            Ok(sessions) => sessions,
            Err(socket) => return Ok(self.unusable_socket(Some(socket), OPERATION, span)),
        };
        let deadline = deadline(values.get(3), OPERATION, span)?;
        let waited = self.wait_socket(deadline, span, |evaluator, slice| {
            // `send_some` may have left TLS records queued, and the peer may need
            // them before it sends anything, so the wait goes on with them.
            let mut ready = Vec::with_capacity(connections.len() + listeners.len() + sessions.len());
            let mut queued = Vec::with_capacity(connections.len());
            for (index, readiness) in &connections {
                let connection = evaluator.connection(*index)?;
                let flushed = connection.flush();
                ready.push(flushed.is_err() || matches!(readiness, Readiness::Read) && connection.has_unread());
                queued.push(matches!(flushed, Ok(false)));
            }
            ready.resize(connections.len() + listeners.len(), false);
            #[cfg(not(feature = "net"))]
            let has_more = false;
            #[cfg(feature = "net")]
            let mut has_more = false;
            // For HTTP/2 an event decides, not the socket: much of what arrives
            // is no event, and an event may already be here.
            #[cfg(feature = "net")]
            for index in &sessions {
                let http2 = evaluator.http2_socket(*index)?;
                ready.push(http2.is_ready());
                has_more |= http2.has_more();
            }
            // Copied for one slice at a time: a copy keeps the port open on macOS.
            let ports = listeners.iter().map(|listener| listener.socket()).collect::<io::Result<Vec<_>>>()?;
            let mut waits = Vec::with_capacity(ready.capacity());
            for ((index, readiness), queued) in connections.iter().zip(&queued) {
                let NetSocket::TcpConnection(connection) = evaluator.socket(*index)? else {
                    return Err(ErrorKind::NotConnected.into());
                };
                let events = if *queued { readiness.flags() | Readiness::Write.flags() } else { readiness.flags() };
                waits.push((connection.socket().as_fd(), events));
            }
            waits.extend(ports.iter().map(|port| (port.as_fd(), Readiness::Read.flags())));
            #[cfg(feature = "net")]
            for index in &sessions {
                let NetSocket::Http2(http2) = evaluator.socket(*index)? else {
                    return Err(ErrorKind::NotConnected.into());
                };
                waits.push((http2.socket().as_fd(), http2.events()));
            }
            let limit = if has_more || ready.contains(&true) { Duration::ZERO } else { slice };
            let events = net_socket::wait_any_ready(&waits, limit)?;
            if listeners.iter().any(|listener| !listener.is_open()) {
                return Err(ErrorKind::NotConnected.into());
            }
            let sockets = events.len() - sessions.len();
            queued.resize(sockets, false);
            for ((ready, queued), mut events) in ready.iter_mut().zip(queued).zip(events) {
                if queued {
                    events.remove(Readiness::Write.flags());
                }
                *ready |= !events.is_empty();
            }
            Ok(ready.contains(&true).then_some(ready))
        })?;
        let ready = match waited {
            Waited::Ready(ready) => ready,
            Waited::TimedOut => vec![false; connections.len() + listeners.len() + sessions.len()],
            Waited::Failed(_) if listeners.iter().any(|listener| !listener.is_open()) => return Ok(closed(OPERATION, span)),
            Waited::Failed(error) => return Ok(failed(OPERATION, SocketFailure::Io, error, span)),
        };
        let (readable, rest) = ready.split_at(counts[0]);
        let (writable, rest) = rest.split_at(counts[1]);
        let (listening, http2) = rest.split_at(listeners.len());
        let positions = |ready: &[bool]| {
            LoweredValue::List(ready.iter().enumerate().filter(|(_, ready)| **ready).map(|(position, _)| LoweredValue::Int(position as i64)).collect())
        };
        Ok(lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from("readable"), positions(readable)),
            (Arc::from("writable"), positions(writable)),
            (Arc::from("listeners"), positions(listening)),
            (Arc::from("http2"), positions(http2)),
        ])))))
    }

    fn net_wait_any(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        const OPERATION: &str = "net.wait_any";
        let lists = |position: usize| match values.get(position) {
            None => Ok(&[][..]),
            Some(LoweredValue::List(sockets)) => Ok(sockets.as_slice()),
            Some(LoweredValue::SharedList(sockets)) => Ok(sockets.as_slice()),
            Some(_) => Err(RuntimeError::new("type-error", "net.wait_any expected lists of sockets or files").with_span(span)),
        };
        let mut udp_reads = Vec::new();
        for socket in lists(0)? {
            let Some(index) = self.socket_index(Some(socket)) else {
                return Ok(self.unusable_socket(Some(socket), OPERATION, span));
            };
            udp_reads.push(index);
        }
        let mut udp_writes = Vec::new();
        for socket in lists(1)? {
            let Some(index) = self.socket_index(Some(socket)) else {
                return Ok(self.unusable_socket(Some(socket), OPERATION, span));
            };
            udp_writes.push(index);
        }
        let mut connections = Vec::new();
        let mut counts = [0, 0];
        for (position, readiness) in [(2, Readiness::Read), (3, Readiness::Write)] {
            for socket in lists(position)? {
                let Some(index) = self.socket_index(Some(socket)) else {
                    return Ok(self.unusable_socket(Some(socket), OPERATION, span));
                };
                connections.push((index, readiness));
                counts[position - 2] += 1;
            }
        }
        let mut listeners = Vec::new();
        for socket in lists(4)? {
            let Some(listener) = shared_listener(Some(socket)) else {
                return Ok(closed(OPERATION, span));
            };
            listeners.push(listener);
        }
        let mut files = Vec::new();
        for file in lists(5)? {
            let Some(index) = self.file_index(Some(file)) else {
                return Ok(self.unusable_file(Some(file), OPERATION, span));
            };
            files.push(index);
        }
        let deadline = deadline(values.get(6), OPERATION, span)?;
        let total = connections.len() + listeners.len() + files.len() + udp_reads.len() + udp_writes.len();
        let waited = self.wait_socket(deadline, span, |evaluator, slice| {
            // `send_some` may have left TLS records queued, and the peer may need
            // them before it sends anything, so the wait goes on with them.
            let mut ready = Vec::with_capacity(total);
            let mut queued = Vec::with_capacity(connections.len());
            for (index, readiness) in &connections {
                let connection = evaluator.connection(*index)?;
                let flushed = connection.flush();
                ready.push(flushed.is_err() || matches!(readiness, Readiness::Read) && connection.has_unread());
                queued.push(matches!(flushed, Ok(false)));
            }
            ready.resize(total, false);
            // Copied for one slice at a time: a copy keeps the port open on macOS.
            let ports = listeners.iter().map(|listener| listener.socket()).collect::<io::Result<Vec<_>>>()?;
            let mut waits = Vec::with_capacity(total);
            for ((index, readiness), queued) in connections.iter().zip(&queued) {
                let NetSocket::TcpConnection(connection) = evaluator.socket(*index)? else {
                    return Err(ErrorKind::NotConnected.into());
                };
                let events = if *queued { readiness.flags() | Readiness::Write.flags() } else { readiness.flags() };
                waits.push((connection.socket().as_fd(), events));
            }
            waits.extend(ports.iter().map(|port| (port.as_fd(), Readiness::Read.flags())));
            for &index in &files {
                let Some(super::super::HostCapability::File(file)) = evaluator.host_capabilities.get(&index).map(|entry| &entry.value) else {
                    return Err(ErrorKind::NotConnected.into());
                };
                waits.push((file.as_fd(), Readiness::Read.flags()));
            }
            for (index, readiness) in udp_reads.iter().map(|&index| (index, Readiness::Read)).chain(udp_writes.iter().map(|&index| (index, Readiness::Write))) {
                let NetSocket::Udp(socket) = evaluator.socket(index)? else {
                    return Err(ErrorKind::NotConnected.into());
                };
                waits.push((socket.as_fd(), readiness.flags()));
            }
            let limit = if ready.contains(&true) { Duration::ZERO } else { slice };
            let events = net_socket::wait_any_ready(&waits, limit)?;
            if listeners.iter().any(|listener| !listener.is_open()) {
                return Err(ErrorKind::NotConnected.into());
            }
            queued.resize(total, false);
            for ((ready, queued), mut events) in ready.iter_mut().zip(queued).zip(events) {
                if queued {
                    events.remove(Readiness::Write.flags());
                }
                *ready |= !events.is_empty();
            }
            Ok(ready.contains(&true).then_some(ready))
        })?;
        let ready = match waited {
            Waited::Ready(ready) => ready,
            Waited::TimedOut => vec![false; total],
            Waited::Failed(_) if listeners.iter().any(|listener| !listener.is_open()) => return Ok(closed(OPERATION, span)),
            Waited::Failed(error) => return Ok(failed(OPERATION, SocketFailure::Io, error, span)),
        };
        let (tls_readable, rest) = ready.split_at(counts[0]);
        let (tls_writable, rest) = rest.split_at(counts[1]);
        let (listening, rest) = rest.split_at(listeners.len());
        let (files_ready, rest) = rest.split_at(files.len());
        let (udp_readable, udp_writable) = rest.split_at(udp_reads.len());
        let positions = |ready: &[bool]| {
            LoweredValue::List(ready.iter().enumerate().filter(|(_, ready)| **ready).map(|(position, _)| LoweredValue::Int(position as i64)).collect())
        };
        Ok(lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
            (Arc::from("udp_readable"), positions(udp_readable)),
            (Arc::from("udp_writable"), positions(udp_writable)),
            (Arc::from("readable"), positions(tls_readable)),
            (Arc::from("writable"), positions(tls_writable)),
            (Arc::from("listeners"), positions(listening)),
            (Arc::from("files"), positions(files_ready)),
        ])))))
    }

    fn net_tcp_shutdown(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let how = match values.get(1) {
            None => Shutdown::Write,
            Some(LoweredValue::Tag(tag)) if tag.type_name == Name::intern(xsh_registry::enums::NET_SHUTDOWN) => {
                match tag.name.as_ref() {
                    "Read" => Shutdown::Read,
                    "Write" => Shutdown::Write,
                    "Both" => Shutdown::Both,
                    _ => return Err(RuntimeError::new("type-error", "unknown net.Shutdown variant").with_span(span)),
                }
            }
            Some(_) => return Err(RuntimeError::new("type-error", "shutdown expected net.Shutdown").with_span(span)),
        };
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "shutdown", span));
        };
        let ended = match self.connection(index).and_then(|connection| connection.shutdown(how)) {
            Ok(Step::Done(())) => Waited::Ready(()),
            Ok(Step::Blocked(_)) => self.wait_socket(None, span, |evaluator, slice| {
                evaluator.attempt_connection(index, slice, |connection| connection.shutdown(how))
            })?,
            Err(error) => Waited::Failed(error),
        };
        Ok(match ended {
            Waited::Ready(()) => lowered_result_ok(LoweredValue::Unit),
            Waited::TimedOut => failed("shutdown", SocketFailure::Timeout, "the connection was not shut down in time", span),
            Waited::Failed(error) => failed("shutdown", SocketFailure::Io, error, span),
        })
    }

    #[cfg(feature = "net")]
    fn net_tcp_tls_accept(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let (Some(cert_chain), Some(key)) = (values.get(1), values.get(2)) else {
            return Err(RuntimeError::new("arity", "tls_accept expected cert_chain and key").with_span(span));
        };
        let cert_chain = self.host_path(&super::lowered_path_arg(cert_chain.clone(), "tls_accept", span)?);
        let key = self.host_path(&super::lowered_path_arg(key.clone(), "tls_accept", span)?);
        let deadline = deadline(values.get(3), "tls_accept", span)?;
        let version = match values.get(4) {
            None => None,
            Some(LoweredValue::Tag(tag)) if tag.type_name == Name::intern(xsh_registry::enums::NET_TLS_VERSION) => {
                match tag.name.as_ref() {
                    "Tls12" => Some(xsh_net::TlsVersion::Tls12),
                    "Tls13" => Some(xsh_net::TlsVersion::Tls13),
                    _ => return Err(RuntimeError::new("type-error", "unknown net.TlsVersion variant").with_span(span)),
                }
            }
            Some(_) => return Err(RuntimeError::new("type-error", "tls_accept expected net.TlsVersion").with_span(span)),
        };
        let alpn = alpn_arg(values.get(5), "tls_accept", span)?;
        let client_ca = match values.get(6) {
            None | Some(LoweredValue::Null) => None,
            Some(value) => Some(self.host_path(&super::lowered_path_arg(value.clone(), "tls_accept", span)?)),
        };
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "tls_accept", span));
        };
        let credentials = match xsh_net::TlsServerCredentials::load(&cert_chain, &key, version, alpn, client_ca.as_deref()) {
            Ok(credentials) => credentials,
            Err(error) => return Ok(lowered_result_err_value(crate::modules::net::runtime_error(error, span))),
        };
        self.start_tls(index, "tls_accept", deadline, span, |stream| credentials.accept(stream), |error| match error.kind() {
            ErrorKind::InvalidData => (SocketFailure::Tls, error.to_string()),
            ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => {
                (SocketFailure::Io, "the client closed the connection during the handshake".into())
            }
            _ => (SocketFailure::Io, error.to_string()),
        })
    }

    #[cfg(feature = "net")]
    fn net_tcp_tls_connect(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let server_name = lowered_str_arg_owned(values.get(1).cloned(), "", "tls_connect", span)?;
        let ca_certificate = values
            .get(2)
            .map(|path| super::lowered_path_arg(path.clone(), "tls_connect", span).map(|path| self.host_path(&path)))
            .transpose()?;
        let deadline = deadline(values.get(3), "tls_connect", span)?;
        let alpn = alpn_arg(values.get(4), "tls_connect", span)?;
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "tls_connect", span));
        };
        let trust = xsh_net::TlsClientTrust { ca_certificate, system_ca_file: self.ssl_cert_file_from_env() };
        let connect = |stream| xsh_net::tls_connect(stream, &server_name, trust, alpn);
        self.start_tls(index, "tls_connect", deadline, span, connect, |error| match error.kind() {
            ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => {
                (SocketFailure::Io, "the server closed the connection during the handshake".into())
            }
            _ => {
                let error = xsh_net::client_handshake_error(&error);
                let failure = match error.kind.as_str() {
                    "net-certificate" => SocketFailure::Certificate,
                    "net-tls" => SocketFailure::Tls,
                    _ => SocketFailure::Io,
                };
                (failure, error.message)
            }
        })
    }

    fn net_tcp_alpn(&mut self, values: &NativeArgumentValues, span: Span) -> LoweredValue {
        let Some(index) = self.socket_index(values.first()) else {
            return self.unusable_socket(values.first(), "alpn", span);
        };
        match self.connection(index) {
            #[cfg(feature = "net")]
            Ok(Connection::Tls(session)) => lowered_result_ok(session.alpn().map_or(LoweredValue::Null, |protocol| {
                LoweredValue::Str(String::from_utf8_lossy(protocol).into_owned().into())
            })),
            Ok(Connection::Plain(_)) => lowered_result_ok(LoweredValue::Null),
            Err(error) => failed("alpn", SocketFailure::Io, error, span),
        }
    }

    /// Replaces a plain connection with the TLS session `begin` starts on it.
    /// A failure to start one leaves the connection as it was, and one whose
    /// handshake does not finish closes it, so that nothing goes out in the
    /// clear afterwards.
    #[cfg(feature = "net")]
    fn start_tls(
        &mut self,
        index: usize,
        operation: &str,
        deadline: Option<Instant>,
        span: Span,
        begin: impl FnOnce(TcpStream) -> xsh_net::NetResult<xsh_net::TlsStream>,
        explain: impl FnOnce(io::Error) -> (SocketFailure, String),
    ) -> Result<LoweredValue, RuntimeError> {
        let stream = match self.connection(index) {
            Ok(Connection::Plain(stream)) => stream.try_clone(),
            Ok(Connection::Tls(_)) => {
                return Ok(failed(operation, SocketFailure::Tls, "the connection already uses TLS", span));
            }
            Err(error) => Err(error),
        };
        let session = match stream {
            Ok(stream) => begin(stream),
            Err(error) => return Ok(failed(operation, SocketFailure::Io, error, span)),
        };
        let session = match session {
            Ok(session) => session,
            Err(error) => return Ok(lowered_result_err_value(crate::modules::net::runtime_error(error, span))),
        };
        if let Err(error) = self.replace_connection(index, Connection::Tls(Box::new(session))) {
            return Ok(failed(operation, SocketFailure::Io, error, span));
        }
        let shaken = self.wait_socket(deadline, span, |evaluator, slice| {
            evaluator.attempt_connection(index, slice, |connection| match connection {
                Connection::Tls(session) => Ok(session.handshake()?.into()),
                Connection::Plain(_) => Err(ErrorKind::NotConnected.into()),
            })
        });
        if !matches!(shaken, Ok(Waited::Ready(()))) {
            self.take_host_capability(index);
        }
        Ok(match shaken? {
            Waited::Ready(()) => lowered_result_ok(LoweredValue::Unit),
            Waited::TimedOut => failed(operation, SocketFailure::Timeout, "the handshake did not finish in time", span),
            Waited::Failed(error) => {
                let (failure, message) = explain(error);
                failed(operation, failure, message, span)
            }
        })
    }

    #[cfg(not(feature = "net"))]
    fn net_tcp_tls_accept(&mut self, _values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        Ok(failed("tls_accept", SocketFailure::Tls, "network support is disabled in this build", span))
    }

    #[cfg(not(feature = "net"))]
    fn net_tcp_tls_connect(&mut self, _values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        Ok(failed("tls_connect", SocketFailure::Tls, "network support is disabled in this build", span))
    }

    fn net_udp_bind(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let host = lowered_str_arg_owned(values.first().cloned(), "", "net.udp_bind", span)?;
        let port = port(values.get(1).cloned(), "net.udp_bind", span)?;
        let interface = values
            .get(2)
            .map(|value| lowered_str_arg_owned(Some(value.clone()), "", "net.udp_bind", span))
            .transpose()?;
        let broadcast = lowered_bool_arg_or(values.get(3).cloned(), false, "net.udp_bind", span)?;
        let addresses = match net_socket::resolve(&host, port) {
            Ok(addresses) => addresses,
            Err(error) => return Ok(failed("net.udp_bind", SocketFailure::Resolve, error, span)),
        };
        let bound = net_socket::udp_bind(&addresses, interface.as_deref(), broadcast)
            .and_then(|socket| Ok((socket.local_addr()?, socket)));
        Ok(match bound {
            Ok((local, socket)) => self.own_socket(NetSocket::Udp(socket), NetEndpoint::UdpSocket { local }),
            Err(error) => failed("net.udp_bind", SocketFailure::Io, error, span),
        })
    }

    fn net_udp_send_to(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let data = match values.get(1) {
            Some(value) => super::lowered_bytes_arg(value, "send_to", span)?.to_vec(),
            None => return Err(RuntimeError::new("arity", "send_to expected data").with_span(span)),
        };
        let host = lowered_str_arg_owned(values.get(2).cloned(), "", "send_to", span)?;
        let port = port(values.get(3).cloned(), "send_to", span)?;
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "send_to", span));
        };
        let addresses = match net_socket::resolve(&host, port) {
            Ok(addresses) => addresses,
            Err(error) => return Ok(failed("send_to", SocketFailure::Resolve, error, span)),
        };
        let local = match self.datagram_socket(index).and_then(UdpSocket::local_addr) {
            Ok(local) => local,
            Err(error) => return Ok(failed("send_to", SocketFailure::Io, error, span)),
        };
        let Some(address) = addresses.into_iter().find(|address| address.is_ipv4() == local.is_ipv4()) else {
            return Ok(failed("send_to", SocketFailure::Resolve, format!("{host} has no address of the socket's family"), span));
        };
        let sent = self.wait_socket(None, span, |evaluator, slice| {
            let socket = evaluator.datagram_socket(index)?;
            match socket.send_to(&data, address) {
                Ok(count) => Ok(Some(count)),
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    net_socket::wait_ready(socket, Readiness::Write, slice)?;
                    Ok(None)
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => Ok(None),
                Err(error) => Err(error),
            }
        })?;
        Ok(match sent {
            Waited::Ready(count) => lowered_result_ok(LoweredValue::Int(count as i64)),
            Waited::TimedOut => failed("send_to", SocketFailure::Timeout, "the datagram was not sent in time", span),
            Waited::Failed(error) => failed("send_to", SocketFailure::Io, format!("{address}: {error}"), span),
        })
    }

    fn net_udp_recv_from(&mut self, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), "recv_from", span));
        };
        let deadline = deadline(values.get(1), "recv_from", span)?;
        let mut buffer = vec![0; MAX_DATAGRAM];
        let received = self.wait_socket(deadline, span, |evaluator, slice| {
            let socket = evaluator.datagram_socket(index)?;
            match socket.recv_from(&mut buffer) {
                Ok(received) => Ok(Some(received)),
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    net_socket::wait_ready(socket, Readiness::Read, slice)?;
                    Ok(None)
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => Ok(None),
                Err(error) => Err(error),
            }
        })?;
        Ok(match received {
            Waited::Ready((count, sender)) => lowered_result_ok(LoweredValue::Record(Arc::new(BTreeMap::from([
                (Arc::from("data"), LoweredValue::Bytes(buffer[..count].into())),
                (Arc::from("host"), LoweredValue::Str(sender.ip().to_string().into())),
                (Arc::from("port"), LoweredValue::Int(i64::from(sender.port()))),
            ])))),
            Waited::TimedOut => failed("recv_from", SocketFailure::Timeout, "no datagram arrived in time", span),
            Waited::Failed(error) => failed("recv_from", SocketFailure::Io, error, span),
        })
    }

    /// Repeats `attempt`, which blocks for no longer than the slice it is
    /// given, until it yields a value or `deadline` passes. Signals,
    /// cancellation and `within` deadlines end the wait between attempts.
    fn wait_socket<T>(
        &mut self,
        deadline: Option<Instant>,
        span: Span,
        mut attempt: impl FnMut(&mut Self, Duration) -> io::Result<Option<T>>,
    ) -> Result<Waited<T>, RuntimeError> {
        self.network_wait_depth += 1;
        let waited = loop {
            if let Err(error) = self.service_pending_signal(span).and_then(|()| self.blocking_wait_abort(span)) {
                break Err(error);
            }
            let slice = deadline.map_or(WAIT_SLICE, |at| at.saturating_duration_since(Instant::now()).min(WAIT_SLICE));
            match attempt(self, slice) {
                Ok(Some(value)) => break Ok(Waited::Ready(value)),
                Ok(None) if deadline.is_some_and(|at| Instant::now() >= at) => break Ok(Waited::TimedOut),
                Ok(None) => {}
                Err(error) => break Ok(Waited::Failed(error)),
            }
        };
        self.network_wait_depth -= 1;
        waited
    }

    fn own_socket(&mut self, socket: NetSocket, endpoint: NetEndpoint) -> LoweredValue {
        let id = self.push_host_capability(super::super::HostCapability::Socket(socket));
        lowered_result_ok(LoweredValue::NetSocket(Box::new(NetSocketValue {
            id, owner: Arc::clone(&self.resource_owner), endpoint,
        })))
    }

    fn own_connection(&mut self, stream: TcpStream, peer: SocketAddr, operation: &str, span: Span) -> LoweredValue {
        match stream.local_addr() {
            Ok(local) => self.own_socket(
                NetSocket::TcpConnection(Connection::Plain(stream)), NetEndpoint::TcpConnection { local, peer },
            ),
            Err(error) => failed(operation, SocketFailure::Io, error, span),
        }
    }

    /// The slot of a socket this evaluator still holds open.
    fn socket_index(&self, value: Option<&LoweredValue>) -> Option<usize> {
        let Some(LoweredValue::NetSocket(handle)) = value else {
            return None;
        };
        if !Arc::ptr_eq(&handle.owner, &self.resource_owner) {
            return None;
        }
        let index = usize::try_from(handle.id.checked_sub(1)?).ok()?;
        self.socket(index).is_ok().then_some(index)
    }

    /// Reports a socket this evaluator cannot use: one it closed, or one that
    /// another evaluator opened, as a `par-map` worker sees a captured socket.
    fn unusable_socket(&self, value: Option<&LoweredValue>, operation: &str, span: Span) -> LoweredValue {
        match value {
            Some(LoweredValue::NetSocket(handle)) if !Arc::ptr_eq(&handle.owner, &self.resource_owner) => failed(
                operation, SocketFailure::Closed, "the socket belongs to the worker or script that opened it", span,
            ),
            _ => closed(operation, span),
        }
    }

    /// The slot of a file this evaluator still holds open.
    fn file_index(&self, value: Option<&LoweredValue>) -> Option<usize> {
        let Some(LoweredValue::FsFile(handle)) = value else {
            return None;
        };
        if !Arc::ptr_eq(&handle.owner, &self.resource_owner) {
            return None;
        }
        let index = usize::try_from(handle.id.checked_sub(1)?).ok()?;
        matches!(self.host_capabilities.get(&index).map(|entry| &entry.value), Some(super::super::HostCapability::File(_))).then_some(index)
    }

    /// Reports a file this evaluator cannot use: one it closed, or one that
    /// another evaluator opened, as a `par-map` worker sees a captured handle.
    fn unusable_file(&self, value: Option<&LoweredValue>, operation: &str, span: Span) -> LoweredValue {
        match value {
            Some(LoweredValue::FsFile(handle)) if !Arc::ptr_eq(&handle.owner, &self.resource_owner) => failed(
                operation, SocketFailure::Closed, "the file belongs to the worker or script that opened it", span,
            ),
            _ => failed(operation, SocketFailure::Closed, "the file is closed", span),
        }
    }

    fn socket(&self, index: usize) -> io::Result<&NetSocket> {
        match self.host_capabilities.get(&index) {
            Some(super::super::OwnedHostCapability { value: super::super::HostCapability::Socket(socket), .. }) => Ok(socket),
            _ => Err(io::Error::new(ErrorKind::NotConnected, "the socket is closed")),
        }
    }

    fn connection(&mut self, index: usize) -> io::Result<&mut Connection> {
        match self.host_capabilities.get_mut(&index) {
            Some(super::super::OwnedHostCapability {
                value: super::super::HostCapability::Socket(NetSocket::TcpConnection(connection)), ..
            }) => Ok(connection),
            _ => Err(io::Error::new(ErrorKind::NotConnected, "the socket is closed")),
        }
    }

    #[cfg(feature = "net")]
    fn replace_connection(&mut self, index: usize, replacement: Connection) -> io::Result<()> {
        *self.connection(index)? = replacement;
        Ok(())
    }

    /// One nonblocking `call` on a connection, followed by a wait of at most
    /// `slice` for the direction it is blocked on.
    fn attempt_connection<T>(
        &mut self,
        index: usize,
        slice: Duration,
        call: impl FnOnce(&mut Connection) -> io::Result<Step<T>>,
    ) -> io::Result<Option<T>> {
        let connection = self.connection(index)?;
        match call(connection)? {
            Step::Done(value) => Ok(Some(value)),
            Step::Blocked(readiness) => {
                net_socket::wait_ready(connection.socket(), readiness, slice)?;
                Ok(None)
            }
        }
    }

    fn datagram_socket(&self, index: usize) -> io::Result<&UdpSocket> {
        match self.socket(index)? {
            NetSocket::Udp(socket) => Ok(socket),
            _ => Err(ErrorKind::NotConnected.into()),
        }
    }
}
