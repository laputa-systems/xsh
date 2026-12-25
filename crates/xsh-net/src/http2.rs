//! HTTP/2 over a nonblocking connection. The engine is Smolith's
//! `laputa-h2-futures-lite`; this drives it from calls that return at once, so
//! the caller owns waiting, and turns its streams into one queue of events.

use super::{NetError, NetHeader, NetResult};
use futures_io::{AsyncRead, AsyncWrite};
use h2::client::{self, ResponseFuture, SendRequest};
use h2::server::{self, SendResponse};
use h2::{Reason, RecvStream, SendStream};
use http::header::{HeaderMap, HeaderName, HeaderValue};
use http::{Method, Request, Response, StatusCode, Uri};
use hyper::body::{Buf, Bytes};
use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::ops::Bound::{Excluded, Unbounded};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};

/// Body bytes a stream may hold unread, and then the whole connection.
const STREAM_WINDOW: u32 = 256 << 10;
const CONNECTION_WINDOW: u32 = 1 << 20;
/// Streams the peer may have open, and streams the script has not seen the end of.
const MAX_STREAMS: u32 = 100;
const MAX_HEADER_LIST: u32 = 64 << 10;
/// Streams a peer may open and reset before the script takes them.
const MAX_UNSEEN_RESETS: usize = 20;
/// Bytes a stream may have accepted that flow control still holds back.
const SEND_BUFFER: usize = 256 << 10;
/// Bytes one `drive` reads, so that a peer that never stops sending cannot keep
/// a call from its deadline and signals.
const READ_BUDGET: usize = 256 << 10;

/// The nonblocking connection under a session. Each call fails with
/// `WouldBlock` instead of waiting: `recv` for input, the others for room.
pub trait Http2Transport: Unpin {
    fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize>;
    fn send_some(&mut self, data: &[u8]) -> io::Result<usize>;
    fn flush(&mut self) -> io::Result<()>;
    fn shutdown(&mut self) -> io::Result<()>;
}

/// What the peer did, in the order of each stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Http2Event {
    Request { stream: u32, method: String, path: String, authority: String, headers: Vec<NetHeader>, end: bool },
    Response { stream: u32, status: u16, headers: Vec<NetHeader>, end: bool },
    Data { stream: u32, data: Bytes, end: bool },
    Trailers { stream: u32, headers: Vec<NetHeader> },
    Reset { stream: u32, code: u32 },
    Writable { stream: u32 },
    Closed { code: u32 },
}

impl Http2Event {
    fn stream(&self) -> Option<u32> {
        match self {
            Self::Request { stream, .. } | Self::Response { stream, .. } | Self::Data { stream, .. }
            | Self::Trailers { stream, .. } | Self::Reset { stream, .. } | Self::Writable { stream } => Some(*stream),
            Self::Closed { .. } => None,
        }
    }

    /// Whether `pause` holds the event back.
    fn is_received(&self) -> bool {
        matches!(self, Self::Request { .. } | Self::Response { .. } | Self::Data { .. } | Self::Trailers { .. })
    }
}

/// How far a call got that cannot wait.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Http2Step<T> {
    Done(T),
    Blocked,
}

const WANTS_READ: u8 = 1;
const WANTS_WRITE: u8 = 2;
const WOKEN: u8 = 4;
/// The transport was flushed after the last byte it took.
const FLUSHED: u8 = 8;

/// What the engine reported while it was polled, and how much it may still read.
struct Signals(AtomicU8, AtomicUsize);

impl Signals {
    fn new() -> Arc<Self> {
        Arc::new(Self(AtomicU8::new(0), AtomicUsize::new(READ_BUDGET)))
    }

    fn raise(&self, signal: u8) {
        self.0.fetch_or(signal, Ordering::Relaxed);
    }

    fn clear(&self, signals: u8) -> bool {
        self.0.fetch_and(!signals, Ordering::Relaxed) & signals != 0
    }

    fn holds(&self, signal: u8) -> bool {
        self.0.load(Ordering::Relaxed) & signal != 0
    }
}

impl Wake for Signals {
    fn wake(self: Arc<Self>) {
        self.raise(WOKEN);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.raise(WOKEN);
    }
}

struct Io<T> {
    transport: T,
    signals: Arc<Signals>,
}

impl<T> Io<T> {
    fn poll<R>(&self, result: io::Result<R>, wants: u8) -> Poll<io::Result<R>> {
        match result {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.signals.raise(wants);
                Poll::Pending
            }
            result => Poll::Ready(result),
        }
    }
}

impl<T: Http2Transport> AsyncRead for Io<T> {
    fn poll_read(mut self: Pin<&mut Self>, _: &mut Context<'_>, buffer: &mut [u8]) -> Poll<io::Result<usize>> {
        let budget = self.signals.1.load(Ordering::Relaxed);
        if budget == 0 {
            return Poll::Pending;
        }
        let limit = budget.min(buffer.len());
        let read = self.transport.recv(&mut buffer[..limit]);
        if let Ok(count) = read {
            self.signals.1.store(budget - count, Ordering::Relaxed);
        }
        self.poll(read, WANTS_READ)
    }
}

impl<T: Http2Transport> AsyncWrite for Io<T> {
    fn poll_write(mut self: Pin<&mut Self>, _: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        self.signals.clear(FLUSHED);
        let sent = self.transport.send_some(data);
        self.poll(sent, WANTS_WRITE)
    }

    fn poll_flush(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let flushed = self.transport.flush();
        if flushed.is_ok() {
            self.signals.raise(FLUSHED);
        }
        self.poll(flushed, WANTS_WRITE)
    }

    fn poll_close(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let ended = match self.transport.shutdown() {
            // The peer may have closed the socket first.
            Err(error) if error.kind() == io::ErrorKind::NotConnected => Ok(()),
            ended => ended,
        };
        self.poll(ended, WANTS_WRITE)
    }
}

/// Body bytes that count down as the engine takes them for the transport.
/// `SendStream::is_end_flushed` tells nothing of a message without an end.
struct Counted {
    bytes: Bytes,
    left: Arc<AtomicUsize>,
}

impl Buf for Counted {
    fn remaining(&self) -> usize {
        self.bytes.remaining()
    }

    fn chunk(&self) -> &[u8] {
        self.bytes.chunk()
    }

    fn advance(&mut self, count: usize) {
        self.bytes.advance(count);
        self.left.fetch_sub(count, Ordering::Relaxed);
    }
}

type ClientSession<T> = client::Connection<Io<T>, Counted>;
type ClientStart<T> = Pin<Box<dyn Future<Output = Result<(SendRequest<Counted>, ClientSession<T>), h2::Error>> + Send>>;

enum Session<T: Http2Transport> {
    ClientStart(ClientStart<T>),
    Client(Box<ClientSession<T>>, Option<SendRequest<Counted>>),
    ServerStart(Box<server::Handshake<Io<T>, Counted>>),
    Server(Box<server::Connection<Io<T>, Counted>>),
}

enum Receiving {
    Response(ResponseFuture),
    Body(RecvStream),
    Ended,
}

enum Sending {
    Head(SendResponse<Counted>),
    /// The stream, and whether this side has ended it.
    Body(SendStream<Counted>, bool),
}

/// The last part of a message without an end that may not have left yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Unflushed {
    Nothing,
    Head,
    Body,
}

struct Stream {
    receiving: Receiving,
    sending: Sending,
    paused: bool,
    /// An event that a readiness check took from the engine before the pause.
    held: Option<Http2Event>,
    /// `send_some` took less than it was given and nothing has said yet that
    /// it can go on.
    waits_to_send: bool,
    unflushed: Unflushed,
    /// Body bytes that the engine holds back or has discarded.
    left: Arc<AtomicUsize>,
}

enum Ending {
    Open,
    /// The session ended with this code, once every stream has been told.
    Closing(u32),
    /// The socket failed, and the streams still hold events. `discarded` says
    /// that the peer dropped the connection without reading all of it.
    Failing { reason: String, discarded: bool },
    Lost(String),
    Closed,
}

pub struct Http2Session<T: Http2Transport> {
    session: Session<T>,
    signals: Arc<Signals>,
    waker: Waker,
    streams: BTreeMap<u32, Stream>,
    /// Streams this side reset with NO_ERROR since the last flush.
    abandoned: Vec<Stream>,
    /// Whether such a stream was reset with something left to send.
    discarded: bool,
    /// The stream that had its turn last, and whether new requests are next.
    turn: u32,
    accepts_next: bool,
    /// An event a readiness check already took from the engine.
    next: Option<Http2Event>,
    newest: u32,
    ending: Ending,
    finishing: bool,
    /// This side is a server that has answered something.
    answered: bool,
    scheme: &'static str,
}

impl<T: Http2Transport> std::fmt::Debug for Http2Session<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Http2Session").field("streams", &self.streams.len()).finish_non_exhaustive()
    }
}

/// Why a call on a stream did not happen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Http2Refusal {
    /// The stream or the connection has ended, which can happen at any time.
    Ended(String),
    /// The call does not fit what the script did before.
    Misuse(String),
    /// A header that HTTP/2 does not allow.
    Header(String),
}

type StreamResult<T> = Result<T, Http2Refusal>;

fn ended(message: impl std::fmt::Display) -> Http2Refusal {
    Http2Refusal::Ended(message.to_string())
}

fn header_list(headers: &HeaderMap) -> Vec<NetHeader> {
    headers.iter().map(|(name, value)| NetHeader {
        name: name.as_str().to_owned(),
        value: crate::header_text(value),
    }).collect()
}

/// Checks here what the engine checks only for a head, not for trailers.
fn header_map(headers: &[NetHeader]) -> StreamResult<HeaderMap> {
    let refuse = |name: &str, reason: &str| Err(Http2Refusal::Header(format!("header `{name}` {reason}")));
    let mut map = HeaderMap::with_capacity(headers.len());
    for header in headers {
        // HTTP/2 sends names in lower case; the type folds them.
        let Ok(name) = HeaderName::from_bytes(header.name.as_bytes()) else {
            return refuse(&header.name, "has a name that is not valid");
        };
        let Ok(value) = HeaderValue::from_bytes(header.value.as_bytes()) else {
            return refuse(&header.name, "has a value that is not valid");
        };
        match name.as_str() {
            "connection" | "transfer-encoding" | "upgrade" | "keep-alive" | "proxy-connection" => {
                return refuse(&header.name, "belongs to one HTTP/1 connection and is not allowed in HTTP/2");
            }
            "te" if value != "trailers" => return refuse(&header.name, "may only be `trailers` in HTTP/2"),
            _ => {}
        }
        map.append(name, value);
    }
    Ok(map)
}

impl<T: Http2Transport + Send + 'static> Http2Session<T> {
    /// Starts the client side. `secure` says whether the transport uses TLS.
    pub fn client(transport: T, secure: bool) -> Self {
        let signals = Signals::new();
        let io = Io { transport, signals: Arc::clone(&signals) };
        let start = async move {
            client::Builder::new()
                .enable_push(false)
                .initial_window_size(STREAM_WINDOW)
                .initial_connection_window_size(CONNECTION_WINDOW)
                .max_header_list_size(MAX_HEADER_LIST)
                .max_send_buffer_size(SEND_BUFFER)
                .handshake(io)
                .await
        };
        Self::new(Session::ClientStart(Box::pin(start)), signals, secure)
    }

    /// Starts the server side.
    pub fn server(transport: T, secure: bool) -> Self {
        let signals = Signals::new();
        let start = server::Builder::new()
            .initial_window_size(STREAM_WINDOW)
            .initial_connection_window_size(CONNECTION_WINDOW)
            .max_header_list_size(MAX_HEADER_LIST)
            .max_concurrent_streams(MAX_STREAMS)
            .max_pending_accept_reset_streams(MAX_UNSEEN_RESETS)
            .max_send_buffer_size(SEND_BUFFER)
            .handshake(Io { transport, signals: Arc::clone(&signals) });
        Self::new(Session::ServerStart(Box::new(start)), signals, secure)
    }

    fn new(session: Session<T>, signals: Arc<Signals>, secure: bool) -> Self {
        let mut this = Self {
            session,
            waker: Waker::from(Arc::clone(&signals)),
            signals,
            streams: BTreeMap::new(),
            abandoned: Vec::new(),
            discarded: false,
            turn: 0,
            accepts_next: true,
            next: None,
            newest: 0,
            ending: Ending::Open,
            finishing: false,
            answered: false,
            scheme: if secure { "https" } else { "http" },
        };
        this.drive();
        this
    }
}

impl<T: Http2Transport> Http2Session<T> {
    /// Moves the connection on as far as the socket allows: input, window
    /// updates, answers to pings and settings, and queued output.
    pub fn drive(&mut self) {
        // The engine wakes the connection when a stream call or a frame leaves
        // more to do. A few rounds settle it, and the next call goes on.
        self.signals.1.store(READ_BUDGET, Ordering::Relaxed);
        for _ in 0..16 {
            if !matches!(self.ending, Ending::Open) {
                return;
            }
            self.signals.clear(WANTS_READ | WANTS_WRITE | WOKEN);
            self.drive_once();
            self.note_flush();
            self.drop_interim_answers();
            if self.has_more() || !self.signals.clear(WOKEN) {
                return;
            }
        }
    }

    /// Whether `drive` stopped with input left, so that the next call must not
    /// wait for the socket.
    pub fn has_more(&self) -> bool {
        self.signals.1.load(Ordering::Relaxed) == 0
    }

    /// Settles what became of queued output once none of it is on its way: the
    /// engine then holds only what a window keeps back.
    fn note_flush(&mut self) {
        if !self.signals.holds(FLUSHED) || self.signals.holds(WANTS_WRITE) {
            return;
        }
        let context = &mut Context::from_waker(&self.waker);
        for stream in self.streams.values_mut().chain(&mut self.abandoned) {
            stream.note_flush(context);
        }
        self.discarded |= self.abandoned.iter().any(|stream| !stream.has_left());
        self.abandoned.clear();
    }

    /// The engine keeps every 1xx answer until it is taken, without a limit.
    fn drop_interim_answers(&mut self) {
        let context = &mut Context::from_waker(&self.waker);
        for stream in self.streams.values_mut() {
            if let Receiving::Response(response) = &mut stream.receiving {
                while let Poll::Ready(Some(Ok(_))) = response.poll_informational(context) {}
            }
        }
    }

    fn drive_once(&mut self) {
        let waker = self.waker.clone();
        let context = &mut Context::from_waker(&waker);
        let started = match &mut self.session {
            Session::ClientStart(start) => match start.as_mut().poll(context) {
                Poll::Ready(Ok((requests, session))) => Session::Client(Box::new(session), Some(requests)),
                Poll::Ready(Err(error)) => return self.end(Err(error)),
                Poll::Pending => return,
            },
            Session::ServerStart(start) => match Pin::new(start.as_mut()).poll(context) {
                Poll::Ready(Ok(session)) => Session::Server(Box::new(session)),
                Poll::Ready(Err(error)) => return self.end(Err(error)),
                Poll::Pending => return,
            },
            Session::Client(session, _) => {
                if let Poll::Ready(result) = Pin::new(session.as_mut()).poll(context) {
                    self.end(result);
                }
                return;
            }
            Session::Server(session) => {
                if let Poll::Ready(result) = session.poll_closed(context) {
                    self.end(result);
                }
                return;
            }
        };
        self.session = started;
        if self.finishing {
            self.finish();
        }
        self.drive_once();
    }

    fn end(&mut self, result: Result<(), h2::Error>) {
        self.ending = match result {
            Ok(()) => Ending::Closing(0),
            Err(error) if error.is_io() => Ending::Failing {
                reason: error.to_string(),
                discarded: error.get_io().is_some_and(|error| error.kind() == io::ErrorKind::ConnectionReset),
            },
            Err(error) => Ending::Closing(error.reason().unwrap_or(Reason::PROTOCOL_ERROR).into()),
        };
    }

    /// What to wait for on the socket after a call was `Blocked`: input, room.
    pub fn wants(&self) -> (bool, bool) {
        let write = self.signals.holds(WANTS_WRITE);
        (self.signals.holds(WANTS_READ) || !write, write)
    }

    /// Whether `next_event` would return at once. Drives the connection.
    pub fn is_ready(&mut self) -> bool {
        // Drive also when an event waits, so that pings are answered.
        self.drive();
        if self.next.is_none() {
            self.next = self.take_event();
        }
        self.next.is_some() || matches!(self.ending, Ending::Lost(_) | Ending::Closed)
    }

    /// The next event of any stream, or of the connection.
    ///
    /// # Errors
    /// The connection was lost, or has ended and `Closed` was returned.
    pub fn next_event(&mut self) -> Result<Http2Step<Http2Event>, String> {
        if let Some(event) = self.next.take().or_else(|| self.take_event()) {
            return Ok(Http2Step::Done(event));
        }
        self.drive();
        if let Some(event) = self.take_event() {
            return Ok(Http2Step::Done(event));
        }
        match &self.ending {
            Ending::Lost(reason) => Err(reason.clone()),
            Ending::Closed => Err("the connection has ended".into()),
            Ending::Open | Ending::Closing(_) | Ending::Failing { .. } => Ok(Http2Step::Blocked),
        }
    }

    /// Takes the next event the engine already holds. Streams and new requests
    /// take turns, so a busy stream holds up neither.
    fn take_event(&mut self) -> Option<Http2Event> {
        if matches!(self.ending, Ending::Lost(_) | Ending::Closed) {
            return None;
        }
        let first = if self.accepts_next { self.accept() } else { None };
        self.accepts_next = !self.accepts_next;
        // Asking for a request reads the socket too, and what it brought to the
        // streams comes before the end of the connection.
        let event = first.or_else(|| self.take_stream_event()).or_else(|| self.accept()).or_else(|| self.take_stream_event());
        if event.is_some() {
            return event;
        }
        // Either side of a stream may be unfinished, or finished and not sent.
        let cut_short = self.discarded || self.abandoned.iter().any(|stream| !stream.has_left())
            || self.streams.values().any(|stream| !stream.is_done() || !stream.has_left());
        match &self.ending {
            Ending::Closing(0) if cut_short => {
                self.streams.clear();
                self.ending = Ending::Lost("the peer closed the connection before everything was sent and received".into());
                None
            }
            // What a server sent may be among what the peer discarded. A client
            // that has every answer knows that its requests arrived.
            Ending::Failing { reason, discarded } if cut_short || *discarded && self.answered => {
                self.ending = Ending::Lost(reason.clone());
                self.streams.clear();
                None
            }
            // Nothing was lost: a peer that had finished may close the socket
            // before this side has said goodbye.
            Ending::Failing { .. } => {
                self.streams.clear();
                self.ending = Ending::Closed;
                Some(Http2Event::Closed { code: 0 })
            }
            Ending::Closing(code) => {
                let code = *code;
                while let Some((id, stream)) = self.streams.pop_first() {
                    if !stream.is_done() || !stream.has_left() {
                        return Some(Http2Event::Reset { stream: id, code });
                    }
                }
                self.ending = Ending::Closed;
                Some(Http2Event::Closed { code })
            }
            Ending::Open | Ending::Lost(_) | Ending::Closed => None,
        }
    }

    /// Takes a request unless the streams the script has not seen the end of
    /// have reached the limit. The engine bounds those that wait behind it.
    fn accept(&mut self) -> Option<Http2Event> {
        if !matches!(self.ending, Ending::Open) || self.streams.len() >= MAX_STREAMS as usize && !self.forget_delivered() {
            return None;
        }
        let waker = self.waker.clone();
        let Session::Server(session) = &mut self.session else {
            return None;
        };
        match session.poll_accept(&mut Context::from_waker(&waker)) {
            Poll::Ready(Some(Ok((request, response)))) => {
                let stream = response.stream_id().as_u32();
                let (head, body) = request.into_parts();
                let end = body.is_end_stream();
                self.newest = self.newest.max(stream);
                self.streams.insert(stream, Stream {
                    receiving: if end { Receiving::Ended } else { Receiving::Body(body) },
                    sending: Sending::Head(response),
                    paused: false,
                    held: None,
                    waits_to_send: false,
                    unflushed: Unflushed::Nothing,
                    left: Arc::default(),
                });
                Some(Http2Event::Request {
                    stream,
                    method: head.method.as_str().to_owned(),
                    path: head.uri.path_and_query().map_or_else(String::new, |path| path.as_str().to_owned()),
                    authority: head.uri.authority().map_or_else(String::new, |authority| authority.as_str().to_owned()),
                    headers: header_list(&head.headers),
                    end,
                })
            }
            Poll::Ready(Some(Err(error))) => {
                self.end(Err(error));
                None
            }
            Poll::Ready(None) => {
                self.end(Ok(()));
                None
            }
            Poll::Pending => None,
        }
    }

    fn take_stream_event(&mut self) -> Option<Http2Event> {
        let after = self.streams.range((Excluded(self.turn), Unbounded)).map(|(id, _)| *id);
        let order: Vec<u32> = after.chain(self.streams.range(..=self.turn).map(|(id, _)| *id)).collect();
        order.into_iter().find_map(|id| {
            let event = self.poll_stream(id)?;
            self.turn = id;
            Some(event)
        })
    }

    fn poll_stream(&mut self, id: u32) -> Option<Http2Event> {
        let is_client = matches!(self.session, Session::Client(..));
        let is_over = !matches!(self.ending, Ending::Open);
        let stream = self.streams.get_mut(&id)?;
        let context = &mut Context::from_waker(&self.waker);
        if stream.is_done() {
            if stream.has_left() {
                self.streams.remove(&id);
                return None;
            }
            // A reset by either side discards what the engine still holds.
            let code = stream.reset_code(context)?;
            self.streams.remove(&id);
            return Some(Http2Event::Reset { stream: id, code });
        }
        let event = if stream.paused && !is_over {
            None
        } else {
            stream.held.take().map(Ok).or_else(|| stream.poll_receive(id, context))
        };
        let failure = match event {
            Some(Ok(event)) => {
                if stream.is_done() && stream.has_left() {
                    self.streams.remove(&id);
                }
                return Some(event);
            }
            Some(Err(error)) => error,
            None => match stream.poll_send(context) {
                Some(Ok(())) => return Some(Http2Event::Writable { stream: id }),
                Some(Err(error)) => error,
                None => return None,
            },
        };
        if failure.is_io() {
            // The connection tells how it ended, and the stream then follows.
            return None;
        }
        let answered = is_client && matches!(stream.receiving, Receiving::Ended) && stream.held.is_none();
        // An answer proves that the head of its request arrived.
        let all_left = stream.has_left() || stream.unflushed == Unflushed::Head;
        self.streams.remove(&id);
        let reason = failure.reason().unwrap_or(Reason::PROTOCOL_ERROR);
        if answered && all_left && reason == Reason::NO_ERROR {
            // The server answered in full and does not want the rest of the
            // request (RFC 9113 8.1), which is not a failure.
            return None;
        }
        // The engine ends a stream with the peer's GOAWAY only when the peer
        // says it never handled it, the same promise as REFUSED_STREAM (8.7).
        let refused = failure.is_go_away() && failure.is_remote();
        Some(Http2Event::Reset { stream: id, code: if refused { Reason::REFUSED_STREAM } else { reason }.into() })
    }

    /// Whether another stream can be opened now, or why none ever can.
    pub fn request(
        &mut self, method: &str, path: &str, authority: &str, headers: &[NetHeader], end: bool,
    ) -> StreamResult<Http2Step<u32>> {
        let malformed = |message: String| Err(Http2Refusal::Header(message));
        let Ok(method) = Method::from_bytes(method.as_bytes()) else {
            return malformed(format!("`{method}` is not a valid method"));
        };
        if method == Method::CONNECT {
            return malformed("CONNECT is not supported".into());
        }
        if !path.starts_with('/') && !(path == "*" && method == Method::OPTIONS) {
            return malformed(format!("path `{path}` must begin with `/`"));
        }
        if path.contains('#') {
            // The URI type would drop the rest without a word.
            return malformed(format!("path `{path}` must not have a fragment"));
        }
        let uri = Uri::builder().scheme(self.scheme).authority(authority).path_and_query(path).build();
        let uri = uri.map_err(|error| Http2Refusal::Header(format!("`{authority}{path}`: {error}")))?;
        let mut request = Request::new(());
        *request.method_mut() = method;
        *request.uri_mut() = uri;
        *request.headers_mut() = header_map(headers)?;
        if self.finishing {
            return Err(Http2Refusal::Misuse("finish was called, so no stream can be opened".into()));
        }
        self.drive();
        self.check_open()?;
        self.forget_delivered();
        let waker = self.waker.clone();
        let requests = match &mut self.session {
            Session::Client(_, Some(requests)) => requests,
            Session::ClientStart(_) => return Ok(Http2Step::Blocked),
            _ => return Err(Http2Refusal::Misuse("only a client opens streams".into())),
        };
        match requests.poll_ready(&mut Context::from_waker(&waker)) {
            Poll::Ready(Ok(())) => {}
            Poll::Ready(Err(error)) => return Err(ended(error)),
            Poll::Pending => return Ok(Http2Step::Blocked),
        }
        if requests.current_max_send_streams() <= self.streams.len() {
            // The engine would hold one stream back until the peer allows it.
            return Ok(Http2Step::Blocked);
        }
        let (response, body) = requests.send_request(request, end).map_err(|error| match error.is_go_away() {
            true => ended("the peer is closing the connection and takes no new streams"),
            false => ended(error),
        })?;
        let stream = body.stream_id().as_u32();
        self.newest = stream;
        self.streams.insert(stream, Stream {
            receiving: Receiving::Response(response),
            sending: Sending::Body(body, end),
            paused: false,
            held: None,
            waits_to_send: false,
            unflushed: Unflushed::Head,
            left: Arc::default(),
        });
        self.drive();
        Ok(Http2Step::Done(stream))
    }

    fn check_open(&self) -> StreamResult<()> {
        match &self.ending {
            Ending::Open => Ok(()),
            Ending::Failing { reason, .. } | Ending::Lost(reason) => Err(ended(reason)),
            Ending::Closing(_) | Ending::Closed => Err(ended("the connection has ended")),
        }
    }

    fn stream(&mut self, id: i64) -> StreamResult<(u32, &mut Stream)> {
        // A stream is known by a number the script was given.
        let known = u32::try_from(id).ok().filter(|id| id % 2 == 1 && *id <= self.newest);
        let id = known.ok_or_else(|| Http2Refusal::Misuse(format!("{id} is not a stream of this connection")))?;
        self.check_open()?;
        match self.streams.get_mut(&id) {
            Some(stream) => Ok((id, stream)),
            None => Err(ended(format!("stream {id} has ended"))),
        }
    }

    /// Sends what was queued, and forgets the stream once it ended in both
    /// directions, its events are all taken and its end has left.
    fn settle(&mut self, id: u32) {
        self.drive();
        if self.streams.get(&id).is_some_and(|stream| stream.is_done() && stream.has_left()) {
            self.streams.remove(&id);
        }
    }

    /// Forgets the streams that ended since, and says whether there were any.
    fn forget_delivered(&mut self) -> bool {
        let before = self.streams.len();
        self.streams.retain(|_, stream| !stream.is_done() || !stream.has_left());
        self.streams.len() < before
    }

    pub fn respond(&mut self, id: i64, status: i64, headers: &[NetHeader], end: bool) -> StreamResult<()> {
        // An interim status is not an answer, and nothing here sends one.
        let status = u16::try_from(status).ok().filter(|status| *status >= 200).and_then(|status| StatusCode::from_u16(status).ok())
            .ok_or_else(|| Http2Refusal::Misuse(format!("{status} is not a final HTTP status")))?;
        let mut response = Response::new(());
        *response.status_mut() = status;
        *response.headers_mut() = header_map(headers)?;
        let (id, stream) = self.stream(id)?;
        let Sending::Head(respond) = &mut stream.sending else {
            return Err(Http2Refusal::Misuse(format!("stream {id} takes no response, or already has one")));
        };
        let body = respond.send_response(response, end).map_err(ended)?;
        stream.sending = Sending::Body(body, end);
        stream.unflushed = Unflushed::Head;
        self.answered = true;
        self.settle(id);
        Ok(())
    }

    /// Queues as much of `data` as the stream takes now and returns how much.
    /// `end` counts once all of it is taken.
    pub fn send_some(&mut self, id: i64, data: &[u8], end: bool) -> StreamResult<Http2Step<usize>> {
        let (id, stream) = self.stream(id)?;
        let body = stream.body(id)?;
        let mut room = 0;
        if !data.is_empty() {
            // The engine takes a 32-bit size and cuts off the rest of a larger one.
            body.reserve_capacity(data.len().min(SEND_BUFFER));
            room = body.capacity().min(data.len());
            if room == 0 {
                self.drive();
                self.check_open()?;
                let stream = self.streams.get_mut(&id).expect("driving ends no stream");
                let body = stream.body(id)?;
                room = body.capacity().min(data.len());
            }
        }
        let stream = self.streams.get_mut(&id).expect("driving ends no stream");
        let left = Arc::clone(&stream.left);
        let body = stream.body(id)?;
        let all = room == data.len();
        if room > 0 || all && end {
            left.fetch_add(room, Ordering::Relaxed);
            body.send_data(Counted { bytes: Bytes::copy_from_slice(&data[..room]), left }, all && end).map_err(ended)?;
        }
        if all {
            body.reserve_capacity(0);
            stream.waits_to_send = false;
            if end {
                stream.sending.end();
            }
        } else {
            // Ask for one byte: enough to hear of room without keeping the
            // connection's window from the other streams.
            body.reserve_capacity(1);
            stream.waits_to_send = true;
        }
        if room > 0 {
            stream.unflushed = Unflushed::Body;
        }
        self.settle(id);
        Ok(if room == 0 && !all { Http2Step::Blocked } else { Http2Step::Done(room) })
    }

    pub fn send_trailers(&mut self, id: i64, headers: &[NetHeader]) -> StreamResult<()> {
        let trailers = header_map(headers)?;
        let (id, stream) = self.stream(id)?;
        stream.body(id)?.send_trailers(trailers).map_err(ended)?;
        stream.sending.end();
        self.settle(id);
        Ok(())
    }

    /// Ends a stream at once. None of its events follow.
    pub fn reset(&mut self, id: i64, code: i64) -> StreamResult<()> {
        let code = u32::try_from(code).map_err(|_| Http2Refusal::Misuse(format!("{code} is not an HTTP/2 error code")))?;
        let (id, _) = self.stream(id)?;
        self.abandon(id, code.into());
        self.drive();
        Ok(())
    }

    fn abandon(&mut self, id: u32, reason: Reason) {
        if let Some(mut stream) = self.streams.remove(&id) {
            match &mut stream.sending {
                Sending::Head(response) => response.send_reset(reason),
                Sending::Body(body, _) => body.send_reset(reason),
            }
            // The code says that nothing went wrong, so what the reset
            // discards has to count.
            if reason == Reason::NO_ERROR {
                stream.receiving = Receiving::Ended;
                self.abandoned.push(stream);
            }
        }
        if self.next.as_ref().and_then(Http2Event::stream) == Some(id) {
            self.next = None;
        }
    }

    pub fn pause(&mut self, id: i64, paused: bool) -> StreamResult<()> {
        let (id, stream) = self.stream(id)?;
        stream.paused = paused;
        if paused && self.next.as_ref().is_some_and(|event| event.stream() == Some(id) && event.is_received()) {
            self.streams.get_mut(&id).expect("the stream was just found").held = self.next.take();
        }
        Ok(())
    }

    /// Opens no more streams and ends the connection once those open are done.
    pub fn finish(&mut self) {
        self.finishing = true;
        match &mut self.session {
            // The engine closes a client's connection once nothing can use it.
            Session::Client(_, requests) => *requests = None,
            Session::Server(session) => session.graceful_shutdown(),
            Session::ClientStart(_) | Session::ServerStart(_) => return,
        }
        self.drive();
    }
}

impl<T: Http2Transport> Drop for Http2Session<T> {
    /// Says goodbye as far as the socket takes it at once.
    fn drop(&mut self) {
        if !matches!(self.ending, Ending::Open) {
            return;
        }
        let ids: Vec<u32> = self.streams.keys().copied().collect();
        for id in ids {
            self.abandon(id, Reason::CANCEL);
        }
        match &mut self.session {
            Session::Client(_, requests) => *requests = None,
            Session::Server(session) => session.abrupt_shutdown(Reason::NO_ERROR),
            Session::ClientStart(_) | Session::ServerStart(_) => return,
        }
        self.drive();
    }
}

impl Sending {
    fn end(&mut self) {
        if let Self::Body(_, ended) = self {
            *ended = true;
        }
    }
}

impl Stream {
    fn is_done(&self) -> bool {
        self.held.is_none() && matches!((&self.receiving, &self.sending), (Receiving::Ended, Sending::Body(_, true)))
    }

    /// Whether all that was sent on the stream was written and flushed.
    fn has_left(&self) -> bool {
        match &self.sending {
            Sending::Head(_) => true,
            Sending::Body(body, true) => body.is_end_flushed(),
            Sending::Body(_, false) => self.unflushed == Unflushed::Nothing,
        }
    }

    /// Notes what has left, given that the engine flushed all it could write.
    fn note_flush(&mut self, context: &mut Context<'_>) {
        let has_left = match (self.unflushed, &mut self.sending) {
            // A reset or a lost connection may have discarded the head, and
            // nothing tells.
            (Unflushed::Head, Sending::Body(body, _)) => body.poll_reset(context).is_pending(),
            (Unflushed::Nothing | Unflushed::Head, _) => return,
            (Unflushed::Body, _) => self.left.load(Ordering::Relaxed) == 0,
        };
        if has_left {
            self.unflushed = Unflushed::Nothing;
        }
    }

    /// The code with which either side has reset a stream that has its head.
    fn reset_code(&mut self, context: &mut Context<'_>) -> Option<u32> {
        let Sending::Body(body, _) = &mut self.sending else {
            return None;
        };
        match body.poll_reset(context) {
            Poll::Ready(Ok(reason)) => Some(reason.into()),
            Poll::Ready(Err(_)) | Poll::Pending => None,
        }
    }

    fn body(&mut self, id: u32) -> StreamResult<&mut SendStream<Counted>> {
        match &mut self.sending {
            Sending::Body(body, false) => Ok(body),
            Sending::Head(_) => Err(Http2Refusal::Misuse(format!("stream {id} needs respond before a body"))),
            Sending::Body(_, true) => Err(Http2Refusal::Misuse(format!("the sending side of stream {id} was already ended"))),
        }
    }

    fn poll_receive(&mut self, id: u32, context: &mut Context<'_>) -> Option<Result<Http2Event, h2::Error>> {
        if let Receiving::Response(response) = &mut self.receiving {
            let response = match Pin::new(response).poll(context) {
                Poll::Ready(Ok(response)) => response,
                Poll::Ready(Err(error)) => return Some(Err(error)),
                Poll::Pending => return None,
            };
            let (head, body) = response.into_parts();
            let end = body.is_end_stream();
            self.receiving = if end { Receiving::Ended } else { Receiving::Body(body) };
            return Some(Ok(Http2Event::Response {
                stream: id, status: head.status.as_u16(), headers: header_list(&head.headers), end,
            }));
        }
        let Receiving::Body(body) = &mut self.receiving else {
            return None;
        };
        loop {
            match body.poll_data(context) {
                Poll::Ready(Some(Ok(data))) => {
                    // The bytes are the script's now, so the peer may send more.
                    if let Err(error) = body.flow_control().release_capacity(data.len()) {
                        return Some(Err(error));
                    }
                    let end = body.is_end_stream();
                    if data.is_empty() && !end {
                        continue;
                    }
                    if end {
                        self.receiving = Receiving::Ended;
                    }
                    return Some(Ok(Http2Event::Data { stream: id, data, end }));
                }
                Poll::Ready(Some(Err(error))) => return Some(Err(error)),
                Poll::Ready(None) => break,
                Poll::Pending => return None,
            }
        }
        let event = match body.poll_trailers(context) {
            Poll::Ready(Ok(Some(trailers))) => Http2Event::Trailers { stream: id, headers: header_list(&trailers) },
            Poll::Ready(Ok(None)) => Http2Event::Data { stream: id, data: Bytes::new(), end: true },
            Poll::Ready(Err(error)) => return Some(Err(error)),
            Poll::Pending => return None,
        };
        self.receiving = Receiving::Ended;
        Some(Ok(event))
    }

    /// Whether the stream takes bytes again, or how the peer reset it.
    fn poll_send(&mut self, context: &mut Context<'_>) -> Option<Result<(), h2::Error>> {
        let reset = match &mut self.sending {
            Sending::Head(response) => response.poll_reset(context),
            Sending::Body(_, true) => return None,
            Sending::Body(body, false) => {
                if self.waits_to_send && body.capacity() > 0 {
                    self.waits_to_send = false;
                    return Some(Ok(()));
                }
                body.poll_reset(context)
            }
        };
        match reset {
            Poll::Ready(Ok(reason)) => Some(Err(reason.into())),
            Poll::Ready(Err(error)) => Some(Err(error)),
            Poll::Pending => None,
        }
    }
}

/// The failure a script sees when TLS did not settle on HTTP/2.
pub fn http2_not_agreed(protocol: Option<&[u8]>) -> NetResult<()> {
    match protocol {
        Some(b"h2") => Ok(()),
        Some(other) => Err(NetError::new("net-tls", format!("the TLS handshake agreed on `{}`, not `h2`", String::from_utf8_lossy(other)))),
        None => Err(NetError::new("net-tls", "the TLS handshake did not agree on `h2`; pass it as `alpn` on both sides")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    impl Http2Transport for TcpStream {
        fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.read(buffer)
        }

        fn send_some(&mut self, data: &[u8]) -> io::Result<usize> {
            self.write(data)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }

        fn shutdown(&mut self) -> io::Result<()> {
            TcpStream::shutdown(self, Shutdown::Write)
        }
    }

    type Peer = Http2Session<TcpStream>;

    fn sockets() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        for socket in [&client, &server] {
            socket.set_nonblocking(true).unwrap();
            socket.set_nodelay(true).unwrap();
        }
        (client, server)
    }

    fn pair() -> (Peer, Peer) {
        let (client, server) = sockets();
        (Http2Session::client(client, false), Http2Session::server(server, false))
    }

    /// Repeats `attempt`, moving `other` on, until it is done.
    fn until<R>(mut attempt: impl FnMut() -> Option<R>, other: &mut Peer) -> R {
        let started = Instant::now();
        loop {
            if let Some(value) = attempt() {
                return value;
            }
            other.drive();
            assert!(started.elapsed() < Duration::from_secs(10), "the peers made no progress");
            std::thread::yield_now();
        }
    }

    fn done<T>(step: Http2Step<T>) -> Option<T> {
        match step {
            Http2Step::Done(value) => Some(value),
            Http2Step::Blocked => None,
        }
    }

    fn event(of: &mut Peer, other: &mut Peer) -> Http2Event {
        until(|| done(of.next_event().unwrap()), other)
    }

    fn open(client: &mut Peer, server: &mut Peer, end: bool) -> u32 {
        until(|| done(client.request("POST", "/a", "host", &[], end).unwrap()), server)
    }

    fn send(from: &mut Peer, other: &mut Peer, stream: u32, data: &[u8], end: bool) {
        let mut sent = 0;
        until(|| {
            sent += done(from.send_some(stream.into(), &data[sent..], end).unwrap()).unwrap_or(0);
            (sent == data.len()).then_some(())
        }, other);
    }

    fn header(name: &str, value: &str) -> NetHeader {
        NetHeader { name: name.into(), value: value.into() }
    }

    fn data(stream: u32, bytes: &'static [u8], end: bool) -> Http2Event {
        Http2Event::Data { stream, data: Bytes::from_static(bytes), end }
    }

    #[test]
    fn a_call_carries_heads_bodies_and_trailers_both_ways() {
        let (mut client, mut server) = pair();
        let id = until(|| done(client.request("POST", "/echo?x=1", "host:80", &[header("X-Name", "v\u{e9}")], false).unwrap()), &mut server);
        assert_eq!(event(&mut server, &mut client), Http2Event::Request {
            stream: id, method: "POST".into(), path: "/echo?x=1".into(), authority: "host:80".into(),
            headers: vec![header("x-name", "v\u{e9}")], end: false,
        });
        send(&mut client, &mut server, id, b"ping", true);
        assert_eq!(event(&mut server, &mut client), data(id, b"ping", true));
        server.respond(id.into(), 200, &[], false).unwrap();
        send(&mut server, &mut client, id, b"pong", false);
        server.send_trailers(id.into(), &[header("grpc-status", "0")]).unwrap();
        assert_eq!(event(&mut client, &mut server), Http2Event::Response { stream: id, status: 200, headers: vec![], end: false });
        assert_eq!(event(&mut client, &mut server), data(id, b"pong", false));
        assert_eq!(event(&mut client, &mut server), Http2Event::Trailers { stream: id, headers: vec![header("grpc-status", "0")] });
        assert!(client.streams.is_empty() && server.streams.is_empty());
        assert!(matches!(client.send_some(id.into(), b"more", false), Err(Http2Refusal::Ended(_))));
        assert!(matches!(client.send_some(id as i64 + 2, b"more", false), Err(Http2Refusal::Misuse(_))));

        client.finish();
        assert_eq!(event(&mut client, &mut server), Http2Event::Closed { code: 0 });
        assert_eq!(event(&mut server, &mut client), Http2Event::Closed { code: 0 });
        assert!(server.next_event().is_err() && server.next_event().is_err() && server.is_ready());
    }

    #[test]
    fn header_values_beyond_ascii_reach_the_caller_as_over_http1() {
        let (client, mut server) = sockets();
        let mut client = Http2Session::client(client, false);
        assert!(done(client.request("GET", "/", "host", &[], true).unwrap()).is_some());
        let mut block = vec![0x88];
        for (name, value) in [(&b"x-utf8"[..], &b"caf\xc3\xa9"[..]), (b"x-latin1", b"caf\xe9 1")] {
            block.push(0);
            for text in [name, value] {
                block.push(text.len() as u8);
                block.extend_from_slice(text);
            }
        }
        let mut answer = vec![0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, block.len() as u8, 1, 5, 0, 0, 0, 1];
        answer.append(&mut block);
        server.write_all(&answer).unwrap();
        let event = until(|| done(client.next_event().unwrap()), &mut pair().0);
        assert_eq!(event, Http2Event::Response {
            stream: 1, status: 200, end: true,
            headers: vec![header("x-utf8", "caf\u{e9}"), header("x-latin1", r"caf\xe9 1")],
        });
    }

    #[test]
    fn a_peer_that_opens_and_resets_cannot_grow_the_queue() {
        let (mut client, mut server) = pair();
        // Taken one by one, any number of them is fine and each is reported.
        for _ in 0..300 {
            let id = open(&mut client, &mut server, false);
            client.reset(id.into(), 8).unwrap();
            assert!(matches!(event(&mut server, &mut client), Http2Event::Request { stream, .. } if stream == id));
            assert_eq!(event(&mut server, &mut client), Http2Event::Reset { stream: id, code: 8 });
        }
        assert!(server.streams.is_empty());
        // Unseen ones are bounded: the session ends instead of queueing them.
        let started = Instant::now();
        let mut refused = None;
        while matches!(client.ending, Ending::Open) {
            // The end can arrive while a request leaves, and is then too late to reset it.
            if let Ok(Http2Step::Done(id)) = client.request("GET", "/", "host", &[], false)
                && client.reset(id.into(), 8).is_err()
            {
                refused = Some(id);
            }
            server.drive();
            assert!(server.streams.len() <= MAX_STREAMS as usize);
            assert!(started.elapsed() < Duration::from_secs(10));
        }
        if let Some(stream) = refused {
            assert_eq!(event(&mut client, &mut server), Http2Event::Reset { stream, code: 7 });
        }
        assert_eq!(event(&mut client, &mut server), Http2Event::Closed { code: 11 });
        assert_eq!(event(&mut server, &mut client), Http2Event::Closed { code: 11 });
    }

    #[test]
    fn requests_wait_once_the_script_has_not_seen_the_end_of_a_hundred() {
        let (mut client, mut server) = pair();
        for _ in 0..MAX_STREAMS {
            open(&mut client, &mut server, true);
        }
        until(|| server.is_ready().then_some(()), &mut client);
        assert_eq!(client.request("GET", "/", "host", &[], true), Ok(Http2Step::Blocked));
        // The rest wait in the engine until the script asks for them.
        assert_eq!(server.streams.len(), 1);
        for _ in 0..MAX_STREAMS {
            let Http2Event::Request { stream, .. } = event(&mut server, &mut client) else { panic!() };
            server.respond(stream.into(), 204, &[], true).unwrap();
        }
        assert!(server.streams.is_empty());
    }

    #[test]
    fn paused_streams_hold_the_connection_window_until_one_goes_on() {
        let (mut client, mut server) = pair();
        let block = vec![7; STREAM_WINDOW as usize];
        let ids: Vec<u32> = (0..5).map(|_| open(&mut client, &mut server, false)).collect();
        for id in &ids {
            assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
            server.pause((*id).into(), *id != ids[4]).unwrap();
        }
        for id in &ids[..4] {
            send(&mut client, &mut server, *id, &block, false);
        }
        // Four full streams are the whole 1 MiB, so the fifth cannot send.
        for _ in 0..50 {
            let _ = client.send_some(ids[4].into(), b"x", false).unwrap();
            server.drive();
            assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        }
        let arrives = |client: &mut Peer, server: &mut Peer, id: u32| {
            let mut unread = block.len();
            until(|| {
                let _ = client.send_some(ids[4].into(), b"x", false);
                match server.next_event().unwrap() {
                    Http2Step::Done(Http2Event::Data { stream, .. }) if stream == ids[4] => Some(()),
                    Http2Step::Done(Http2Event::Data { stream, data, .. }) if stream == id => {
                        unread -= data.len();
                        None
                    }
                    Http2Step::Done(other) => panic!("{other:?}"),
                    Http2Step::Blocked => { client.drive(); None }
                }
            }, &mut pair().0);
        };
        server.pause(ids[0].into(), false).unwrap();
        arrives(&mut client, &mut server, ids[0]);
        // Resetting a stream gives its share back too.
        let (mut client, mut server) = pair();
        for _ in 0..5 {
            open(&mut client, &mut server, false);
            assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        }
        for id in &ids[..4] {
            server.pause((*id).into(), true).unwrap();
            send(&mut client, &mut server, *id, &block, false);
        }
        server.reset(ids[1].into(), 8).unwrap();
        arrives(&mut client, &mut server, 0);
    }

    #[test]
    fn a_server_that_answers_early_frees_the_stream_and_the_answer_arrives_whole() {
        let (mut client, mut server) = pair();
        let id = open(&mut client, &mut server, false);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        server.respond(id.into(), 200, &[], false).unwrap();
        let answer = vec![1; 100_000];
        send(&mut server, &mut client, id, &answer, false);
        server.send_trailers(id.into(), &[header("grpc-status", "8")]).unwrap();
        server.reset(id.into(), 0).unwrap();
        assert!(server.streams.is_empty());

        assert!(matches!(event(&mut client, &mut server), Http2Event::Response { status: 200, end: false, .. }));
        let mut received = 0;
        while received < answer.len() {
            let Http2Event::Data { data, end: false, .. } = event(&mut client, &mut server) else { panic!() };
            received += data.len();
        }
        assert!(matches!(event(&mut client, &mut server), Http2Event::Trailers { .. }));
        // NO_ERROR after a whole answer is no failure, and nothing follows.
        until(|| {
            assert_eq!(client.next_event(), Ok(Http2Step::Blocked));
            client.send_some(id.into(), b"", false).err()
        }, &mut server);
        for _ in 0..20 {
            server.drive();
            assert_eq!(client.next_event(), Ok(Http2Step::Blocked));
        }
        assert!(matches!(client.send_some(id.into(), b"late", false), Err(Http2Refusal::Ended(_))));
        // Before the answer is complete, the same code is a reset like any other.
        let id = open(&mut client, &mut server, false);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        server.reset(id.into(), 0).unwrap();
        assert_eq!(event(&mut client, &mut server), Http2Event::Reset { stream: id, code: 0 });
    }

    #[test]
    fn a_reset_after_the_peers_end_is_reported_while_this_side_is_open() {
        let (mut client, mut server) = pair();
        let id = open(&mut client, &mut server, true);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { end: true, .. }));
        client.reset(id.into(), 8).unwrap();
        assert_eq!(event(&mut server, &mut client), Http2Event::Reset { stream: id, code: 8 });
        assert!(matches!(server.respond(id.into(), 200, &[], true), Err(Http2Refusal::Ended(_))));
    }

    #[test]
    fn finish_lets_open_streams_complete_and_refuses_later_ones() {
        let (mut client, mut server) = pair();
        let id = open(&mut client, &mut server, true);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        server.finish();
        // The final GOAWAY follows a round trip.
        let refusal = until(|| match client.request("GET", "/", "host", &[], true) {
            Ok(_) => None,
            Err(refusal) => Some(refusal),
        }, &mut server);
        assert!(matches!(refusal, Http2Refusal::Ended(_)));
        server.respond(id.into(), 200, &[], false).unwrap();
        send(&mut server, &mut client, id, b"done", true);
        // A request that arrives before the final GOAWAY is still the server's to answer.
        let mut answered = Vec::new();
        let mut events = Vec::new();
        while events.last() != Some(&Http2Event::Closed { code: 0 }) {
            events.push(until(|| {
                if let Ok(Http2Step::Done(Http2Event::Request { stream, .. })) = server.next_event() {
                    server.respond(stream.into(), 204, &[], true).unwrap();
                    answered.push(stream);
                }
                done(client.next_event().unwrap())
            }, &mut pair().0));
        }
        assert!(events.contains(&data(id, b"done", true)), "{events:?}");
        for stream in &answered {
            let answer = Http2Event::Response { stream: *stream, status: 204, headers: Vec::new(), end: true };
            assert!(events.contains(&answer), "{stream}: {events:?}");
        }
        // Requests that crossed the final GOAWAY were never handled.
        for event in events {
            if let Http2Event::Reset { stream, code } = event {
                assert!(stream != id && !answered.contains(&stream) && code == 7);
            }
        }
    }

    #[test]
    fn headers_that_http2_forbids_are_refused() {
        let (mut client, mut server) = pair();
        for (name, value) in [
            ("connection", "close"), ("Keep-Alive", "1"), ("transfer-encoding", "chunked"), ("upgrade", "x"),
            ("te", "gzip"), (":path", "/"), ("a b", "x"), ("", "x"), ("a", "x\r\nb: c"),
        ] {
            let refused = client.request("GET", "/", "host", &[header(name, value)], true);
            assert!(matches!(refused, Err(Http2Refusal::Header(_))), "{name}: {refused:?}");
        }
        for (method, path, authority) in [("G T", "/", "h"), ("GET", "x", "h"), ("GET", "/", ""), ("GET", "/ b", "h"), ("GET", "/a#b", "h"), ("CONNECT", "/", "h")] {
            assert!(matches!(client.request(method, path, authority, &[], true), Err(Http2Refusal::Header(_))), "{method} {path}");
        }
        let id = until(|| done(client.request("GET", "/", "host", &[header("te", "trailers")], true).unwrap()), &mut server);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        assert!(matches!(server.respond(id.into(), 103, &[], true), Err(Http2Refusal::Misuse(_))));
        assert!(matches!(server.send_some(id.into(), b"x", true), Err(Http2Refusal::Misuse(_))));
        server.respond(id.into(), 200, &[], false).unwrap();
        assert!(matches!(server.respond(id.into(), 200, &[], true), Err(Http2Refusal::Misuse(_))));
        assert!(matches!(server.send_trailers(id.into(), &[header("connection", "x")]), Err(Http2Refusal::Header(_))));
    }

    /// Plays a client that speaks frames directly.
    fn raw_server() -> (TcpStream, Peer) {
        let (client, server) = sockets();
        greet(client, server)
    }

    fn greet(mut client: TcpStream, server: TcpStream) -> (TcpStream, Peer) {
        client.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\0\0\0\x04\0\0\0\0\0").unwrap();
        (client, Http2Session::server(server, false))
    }

    fn settled<T: Http2Transport>(server: &mut Http2Session<T>) -> Result<Http2Event, String> {
        let started = Instant::now();
        loop {
            match server.next_event() {
                Ok(Http2Step::Done(event)) => return Ok(event),
                Err(error) => return Err(error),
                Ok(Http2Step::Blocked) => assert!(started.elapsed() < Duration::from_secs(10)),
            }
        }
    }

    /// Waits until `count` bytes that nothing has read are at `socket`. On macOS a write to a loopback
    /// connection returns before its bytes arrive.
    fn arrive(socket: &TcpStream, count: usize) {
        let started = Instant::now();
        let mut unread = vec![0; count];
        loop {
            match socket.peek(&mut unread) {
                Ok(arrived) if arrived == count => return,
                Ok(_) => {}
                Err(error) => assert_eq!(error.kind(), io::ErrorKind::WouldBlock),
            }
            assert!(started.elapsed() < Duration::from_secs(10));
        }
    }

    /// A HEADERS frame for stream 1 with POST, `/`, `http` and then `more`.
    fn head(more: &[u8]) -> Vec<u8> {
        let block = [&[0x83, 0x84, 0x86, 0x41, 1, b'h'], more].concat();
        [&[0, 0, block.len() as u8, 1, 4, 0, 0, 0, 1], &block[..]].concat()
    }

    #[test]
    fn a_peer_that_leaves_with_a_stream_open_is_a_lost_connection() {
        let (mut client, mut server) = raw_server();
        client.write_all(&head(&[])).unwrap();
        assert!(matches!(settled(&mut server), Ok(Http2Event::Request { stream: 1, .. })));
        client.write_all(&[0, 0, 2, 0, 0, 0, 0, 0, 1, b'h', b'i']).unwrap();
        TcpStream::shutdown(&client, Shutdown::Both).unwrap();
        assert_eq!(settled(&mut server), Ok(data(1, b"hi", false)));
        assert!(settled(&mut server).is_err());
        assert!(settled(&mut server).is_err() && server.is_ready());
    }

    /// A connection that takes `room` more bytes and is then full. A real one that is full makes room
    /// again on macOS, where its bytes go on to a peer that reads nothing after the write returned.
    struct Narrow {
        socket: TcpStream,
        room: usize,
    }

    impl Http2Transport for Narrow {
        fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.socket.recv(buffer)
        }

        fn send_some(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.room == 0 {
                // Fails once the peer has reset the connection, as a write to it does.
                self.socket.peek(&mut [0])?;
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let sent = self.socket.send_some(&data[..data.len().min(self.room)])?;
            self.room -= sent;
            Ok(sent)
        }

        fn flush(&mut self) -> io::Result<()> {
            Http2Transport::flush(&mut self.socket)
        }

        fn shutdown(&mut self) -> io::Result<()> {
            Http2Transport::shutdown(&mut self.socket)
        }
    }

    /// A server that has queued a whole answer and called `finish`, for a client
    /// that reads nothing.
    fn unread_answer(size: usize) -> (TcpStream, Http2Session<Narrow>) {
        let (mut client, server) = sockets();
        // SETTINGS_INITIAL_WINDOW_SIZE of 1 GiB, and as much for the connection.
        client.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\0\0\x06\x04\0\0\0\0\0\0\x04\x40\0\0\0\0\0\x04\x08\0\0\0\0\0\x3f\0\0\0").unwrap();
        let mut request = head(&[]);
        request[4] = 5;
        client.write_all(&request).unwrap();
        // Less than the socket buffers of any host hold.
        let mut server = Http2Session::server(Narrow { socket: server, room: 32 << 10 }, false);
        assert!(matches!(settled(&mut server), Ok(Http2Event::Request { stream: 1, end: true, .. })));
        server.respond(1, 200, &[], false).unwrap();
        let (body, mut sent) = (vec![b'x'; size], 0);
        while sent < size {
            sent += done(server.send_some(1, &body[sent..], false).unwrap()).unwrap_or(0);
            // The rest waits here once the connection is full.
            if server.wants().1 {
                break;
            }
        }
        server.send_trailers(1, &[header("status", "0")]).unwrap();
        server.finish();
        (client, server)
    }

    #[test]
    fn a_connection_lost_with_an_answer_still_queued_does_not_end_well() {
        let (client, mut server) = unread_answer(64 << 20);
        for _ in 0..100 {
            assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        }
        assert!(!server.streams[&1].has_left() && server.wants().1);
        drop(client);
        assert!(settled(&mut server).is_err());
        assert!(settled(&mut server).is_err());
    }

    #[test]
    fn a_client_that_discards_an_answer_is_a_lost_connection() {
        let (client, mut server) = unread_answer(100);
        assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        assert!(server.streams.is_empty());
        arrive(&client, 1);
        drop(client);
        assert!(settled(&mut server).is_err());
    }

    #[test]
    fn a_client_that_read_everything_ends_the_connection_well() {
        let (mut client, mut server) = unread_answer(100);
        assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        client.set_nonblocking(false).unwrap();
        client.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut answer = Vec::new();
        assert!(client.read_to_end(&mut answer).is_err());
        TcpStream::shutdown(&client, Shutdown::Write).unwrap();
        assert_eq!(settled(&mut server), Ok(Http2Event::Closed { code: 0 }));
    }

    #[test]
    fn a_malformed_request_never_reaches_the_script() {
        let (mut client, mut server) = raw_server();
        // `connection: x`, literal without indexing.
        client.write_all(&head(b"\0\x0aconnection\x01x")).unwrap();
        let mut answer = Vec::new();
        let started = Instant::now();
        while !answer.windows(9).any(|frame| frame == [0, 0, 4, 3, 0, 0, 0, 0, 1]) {
            assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
            let mut buffer = [0; 512];
            if let Ok(count) = client.read(&mut buffer) {
                answer.extend_from_slice(&buffer[..count]);
            }
            assert!(started.elapsed() < Duration::from_secs(10));
        }
    }

    #[test]
    fn a_peer_that_does_not_speak_http2_closes_the_session() {
        let (mut client, server) = sockets();
        client.write_all(b"GET / HTTP/1.1\r\nHost: h\r\n\r\n").unwrap();
        let mut server = Http2Session::server(server, false);
        assert_eq!(settled(&mut server), Ok(Http2Event::Closed { code: 1 }));
    }

    /// Header fields of a frame and its payload.
    fn frame(kind: u8, flags: u8, stream: u8, payload: &[u8]) -> Vec<u8> {
        [&[0, 0, payload.len() as u8, kind, flags, 0, 0, 0, stream], payload].concat()
    }

    /// A peer that always has another frame, as one that sends faster than this
    /// side reads does.
    struct Endless {
        greeting: Vec<u8>,
        read: usize,
    }

    impl Http2Transport for Endless {
        fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            assert!(self.read < 64 << 20, "one call went on reading");
            let priority = frame(2, 0, 3, &[0; 5]);
            for byte in &mut *buffer {
                *byte = match self.greeting.get(self.read) {
                    Some(byte) => *byte,
                    None => priority[(self.read - self.greeting.len()) % priority.len()],
                };
                self.read += 1;
            }
            Ok(buffer.len())
        }

        fn send_some(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }

        fn shutdown(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_peer_that_never_stops_sending_cannot_hold_a_call() {
        let greeting = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\0\0\0\x04\0\0\0\0\0".to_vec();
        let mut server = Http2Session::server(Endless { greeting, read: 0 }, false);
        assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        assert!(!server.is_ready());
    }

    /// A transport that takes everything and does not pass it on yet.
    struct Slow {
        input: io::Cursor<Vec<u8>>,
        flushes: Arc<AtomicBool>,
    }

    impl Http2Transport for Slow {
        fn recv(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            match self.input.read(buffer)? {
                0 => Err(io::ErrorKind::WouldBlock.into()),
                count => Ok(count),
            }
        }

        fn send_some(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.flushes.load(Ordering::Relaxed) { Ok(()) } else { Err(io::ErrorKind::WouldBlock.into()) }
        }

        fn shutdown(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_message_has_left_only_once_the_transport_is_flushed() {
        for (end, reset) in [(true, false), (true, true), (false, true)] {
            let mut request = head(&[]);
            request[4] = 5;
            let input = [&b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\0\0\0\x04\0\0\0\0\0"[..], &request].concat();
            let flushes = Arc::new(AtomicBool::new(true));
            let transport = Slow { input: io::Cursor::new(input), flushes: Arc::clone(&flushes) };
            let mut server = Http2Session::server(transport, false);
            assert!(matches!(server.next_event(), Ok(Http2Step::Done(Http2Event::Request { stream: 1, end: true, .. }))));
            flushes.store(false, Ordering::Relaxed);
            server.respond(1, 200, &[], false).unwrap();
            server.send_some(1, b"hello", end).unwrap();
            if reset {
                server.reset(1, 0).unwrap();
            }
            assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
            assert_eq!((server.streams.len(), server.abandoned.len()), if reset { (0, 1) } else { (1, 0) });
            flushes.store(true, Ordering::Relaxed);
            assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
            assert!(server.streams.is_empty() && server.abandoned.is_empty() && !server.discarded);
        }
    }

    #[test]
    fn a_reset_by_this_side_of_an_answer_held_back_is_reported() {
        let (client, socket) = sockets();
        let incoming = socket.try_clone().unwrap();
        let (mut client, mut server) = greet(client, socket);
        let mut request = head(&[]);
        request[4] = 5;
        client.write_all(&request).unwrap();
        assert!(matches!(settled(&mut server), Ok(Http2Event::Request { stream: 1, end: true, .. })));
        server.respond(1, 200, &[], false).unwrap();
        // The window closes under what is queued, and then overflows.
        let closed = frame(4, 0, 0, &[0, 4, 0, 0, 0, 0]);
        client.write_all(&closed).unwrap();
        arrive(&incoming, closed.len());
        assert_eq!(server.send_some(1, b"hello", true), Ok(Http2Step::Done(5)));
        assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        client.write_all(&frame(8, 0, 1, &[0x7f, 0xff, 0xff, 0xff]).repeat(2)).unwrap();
        assert_eq!(settled(&mut server), Ok(Http2Event::Reset { stream: 1, code: 3 }));
        assert!(server.streams.is_empty());
    }

    #[test]
    fn interim_answers_are_not_kept_for_a_script_that_does_not_ask() {
        let (mut server, client) = sockets();
        let mut client = Http2Session::client(client, false);
        server.write_all(&frame(4, 0, 0, &[])).unwrap();
        let started = Instant::now();
        let id = loop {
            if let Http2Step::Done(id) = client.request("GET", "/", "host", &[], true).unwrap() {
                break id;
            }
            assert!(started.elapsed() < Duration::from_secs(10));
        };
        client.pause(id.into(), true).unwrap();
        // `:status: 103`, literal without indexing.
        server.write_all(&frame(1, 4, 1, b"\x08\x03103").repeat(1000)).unwrap();
        client.drive();
        let waker = client.waker.clone();
        let Receiving::Response(response) = &mut client.streams.get_mut(&id).unwrap().receiving else { panic!() };
        assert!(response.poll_informational(&mut Context::from_waker(&waker)).is_pending());
        server.write_all(&frame(1, 5, 1, b"\x88")).unwrap();
        client.pause(id.into(), false).unwrap();
        assert!(matches!(settled(&mut client), Ok(Http2Event::Response { status: 200, end: true, .. })));
    }

    #[test]
    fn a_pause_holds_back_an_event_that_a_readiness_check_found() {
        let (mut client, mut server) = pair();
        let id = open(&mut client, &mut server, false);
        assert!(matches!(event(&mut server, &mut client), Http2Event::Request { .. }));
        send(&mut client, &mut server, id, b"early", false);
        until(|| server.is_ready().then_some(()), &mut client);
        server.pause(id.into(), true).unwrap();
        assert!(!server.is_ready());
        assert_eq!(server.next_event(), Ok(Http2Step::Blocked));
        server.pause(id.into(), false).unwrap();
        assert_eq!(event(&mut server, &mut client), data(id, b"early", false));
    }

    #[test]
    fn a_message_of_four_gibibytes_is_taken_from_its_start() {
        let (mut client, mut server) = pair();
        let id = open(&mut client, &mut server, false);
        let block = vec![0; 1 << 32];
        assert!(until(|| done(client.send_some(id.into(), &block, false).unwrap()), &mut server) > 0);
    }
}
