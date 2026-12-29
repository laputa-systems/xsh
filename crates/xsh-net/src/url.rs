//! Parses addresses by the WHATWG URL Standard.

use super::{NetError, NetResult};
use url::{Origin, Url};

/// The parts of an absolute URL, each as the standard serializes it.
#[derive(Debug, Eq, PartialEq)]
pub struct ParsedUrl {
    pub href: String,
    /// `None` when the standard gives the URL an opaque origin.
    pub origin: Option<String>,
    pub scheme: String,
    pub username: String,
    pub password: String,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub path: String,
    pub query: Option<String>,
    pub params: Vec<(String, String)>,
    pub fragment: Option<String>,
}

/// Parses `text`, resolved against `base` when one is given.
pub fn parse_url(text: &str, base: Option<&str>) -> NetResult<ParsedUrl> {
    let base = base.map(Url::parse).transpose().map_err(|error| malformed("base URL", error))?;
    let url = Url::options().base_url(base.as_ref()).parse(text).map_err(|error| malformed("URL", error))?;
    Ok(ParsedUrl {
        origin: match url.origin() {
            Origin::Opaque(_) => None,
            origin @ Origin::Tuple(..) => Some(origin.ascii_serialization()),
        },
        scheme: url.scheme().to_owned(),
        username: url.username().to_owned(),
        password: url.password().unwrap_or_default().to_owned(),
        host: url.host_str().map(str::to_owned),
        port: url.port(),
        path: url.path().to_owned(),
        query: url.query().map(str::to_owned),
        params: url.query_pairs().into_owned().collect(),
        fragment: url.fragment().map(str::to_owned),
        href: url.into(),
    })
}

// The address can carry a password or a token, so the message leaves it out.
fn malformed(subject: &str, error: url::ParseError) -> NetError {
    NetError::new("net-malformed-url", format!("malformed {subject}: {error}"))
}
