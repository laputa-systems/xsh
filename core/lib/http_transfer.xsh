##! HTTP transfer layer shared by the curl and wget applets.
##!
##! One request description, one executor over the net module, and one
##! classification of its failures, so both applets agree on what a refused
##! connection, a timeout or a certificate problem is and differ only in how
##! they word it. Classification reads the net module's `NetError` variant; the
##! message only carries wording.

use monotonic

## Why a transfer failed, independent of any applet's wording.
export error TransferFailure =
  Dns |
  Connect |
  ConnectTimeout |
  Timeout |
  Certificate |
  Handshake |
  EmptyReply |
  Redirects |
  RefusedRedirect(scheme: Str) |
  Status(code: Int) |
  Scheme |
  Write |
  TrustStore |
  Other

## One HTTP header field.
export type Header = {name: Str, value: Str}

## A request the applets build from their options. `redirects` is the number of
## redirects the engine may follow; `return_redirects` hands a redirect it will
## not follow back as the reply instead of failing, so a caller can follow hop
## by hop with `redirect_request`. `method` must be one the net module sends
## (GET, HEAD, POST, PUT, PATCH, DELETE).
export type Request = {
  method: Str,
  url: Str,
  headers: List[Header],
  body: Bytes,
  timeout: Duration?,
  connect_timeout: Duration?,
  idle_timeout: Duration?,
  redirects: Int,
  return_redirects: Bool,
  verify: Bool,
  cacert: Path?,
  fail_status: Bool,
}

## The response of a transfer without its body.
## `url` is the URL the response came from after redirects and `redirects` how
## many the engine followed to reach it.
export type Reply = {status: Int, reason: Str, headers: List[Header], url: Str, redirects: Int}

# The net record cannot carry a null duration and a record cannot be built a
# field at a time, so an unset limit is a limit no transfer reaches.
const NO_LIMIT = 8760h
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

proc streamed(request: Request) [net, error] -> Result[HttpStream, NetError] {
  let headers = header_records(request.headers)
  let total = request.timeout ?? NO_LIMIT
  let connect = request.connect_timeout ?? NO_LIMIT
  let idle = request.idle_timeout ?? NO_LIMIT
  if let anchor = request.cacert {
    return net.open({
      method: request.method, url: request.url, headers: headers, body: request.body,
      timeout: total, connect_timeout: connect, dns_timeout: connect,
      headers_timeout: idle, body_idle_timeout: idle,
      redirects: request.redirects, redirect_limit: redirect_limit(request), fail_status: request.fail_status,
      tls_verify: request.verify, ca_certificate: anchor,
    })
  }
  net.open({
    method: request.method, url: request.url, headers: headers, body: request.body,
    timeout: total, connect_timeout: connect, dns_timeout: connect,
    headers_timeout: idle, body_idle_timeout: idle,
    redirects: request.redirects, redirect_limit: redirect_limit(request), fail_status: request.fail_status,
    tls_verify: request.verify,
  })
}

## Map a net failure to its cause from its `NetError` variant. The message only
## carries the wording of the failure.
export pure classify(failure: Error) -> TransferFailure {
  let message = failure.message
  match failure {
    NetError.Status {status} => .Status(code: status ?? 0)
    NetError.Dns => .Dns(message)
    NetError.ConnectTimeout => .ConnectTimeout(message)
    NetError.Timeout => .Timeout(message)
    NetError.Connect => .Connect(message)
    NetError.TrustStore => .TrustStore(message)
    NetError.Certificate => .Certificate(message)
    NetError.Tls => .Handshake(message)
    NetError.EmptyReply => .EmptyReply(message)
    NetError.Redirect => .Redirects(message)
    NetError.Unsupported => .Scheme(message)
    NetError.Write => .Write(message)
    else => .Other(message)
  }
}

pure redirect_limit(request: Request) -> Str {
  if request.return_redirects { "return" } else { "error" }
}

pure header_records(headers: List[Header]) -> List[Record] {
  [{name: header.name, value: header.value} for header in headers]
}

## Run a request up to the end of its response head and leave the body to be
## read with `next_part`, so that what arrived before a broken transfer is kept
## and a body of any size passes through without being held in memory.
export proc open(request: Request) [net, error] -> Result[HttpStream, TransferFailure] {
  match streamed(request) {
    Ok(incoming) => Ok(incoming)
    Err(failure) => Err(classify(failure))
  }
}

## The response of an opened stream, with no body.
export pure head_of(incoming: HttpStream) -> Reply {
  {
    status: incoming.status,
    reason: incoming.reason,
    url: incoming.effective_url,
    redirects: incoming.redirect_count,
    headers: [{name: header.name, value: header.value} for header in incoming.headers],
  }
}

## The next bytes of an opened stream's body, or null at its end.
export proc next_part(incoming: HttpStream) [net, error] -> Result[Bytes?, TransferFailure] {
  match incoming.read(1048576) {
    Ok(part) => Ok(part)
    Err(failure) => Err(classify(failure))
  }
}

## Opens what a body is written to and returns its descriptor: standard output
## for null, and otherwise `dest`, cut to its first `keep` bytes when it is a
## regular file. A pipe or a device is written as it is.
export proc open_sink(dest: Path?, keep: Int) [fs, io, error] -> Result[Int, Error] {
  guard let target = dest else { return Ok(1) }
  if ! target.exists() { target.write(b"") }
  let fd = unix.open_fd(target, write: true, nonblock: false)?
  if target.metadata()?.mode / 4096 % 16 == 8 {
    let cut = target.truncate(keep)
    if let Err(failure) = cut { let _ = unix.close_fd(fd); return Err(failure) }
    let _ = unix.seek_fd(fd, keep)?
  }
  Ok(fd)
}

## Closes what `open_sink` opened.
export proc close_sink(fd: Int) [io, error] {
  if fd != 1 { let _ = unix.close_fd(fd) }
}

## `Wed, 21 Oct 2026 07:28:00 GMT` as epoch seconds, or 0 when the date does
## not follow the RFC 1123 shape.
export proc http_date(text: Str) [time] -> Int {
  let words = text.replace(",", with: "").words()
  return 0 when words.len() < 5
  var month = 0
  for number in range(12) {
    if MONTHS[number].lower() == words[2].lower().byte_slice(0, 3) { month = number + 1 }
  }
  let clock = words[4].split(":")
  return 0 when month == 0 or clock.len() != 3
  let stamp = time.from_calendar(words[3].parse_int() ?? 1970, month, words[1].parse_int() ?? 1, clock[0].parse_int() ?? 0, clock[1].parse_int() ?? 0, clock[2].parse_int() ?? 0, true) ?? 0
  stamp / 1000000000
}

## Epoch seconds the way HTTP headers write a date, in English in any locale.
export proc http_date_text(epoch: Int) [time] -> Str {
  let words = (time.format_ms(epoch * 1000, "%w %d %m %Y %H:%M:%S", utc: true) ?? "0 01 01 1970 00:00:00").split(" ")
  f"{DAYS[words[0].parse_int() ?? 0]}, {words[1]} {MONTHS[(words[2].parse_int() ?? 1) - 1]} {words[3]} {words[4]} GMT"
}

## Gives `path` the modification time that a response's Last-Modified header
## names, if it names one.
export proc take_server_time(path: Path, headers: List[Header]) [fs, time] {
  let changed = http_date(header_value(headers, "last-modified") ?? "")
  if changed > 0 { let _ = fs.set_times(path, mtime_ns: changed * 1000000000) }
}

## The value of a response header, case-insensitively, or null.
export pure header_value(headers: List[Header], name: Str) -> Str? {
  let wanted = name.lower()
  for header in headers {
    return header.value when header.name.lower() == wanted
  }
  null
}

## Whether a header list sets `name`, case-insensitively.
export pure has_header(headers: List[Header], name: Str) -> Bool {
  header_value(headers, name) != null
}

## `headers` with every header called `name` removed.
export pure without_header(headers: List[Header], name: Str) -> List[Header] {
  let wanted = name.lower()
  [header for header in headers if header.name.lower() != wanted]
}

## The scheme of a URL, lowercased, or null when it has none.
export pure url_scheme(url: Str) -> Str? {
  let at = url.find("://")
  return null when at == null
  let scheme = url.byte_slice(0, at)
  return null unless rx"^[A-Za-z][A-Za-z0-9+.-]*$".matches(scheme)

  scheme.lower()
}

# Everything between the scheme separator and the first path, query or
# fragment delimiter: userinfo, host and port.
pure authority(url: Str) -> Str {
  let at = url.find("://")
  return "" when at == null
  let rest = url.byte_slice(at + 3)
  var end = rest.byte_len()
  for mark in ["/", "?", "#"] {
    let found = rest.find(mark)
    if found != null and (found ?? end) < end { end = found ?? end }
  }
  rest.byte_slice(0, end)
}

## The authority of a URL as sent in a Host header: host and port exactly as
## written, without userinfo.
export pure url_authority(url: Str) -> Str {
  let full = authority(url)
  let at = full.find("@")
  if at == null { full } else { full.byte_slice(at + 1) }
}

## A URL without its credentials, and those as `user:password`.
export type Location = {url: Str, credentials: Str?}

## Takes the `user:password@` in front of a URL's host out, with its percent
## escapes decoded. The credentials are null when the URL has none.
export pure without_credentials(url: Str) -> Location {
  let full = authority(url)
  let parts = full.split("@")
  return {url: url, credentials: null} when parts.len() == 1
  let host = parts[-1]
  let front = full.byte_slice(0, full.byte_len() - host.byte_len() - 1)
  let start = (url.find("://") ?? 0) + 3
  let user = percent_decode(front)
  {url: f"{url.byte_slice(0, start)}{url.byte_slice(start + front.byte_len() + 1)}", credentials: if ":" in user { user } else { f"{user}:" }}
}

## TEXT with each `%XX` as its byte. An escape that isn't one stays as it is.
export pure percent_decode(text: Str) -> Str {
  let parts = text.split("%")
  let decoded = collect {
    yield bytes.from_text(parts[0])
    for part in parts[1..] {
      if rx"^[0-9A-Fa-f]{2}".matches(part) {
        let digits = "0123456789abcdef"
        let pair = part.byte_slice(0, 2).lower()
        let value = (digits.find(pair.byte_slice(0, 1)) ?? 0) * 16 + (digits.find(pair.byte_slice(1, 1)) ?? 0)
        yield bytes.concat([bytes.from_ints([value]) ?? b"", bytes.from_text(part.byte_slice(2))])
      } else {
        yield bytes.from_text(f"%{part}")
      }
    }
  }
  bytes.concat(decoded).utf8() ?? text
}

## The host of a URL without userinfo or port; bracketed IPv6 literals keep
## their brackets stripped.
export pure url_host(url: Str) -> Str {
  var host = authority(url)
  let at = host.find("@")
  if at != null { host = host.byte_slice(at + 1) }
  if host.starts_with("[") {
    let close = host.find("]")
    return host.byte_slice(1, (close ?? host.byte_len()) - 1)
  }
  let colon = host.find(":")
  if colon != null { host = host.byte_slice(0, colon) }
  host
}

## The port of a URL, or the scheme's default.
export pure url_port(url: Str) -> Int {
  let host = authority(url)
  var tail = host
  let at = tail.find("@")
  if at != null { tail = tail.byte_slice(at + 1) }
  let close = tail.find("]")
  if close != null { tail = tail.byte_slice(close + 1) }
  let colon = tail.find(":")
  if colon != null {
    let parsed = tail.byte_slice(colon + 1).parse_int() ?? -1
    return parsed when parsed >= 0
  }
  if url_scheme(url) == "https" { 443 } else { 80 }
}

## The path component of a URL, always beginning with `/`.
export pure url_path(url: Str) -> Str {
  let at = url.find("://")
  return "/" when at == null
  let rest = url.byte_slice(at + 3)
  let slash = rest.find("/")
  var full = if slash == null { "/" } else { rest.byte_slice(slash) }
  for mark in ["?", "#"] {
    let found = full.find(mark)
    if found != null { full = full.byte_slice(0, found) }
  }
  full
}

## The final path segment of a URL: the name `curl -O` and `wget` save under.
## It is empty for a URL that ends in `/` or has no path.
export pure url_file_name(url: Str) -> Str {
  let parts = url_path(url).split("/")
  parts[-1]
}

# The printable ASCII characters in code order, to turn a byte back to text.
const PRINTABLE = r""" !"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\]^_`abcdefghijklmnopqrstuvwxyz{|}~"""

## Percent-encode bytes for a URL query or form value: unreserved bytes pass
## through, everything else becomes `%XX`, and a space is `+` when `plus_space`.
export pure percent_encode(data: Bytes, plus_space: Bool) -> Str {
  var out = ""
  let digits = "0123456789ABCDEF"
  for index in range(data.len()) {
    let byte = data.byte_at(index) ?? 0
    let plain = (byte >= 48 and byte <= 57) or (byte >= 65 and byte <= 90) or (byte >= 97 and byte <= 122) or byte == 45 or byte == 46 or byte == 95 or byte == 126
    if plain {
      out = f"{out}{PRINTABLE.byte_slice(byte - 32, 1)}"
    } else if byte == 32 and plus_space {
      out = f"{out}+"
    } else {
      out = f"{out}%{digits.byte_slice(byte / 16, 1)}{digits.byte_slice(byte % 16, 1)}"
    }
  }
  out
}

## `Authorization: Basic ...` for `user:password`.
export pure basic_authorization(credentials: Str) -> Header {
  {name: "Authorization", value: f"Basic {bytes.from_text(credentials).base64()}"}
}

## Format a duration in whole or fractional seconds as `S.mmm` text.
export pure seconds_text(millis: Int) -> Str {
  let whole = millis / 1000
  let fraction = millis % 1000
  let pad = if fraction < 10 { "00" } else if fraction < 100 { "0" } else { "" }
  f"{whole}.{pad}{fraction}"
}

## The absolute URL a `Location` value names relative to the URL it answered.
export pure resolve_location(base: Str, location: Str) -> Str {
  return location when url_scheme(location) != null

  let scheme = url_scheme(base) ?? "http"
  return f"{scheme}:{location}" when location.starts_with("//")
  return f"{scheme}://{authority(base)}{location}" when location.starts_with("/")

  let route = url_path(base)
  let directory = route.byte_slice(0, route.byte_len() - url_file_name(base).byte_len())
  f"{scheme}://{authority(base)}{directory}{location}"
}

# Whether two URLs name the same scheme, host and port.
pure same_origin(left: Str, right: Str) -> Bool {
  url_scheme(left) == url_scheme(right) and url_host(left) == url_host(right) and url_port(left) == url_port(right)
}

## The request that follows a redirect `reply` to `request`, or null when the
## reply is not a redirect that names a `Location`. It applies the net module's
## own redirect policy for callers that follow hop by hop: a 301 or 302 answer
## to POST and a 303 answer to anything but GET and HEAD are repeated as GET
## without a body, 307 and 308 repeat the method and body, and credentials and
## an explicit Host header are dropped when the target is another origin.
export pure redirect_request(request: Request, reply: Reply) -> Request? {
  return null unless reply.status in [301, 302, 303, 307, 308]

  let location = header_value(reply.headers, "location")
  return null when location == null

  let target = resolve_location(request.url, location)
  let rewrite = (reply.status in [301, 302] and request.method == "POST") or (reply.status == 303 and request.method not in ["GET", "HEAD"])
  var headers = request.headers
  var method = request.method
  var body = request.body
  if rewrite {
    method = "GET"
    body = b""
    for name in ["content-length", "content-type", "content-encoding", "transfer-encoding"] {
      headers = without_header(headers, name)
    }
  }
  if !same_origin(request.url, target) {
    for name in ["host", "authorization", "proxy-authorization", "cookie"] {
      headers = without_header(headers, name)
    }
  }
  {...request, method: method, url: target, headers: headers, body: body}
}

## An opened stream and how many redirects led to it.
export type Followed = {incoming: HttpStream, redirects: Int}

## Follows redirects to the named schemes only. The net module follows any
## scheme, so a caller that restricts them follows here instead. `request` says
## how many redirects may be followed, and its timeout bounds all hops together
## from `started`.
export proc open_within(request: Request, schemes: List[Str], started: monotonic.Reading) [net, time, error] -> Result[Followed, TransferFailure] {
  var hop: Request = {...request, redirects: 0, return_redirects: true}
  var followed = 0
  while true {
    if let budget = request.timeout {
      let left = budget - time.millis(monotonic.since_ms(started, monotonic.now() ?? started))
      fail .Timeout("the redirects used up the time limit") when left <= 0ms
      hop = {...hop, timeout: left}
    }
    guard let incoming = open(hop) else { |failure| return Err(failure) }
    guard let next = redirect_request(hop, head_of(incoming)) else {
      return Ok({incoming: incoming, redirects: followed})
    }
    let _ = incoming.close()
    fail .Redirects("too many redirects") when followed >= request.redirects
    let scheme = url_scheme(next.url) ?? ""
    fail .RefusedRedirect(scheme:) when scheme not in schemes
    followed += 1
    hop = next
  }
  fail .Other("unreachable")
}

## Computes a cookie's wall-clock expiry in epoch seconds from its Max-Age. A zero or negative age expires it at once
## as second 1, because 0 means a session cookie; an age past the integer range saturates.
export pure cookie_expiry(now_s: Int, max_age_s: Int) -> Int {
  if max_age_s <= 0 { 1 } else if max_age_s > 9223372036854775807 - now_s { 9223372036854775807 } else { now_s + max_age_s }
}
