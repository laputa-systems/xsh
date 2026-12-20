//! Parses the head of an HTTP/1.1 request a server received.

use super::{NetError, NetHeader, NetResult};
use httparse::{Error, Request, Status};

const MAX_HEAD_BYTES: usize = 64 * 1024;
const MAX_HEADERS: usize = 128;

/// The request line and header section, with the bytes they took.
#[derive(Debug, Eq, PartialEq)]
pub struct RequestHead {
    pub method: String,
    pub target: String,
    pub version: &'static str,
    pub headers: Vec<NetHeader>,
    pub consumed: usize,
}

/// Parses the head that starts `bytes`, or returns `None` while it is incomplete.
pub fn parse_request_head(bytes: &[u8]) -> NetResult<Option<RequestHead>> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = Request::new(&mut headers);
    let consumed = match request.parse(&bytes[..bytes.len().min(MAX_HEAD_BYTES)]) {
        Ok(Status::Complete(consumed)) => consumed,
        Ok(Status::Partial) if bytes.len() < MAX_HEAD_BYTES => return Ok(None),
        Ok(Status::Partial) => return Err(too_large(format!("the request head exceeds {MAX_HEAD_BYTES} bytes"))),
        Err(Error::TooManyHeaders) => {
            return Err(too_large(format!("the request head has more than {MAX_HEADERS} headers")));
        }
        Err(error) => return Err(malformed(error.to_string())),
    };
    let (Some(method), Some(target), Some(version)) = (request.method, request.path, request.version) else {
        return Err(malformed("the request line is incomplete"));
    };
    if !target.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(malformed("the request target has a byte outside visible ASCII"));
    }
    let headers = request
        .headers
        .iter()
        .map(|header| match str::from_utf8(header.value) {
            Ok(value) if value.is_ascii() => Ok(NetHeader { name: header.name.to_owned(), value: value.to_owned() }),
            _ => Err(malformed(format!("the value of header `{}` is not ASCII", header.name))),
        })
        .collect::<NetResult<_>>()?;
    Ok(Some(RequestHead {
        method: method.to_owned(),
        target: target.to_owned(),
        version: if version == 0 { "HTTP/1.0" } else { "HTTP/1.1" },
        headers,
        consumed,
    }))
}

fn malformed(message: impl Into<String>) -> NetError {
    NetError::new("net-malformed-head", message.into())
}

fn too_large(message: String) -> NetError {
    NetError::new("net-head-too-large", message)
}
