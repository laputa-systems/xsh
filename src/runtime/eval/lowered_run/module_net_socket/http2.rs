//! HTTP/2 connections. Streams are numbers and everything the peer does is an
//! event, so one call can wait on any number of streams.

use super::{
    Connection, TcpStream, io, ErrorKind, Shutdown, Step, Readiness, Duration, net_socket, AsFd,
    LoweredValue, Arc, Name, Span, RuntimeError, failed, SocketFailure, lowered_result_err_value,
    net, Evaluator, NativeArgumentValues, closed, NetEndpoint, NetSocket, RuntimeOp,
    lowered_int_arg, lowered_bool_arg_or, deadline, lowered_result_ok, Instant, Waited,
    lowered_str_arg_owned,
};
use crate::runtime::eval::LoweredTagValue;
use crate::runtime::value::Value;
use xsh_net::{Http2Event, Http2Refusal, Http2Session, Http2Step, Http2Transport, NetHeader};

const CANCEL: i64 = 8;

/// A session and the socket to wait on for it.
pub(crate) struct Http2Socket {
    session: Http2Session<Connection>,
    socket: TcpStream,
}

impl std::fmt::Debug for Http2Socket {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Http2Socket").field("session", &self.session).finish_non_exhaustive()
    }
}

impl Http2Transport for Connection {
    fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        finished(Self::recv(self, buffer)?)
    }

    fn send_some(&mut self, data: &[u8]) -> io::Result<usize> {
        finished(Self::send_some(self, data)?)
    }

    fn flush(&mut self) -> io::Result<()> {
        if Self::flush(self)? { Ok(()) } else { Err(ErrorKind::WouldBlock.into()) }
    }

    fn shutdown(&mut self) -> io::Result<()> {
        finished(Self::shutdown(self, Shutdown::Write)?)
    }
}

fn finished<T>(step: Step<T>) -> io::Result<T> {
    match step {
        Step::Done(value) => Ok(value),
        Step::Blocked(_) => Err(ErrorKind::WouldBlock.into()),
    }
}

impl Http2Socket {
    pub(crate) fn socket(&self) -> &TcpStream {
        &self.socket
    }

    /// Whether the next event is there. Also answers the peer and sends what
    /// is queued.
    pub(crate) fn is_ready(&mut self) -> bool {
        self.session.is_ready()
    }

    /// Whether the session stopped before it had read all there is.
    pub(crate) fn has_more(&self) -> bool {
        self.session.has_more()
    }

    /// What the session waits for on its socket.
    pub(crate) fn events(&self) -> rustix::event::PollFlags {
        let (read, write) = self.session.wants();
        let read = read.then(|| Readiness::Read.flags());
        let write = write.then(|| Readiness::Write.flags());
        read.into_iter().chain(write).collect()
    }

    fn wait(&self, slice: Duration) -> io::Result<()> {
        let slice = if self.has_more() { Duration::ZERO } else { slice };
        net_socket::wait_any_ready(&[(self.socket.as_fd(), self.events())], slice).map(drop)
    }
}

fn text(value: impl Into<String>) -> LoweredValue {
    LoweredValue::Str(value.into().into())
}

fn record<const N: usize>(fields: [(&str, LoweredValue); N]) -> LoweredValue {
    LoweredValue::Record(Arc::new(fields.into_iter().map(|(name, value)| (Arc::from(name), value)).collect()))
}

fn header_values(headers: Vec<NetHeader>) -> LoweredValue {
    LoweredValue::List(headers.into_iter().map(|header| {
        record([("name", text(header.name)), ("value", text(header.value))])
    }).collect())
}

fn event_value(event: Http2Event) -> LoweredValue {
    let number = |value: u32| LoweredValue::Int(value.into());
    let (name, payload) = match event {
        Http2Event::Request { stream, method, path, authority, headers, end } => ("Request", record([
            ("id", number(stream)), ("method", text(method)), ("path", text(path)), ("authority", text(authority)),
            ("headers", header_values(headers)), ("end", LoweredValue::Bool(end)),
        ])),
        Http2Event::Response { stream, status, headers, end } => ("Response", record([
            ("id", number(stream)), ("status", LoweredValue::Int(status.into())),
            ("headers", header_values(headers)), ("end", LoweredValue::Bool(end)),
        ])),
        Http2Event::Data { stream, data, end } => ("Data", record([
            ("id", number(stream)), ("data", LoweredValue::Bytes(data.as_ref().into())), ("end", LoweredValue::Bool(end)),
        ])),
        Http2Event::Trailers { stream, headers } => ("Trailers", record([
            ("id", number(stream)), ("headers", header_values(headers)),
        ])),
        Http2Event::Reset { stream, code } => ("Reset", record([("id", number(stream)), ("code", number(code))])),
        Http2Event::Writable { stream } => ("Writable", record([("id", number(stream))])),
        Http2Event::Closed { code } => ("Closed", record([("code", number(code))])),
    };
    LoweredValue::Tag(Arc::new(LoweredTagValue {
        type_name: Name::intern(xsh_registry::enums::NET_HTTP2_EVENT), name: Arc::from(name), fields: smallvec::smallvec![payload], wire: None,
    }))
}

fn headers_arg(value: Option<&LoweredValue>, operation: &str, span: Span) -> Result<Vec<NetHeader>, RuntimeError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let mismatch = || RuntimeError::new("type-error", format!("{operation} expected headers as records of name and value")).with_span(span);
    let headers = match value {
        LoweredValue::List(headers) => headers.as_slice(),
        LoweredValue::SharedList(headers) => headers.as_slice(),
        _ => return Err(mismatch()),
    };
    headers.iter().map(|header| {
        let header = super::super::lowered_record_arg(Some(header.clone()), operation, span)?;
        let field = |name: &str| match header.get(name) {
            Some(Value::Str(value)) => Ok(value.to_string()),
            _ => Err(mismatch()),
        };
        Ok(NetHeader { name: field("name")?, value: field("value")? })
    }).collect()
}

fn data_arg<'a>(value: Option<&'a LoweredValue>, operation: &str, span: Span) -> Result<&'a [u8], RuntimeError> {
    let missing = || RuntimeError::new("arity", format!("{operation} expected data")).with_span(span);
    super::super::lowered_bytes_arg(value.ok_or_else(missing)?, operation, span)
}

/// The error value of a call the session refused, or the script's mistake.
fn refused(operation: &str, refusal: Http2Refusal, span: Span) -> Result<LoweredValue, RuntimeError> {
    match refusal {
        Http2Refusal::Ended(reason) => Ok(failed(operation, SocketFailure::Io, reason, span)),
        Http2Refusal::Header(reason) => Ok(lowered_result_err_value(net::header_error(format!("{operation}: {reason}"), span))),
        Http2Refusal::Misuse(reason) => Err(RuntimeError::new("invalid-argument", format!("{operation}: {reason}")).with_span(span)),
    }
}

impl Evaluator {
    pub(super) fn net_http2_start(&mut self, values: &NativeArgumentValues, is_server: bool, span: Span) -> Result<LoweredValue, RuntimeError> {
        let operation = if is_server { "http2_server" } else { "http2_client" };
        let (Some(index), Some(LoweredValue::NetSocket(handle))) = (self.socket_index(values.first()), values.first()) else {
            return Ok(self.unusable_socket(values.first(), operation, span));
        };
        let NetEndpoint::TcpConnection { local, peer } = handle.endpoint else {
            return Ok(closed(operation, span));
        };
        let (socket, secure) = match self.connection(index) {
            Ok(Connection::Plain(stream)) => (stream.try_clone(), false),
            Ok(Connection::Tls(session)) => {
                if let Err(error) = xsh_net::http2_not_agreed(session.alpn()) {
                    return Ok(lowered_result_err_value(net::runtime_error(error, span)));
                }
                (session.socket().try_clone(), true)
            }
            Err(error) => return Ok(failed(operation, SocketFailure::Io, error, span)),
        };
        let taken = socket.and_then(|socket| {
            let spare = Connection::Plain(socket.try_clone()?);
            Ok((std::mem::replace(self.connection(index)?, spare), socket))
        });
        let (connection, socket) = match taken {
            Ok(taken) => taken,
            Err(error) => return Ok(failed(operation, SocketFailure::Io, error, span)),
        };
        self.take_host_capability(index);
        let session = if is_server { Http2Session::server(connection, secure) } else { Http2Session::client(connection, secure) };
        Ok(self.own_socket(NetSocket::Http2(Box::new(Http2Socket { session, socket })), NetEndpoint::Http2Connection { local, peer }))
    }

    pub(super) fn http2_socket(&mut self, index: usize) -> io::Result<&mut Http2Socket> {
        match self.host_capabilities.get_mut(&index) {
            Some(super::super::super::OwnedHostCapability {
                value: super::super::super::HostCapability::Socket(NetSocket::Http2(socket)), ..
            }) => Ok(socket),
            _ => Err(io::Error::new(ErrorKind::NotConnected, "the socket is closed")),
        }
    }

    pub(super) fn net_http2_call(&mut self, op: RuntimeOp, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let operation = match op {
            RuntimeOp::NetHttp2NextEvent => "next_event",
            RuntimeOp::NetHttp2Request => "request",
            RuntimeOp::NetHttp2Respond => "respond",
            RuntimeOp::NetHttp2Send => "send",
            RuntimeOp::NetHttp2SendSome => "send_some",
            RuntimeOp::NetHttp2SendTrailers => "send_trailers",
            RuntimeOp::NetHttp2Reset => "reset",
            RuntimeOp::NetHttp2Pause => "pause",
            _ => "finish",
        };
        let Some(index) = self.socket_index(values.first()) else {
            return Ok(self.unusable_socket(values.first(), operation, span));
        };
        let int = |position: usize| lowered_int_arg(values.get(position).cloned(), operation, span);
        let flag = |position: usize, default: bool| lowered_bool_arg_or(values.get(position).cloned(), default, operation, span);
        let outcome = match op {
            RuntimeOp::NetHttp2NextEvent => return self.http2_next_event(index, deadline(values.get(1), operation, span)?, span),
            RuntimeOp::NetHttp2Request => return self.http2_request(index, values, span),
            RuntimeOp::NetHttp2Send => return self.http2_send(index, values, span),
            RuntimeOp::NetHttp2SendSome => return self.http2_send_some(index, values, span),
            RuntimeOp::NetHttp2Respond => {
                let headers = headers_arg(values.get(3), operation, span)?;
                let (stream, status, end) = (int(1)?, int(2)?, flag(4, false)?);
                self.http2_socket(index).map(|http2| http2.session.respond(stream, status, &headers, end))
            }
            RuntimeOp::NetHttp2SendTrailers => {
                let headers = headers_arg(values.get(2), operation, span)?;
                let stream = int(1)?;
                self.http2_socket(index).map(|http2| http2.session.send_trailers(stream, &headers))
            }
            RuntimeOp::NetHttp2Reset => {
                let stream = int(1)?;
                let code = if values.get(2).is_some() { int(2)? } else { CANCEL };
                self.http2_socket(index).map(|http2| http2.session.reset(stream, code))
            }
            RuntimeOp::NetHttp2Pause => {
                let (stream, paused) = (int(1)?, flag(2, true)?);
                self.http2_socket(index).map(|http2| http2.session.pause(stream, paused))
            }
            _ => self.http2_socket(index).map(|http2| {
                http2.session.finish();
                Ok(())
            }),
        };
        match outcome {
            Ok(Ok(())) => Ok(lowered_result_ok(LoweredValue::Unit)),
            Ok(Err(refusal)) => refused(operation, refusal, span),
            Err(error) => Ok(failed(operation, SocketFailure::Io, error, span)),
        }
    }

    fn http2_next_event(&mut self, index: usize, deadline: Option<Instant>, span: Span) -> Result<LoweredValue, RuntimeError> {
        let waited = self.wait_socket(deadline, span, |evaluator, slice| {
            let http2 = evaluator.http2_socket(index)?;
            match http2.session.next_event().map_err(io::Error::other)? {
                Http2Step::Done(event) => Ok(Some(event)),
                Http2Step::Blocked => http2.wait(slice).map(|()| None),
            }
        })?;
        Ok(match waited {
            Waited::Ready(event) => lowered_result_ok(event_value(event)),
            Waited::TimedOut => failed("next_event", SocketFailure::Timeout, "nothing happened in time", span),
            Waited::Failed(error) => failed("next_event", SocketFailure::Io, error, span),
        })
    }

    fn http2_request(&mut self, index: usize, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let word = |position: usize| lowered_str_arg_owned(values.get(position).cloned(), "", "request", span);
        let (method, path, authority) = (word(1)?, word(2)?, word(3)?);
        let headers = headers_arg(values.get(4), "request", span)?;
        let end = lowered_bool_arg_or(values.get(5).cloned(), false, "request", span)?;
        let deadline = deadline(values.get(6), "request", span)?;
        let waited = self.wait_http2(index, deadline, span, |session| session.request(&method, &path, &authority, &headers, end))?;
        match waited {
            Waited::Ready(Ok(stream)) => Ok(lowered_result_ok(LoweredValue::Int(stream.into()))),
            Waited::Ready(Err(refusal)) => refused("request", refusal, span),
            Waited::TimedOut => Ok(failed("request", SocketFailure::Timeout, "no stream could be opened in time", span)),
            Waited::Failed(error) => Ok(failed("request", SocketFailure::Io, error, span)),
        }
    }

    fn http2_send_some(&mut self, index: usize, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let stream = lowered_int_arg(values.get(1).cloned(), "send_some", span)?;
        let data = data_arg(values.get(2), "send_some", span)?;
        let end = lowered_bool_arg_or(values.get(3).cloned(), false, "send_some", span)?;
        let deadline = deadline(values.get(4), "send_some", span)?;
        match self.wait_http2(index, deadline, span, |session| session.send_some(stream, data, end))? {
            Waited::Ready(Ok(count)) => Ok(lowered_result_ok(LoweredValue::Int(count as i64))),
            Waited::Ready(Err(refusal)) => refused("send_some", refusal, span),
            Waited::TimedOut => Ok(failed("send_some", SocketFailure::Timeout, "no byte was taken in time", span)),
            Waited::Failed(error) => Ok(failed("send_some", SocketFailure::Io, error, span)),
        }
    }

    /// Sends all of `data`. Whatever else ends the call resets the stream, so
    /// that part of a message is never left on one that goes on.
    fn http2_send(&mut self, index: usize, values: &NativeArgumentValues, span: Span) -> Result<LoweredValue, RuntimeError> {
        let stream = lowered_int_arg(values.get(1).cloned(), "send", span)?;
        let data = data_arg(values.get(2), "send", span)?;
        let end = lowered_bool_arg_or(values.get(3).cloned(), false, "send", span)?;
        let deadline = deadline(values.get(4), "send", span)?;
        let mut sent = 0;
        // One part for each attempt, so that a peer that takes them all at once
        // does not keep the call from its deadline and signals.
        let waited = self.wait_socket(deadline, span, |evaluator, slice| {
            let http2 = evaluator.http2_socket(index)?;
            match http2.session.send_some(stream, &data[sent..], end) {
                Ok(Http2Step::Done(count)) => {
                    sent += count;
                    Ok((sent == data.len()).then_some(Ok(())))
                }
                Ok(Http2Step::Blocked) => http2.wait(slice).map(|()| None),
                Err(refusal) => Ok(Some(Err(refusal))),
            }
        });
        if !matches!(waited, Ok(Waited::Ready(_))) && let Ok(http2) = self.http2_socket(index) {
            // It may have ended already, which is what this is for.
            let _ = http2.session.reset(stream, CANCEL);
        }
        match waited? {
            Waited::Ready(Ok(())) => Ok(lowered_result_ok(LoweredValue::Unit)),
            Waited::Ready(Err(refusal)) => refused("send", refusal, span),
            Waited::TimedOut => Ok(failed(
                "send", SocketFailure::Timeout, format!("sent {sent} of {} bytes, so the stream was reset", data.len()), span,
            )),
            Waited::Failed(error) => Ok(failed("send", SocketFailure::Io, error, span)),
        }
    }

    /// Repeats a call on the session until it is no longer blocked.
    fn wait_http2<T>(
        &mut self,
        index: usize,
        deadline: Option<Instant>,
        span: Span,
        mut call: impl FnMut(&mut Http2Session<Connection>) -> Result<Http2Step<T>, Http2Refusal>,
    ) -> Result<Waited<Result<T, Http2Refusal>>, RuntimeError> {
        self.wait_socket(deadline, span, |evaluator, slice| {
            let http2 = evaluator.http2_socket(index)?;
            match call(&mut http2.session) {
                Ok(Http2Step::Done(value)) => Ok(Some(Ok(value))),
                Ok(Http2Step::Blocked) => http2.wait(slice).map(|()| None),
                Err(refusal) => Ok(Some(Err(refusal))),
            }
        })
    }
}
