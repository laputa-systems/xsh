//! A response whose body its reader pulls while the transport is still open.

use super::{
    HttpRequest, NetAgent, NetError, NetRequest, NetResponse, NetResult, async_with_total_timeout,
    final_response, next_response_frame, request_builder, request_config, response_headers, response_reason,
};
use crate::runtime::NetOperation;
use hyper::body::Bytes;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

/// The transport stops reading the connection while this many unread bytes wait.
const BUFFERED_BYTES: usize = 256 * 1024;

/// An open response. Dropping it abandons the body and closes the connection.
pub struct ResponseStream {
    operation: NetOperation,
    channel: Arc<ResponseChannel>,
    _permit: Arc<()>,
}

/// What one read found.
#[derive(Debug, Eq, PartialEq)]
pub enum BodyRead {
    Bytes(Vec<u8>),
    End,
}

#[derive(Default)]
pub(crate) struct ResponseChannel {
    state: Mutex<ChannelState>,
    changed: Condvar,
}

#[derive(Default)]
struct ChannelState {
    head: Option<NetResponse>,
    chunks: VecDeque<Bytes>,
    buffered: usize,
    end: Option<NetResult<()>>,
    transport: Option<Waker>,
}

impl ResponseStream {
    pub(crate) fn new(operation: NetOperation, channel: Arc<ResponseChannel>, permit: Arc<()>) -> Self {
        Self { operation, channel, _permit: permit }
    }

    /// Waits at most `limit` for the response head, which is returned once and
    /// has no body.
    pub fn wait_head(&self, limit: Duration) -> Option<NetResult<NetResponse>> {
        let mut state = self.channel.wait(limit, |state| state.head.is_some() || state.end.is_some());
        match state.head.take() {
            Some(head) => Some(Ok(head)),
            None => match &state.end {
                Some(Err(error)) => Some(Err(error.clone())),
                Some(Ok(())) => Some(Err(NetError::new("net-runtime", "the response head was already taken"))),
                None => None,
            },
        }
    }

    /// Waits at most `limit` for body bytes and takes up to `max` of those that
    /// arrived. A failure is reported after every byte that preceded it.
    pub fn read(&self, max: usize, limit: Duration) -> Option<NetResult<BodyRead>> {
        let mut state = self.channel.wait(limit, |state| !state.chunks.is_empty() || state.end.is_some());
        if state.chunks.is_empty() {
            return state.end.clone().map(|end| end.map(|()| BodyRead::End));
        }
        let mut bytes = Vec::with_capacity(max.min(state.buffered));
        while bytes.len() < max
            && let Some(mut chunk) = state.chunks.pop_front()
        {
            let room = max - bytes.len();
            if chunk.len() > room {
                state.chunks.push_front(chunk.split_off(room));
            }
            bytes.extend_from_slice(&chunk);
        }
        state.buffered -= bytes.len();
        let transport = state.transport.take();
        drop(state);
        if let Some(transport) = transport {
            transport.wake();
        }
        Some(Ok(BodyRead::Bytes(bytes)))
    }
}

impl std::fmt::Debug for ResponseStream {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("ResponseStream").field("operation", &self.operation.id()).finish_non_exhaustive()
    }
}

impl Drop for ResponseStream {
    fn drop(&mut self) {
        // A runtime that no longer accepts commands has already ended its transports.
        let _ = self.operation.cancel();
    }
}

impl ResponseChannel {
    fn lock(&self) -> MutexGuard<'_, ChannelState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self, limit: Duration, ready: impl Fn(&ChannelState) -> bool) -> MutexGuard<'_, ChannelState> {
        self.changed
            .wait_timeout_while(self.lock(), limit, |state| !ready(state))
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    /// Records how the transport ended. Only the first end counts.
    pub(crate) fn finish(&self, end: NetResult<()>) {
        self.lock().end.get_or_insert(end);
        self.changed.notify_all();
    }

    fn publish_head(&self, head: NetResponse) {
        self.lock().head = Some(head);
        self.changed.notify_all();
    }

    /// Waits until the reader has made room, then queues `chunk`.
    async fn push(&self, chunk: Bytes) {
        std::future::poll_fn(|context| {
            let mut state = self.lock();
            if state.buffered < BUFFERED_BYTES {
                return Poll::Ready(());
            }
            state.transport = Some(context.waker().clone());
            Poll::Pending
        })
        .await;
        let mut state = self.lock();
        state.buffered += chunk.len();
        state.chunks.push_back(chunk);
        drop(state);
        self.changed.notify_all();
    }
}

/// Runs one request over HTTP/1.1, publishing its head and then its body to
/// `channel`. The result only says how the exchange ended.
pub(crate) async fn run_open(
    agent: &NetAgent,
    request: NetRequest,
    channel: &ResponseChannel,
    accepted_at: Instant,
) -> NetResult<NetResponse> {
    let config = request_config(&request, accepted_at);
    async_with_total_timeout(config.timeout, accepted_at, async {
        let mut http_request: HttpRequest = request_builder(&request)?;
        let (response, followed) = final_response(&agent.h1_client, &mut http_request, &config).await?;
        let mut head = NetResponse {
            status: i64::from(response.status().as_u16()),
            reason: response_reason(&response),
            bytes: 0,
            headers: response_headers(&response),
            url: request.url,
            effective_url: http_request.url.absolute(),
            redirect_count: followed as i64,
            body: None,
            truncated: false,
        };
        channel.publish_head(head.clone());
        let mut body = response.into_body();
        let mut received = 0_u64;
        while let Some(frame) = next_response_frame(&mut body, &config).await? {
            let frame = frame.map_err(|error| NetError::new("net-io", error.to_string()))?;
            let Ok(mut data) = frame.into_data() else { continue };
            let room = request.max_body_bytes.saturating_sub(received);
            let exceeded = data.len() as u64 > room;
            if exceeded {
                data.truncate(room as usize);
            }
            received += data.len() as u64;
            if !data.is_empty() {
                channel.push(data).await;
            }
            if exceeded {
                return Err(NetError::new(
                    "net-body-limit",
                    format!("response body exceeds {} bytes", request.max_body_bytes),
                ));
            }
        }
        head.bytes = i64::try_from(received).unwrap_or(i64::MAX);
        Ok(head)
    })
    .await
}
