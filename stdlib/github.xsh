##! GitHub HTTP access, adapted from usr ci-campaign ghapi.xsh.
# Copyright 2026 Joshua Li. Apache-2.0. Modified for XSH.

use stdlib.redact

## The public GitHub REST API origin.
export const API_URL = "https://api.github.com"
const ATTEMPTS = 3
const MAX_PAGES = 100
const SAFE_QUOTE = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_.-~"
const HEX = "0123456789ABCDEF"

## API, transient transport, and permanent failures.
export error GithubError = Api(status: Int, message: Str) | Transient | Permanent
## An API origin, its isolated credential, and retry budget.
export type Client = {api_url: Str, token: Str?, attempts: Int}
## An HTTP response with lower-case header names.
export type Response = {status: Int, headers: Map[Str], body: Str}
## An HTTP request header.
export type Header = {name: Str, value: Str}

type UrlParts = {scheme: Str, authority: Str, hostname: Str, route: Str, query: Str}

proc split_url(url: Str) -> UrlParts {
  var rest = url
  var scheme = ""
  let marker = rest.find("://")
  if marker != null {
    scheme = rest.byte_slice(0, marker).lower()
    rest = rest.byte_slice(marker + 3)
  }
  let fragment = rest.find("#")
  if fragment != null { rest = rest.byte_slice(0, fragment) }
  var end = rest.byte_len()
  for mark in ["/", "?"] {
    let found = rest.find(mark)
    if found != null and found < end { end = found }
  }
  let authority = rest.byte_slice(0, end)
  let remainder = rest.byte_slice(end)
  let query_at = remainder.find("?")
  var route = remainder
  var query = ""
  if query_at != null {
    route = remainder.byte_slice(0, query_at)
    query = remainder.byte_slice(query_at + 1)
  }
  var hostname = authority
  if authority.starts_with("[") {
    let close = authority.find("]")
    if close != null { hostname = authority.byte_slice(1, close - 1) }
  } else {
    let colon = authority.find(":")
    if colon != null { hostname = authority.byte_slice(0, colon) }
  }
  UrlParts(scheme: scheme, authority: authority, hostname: hostname.lower(), route: route, query: query)
}

## Percent-encode one URL path segment.
export pure quote(text: Str) -> Str {
  var out = ""
  for position in range(text.byte_len()) {
    let code = text.byte_at(position) ?? 0
    let char = text.byte_slice(position, 1)
    if code < 128 and char in SAFE_QUOTE { out += char } else {
      out += "%" + HEX.byte_slice(code / 16, 1) + HEX.byte_slice(code % 16, 1)
    }
  }
  out
}

## Create a client, requiring HTTPS except on loopback.
export proc client(api_url: Str, token: Str?) -> Result[Client, Error] {
  var base = api_url
  while base.ends_with("/") { base = base.byte_slice(0, base.byte_len() - 1) }
  let parts = split_url(base)
  if parts.authority == "" or "@" in parts.authority or parts.query != "" or "#" in base {
    return Err(GithubError.Permanent("invalid GitHub API URL"))
  }
  if parts.scheme != "https" and !(parts.scheme == "http" and parts.hostname in ["127.0.0.1", "::1", "localhost"]) {
    return Err(GithubError.Permanent("GitHub API URL must use HTTPS or loopback HTTP"))
  }
  Ok(Client(api_url: base, token: token, attempts: ATTEMPTS))
}

## The host selected by the client, including a nondefault port.
export proc host(client: Client) -> Str {
  if client.api_url == API_URL { "github.com" } else { split_url(client.api_url).authority.lower() }
}

## Select an API and matching environment credential.
export proc default_client() -> Result[Client, Error] {
  let configured_host = (env.get("GH_HOST") ?? "").lower()
  let host = if configured_host == "" { "github.com" } else { configured_host }
  let base = if host == "github.com" { API_URL } else { "https://" + host + "/api/v3" }
  var override = env.get("GITHUB_API_URL") ?? ""
  while override.ends_with("/") { override = override.byte_slice(0, override.byte_len() - 1) }
  if override != "" and configured_host != "" and override != base {
    return Err(GithubError.Permanent("GITHUB_API_URL conflicts with GH_HOST"))
  }
  let url = if override == "" { base } else { override }
  let names = if url == API_URL { ["GH_TOKEN", "GITHUB_TOKEN"] } else { ["GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"] }
  var token = ""
  for name in names {
    let value = env.get(name) ?? ""
    if value != "" { token = value; break }
  }
  client(url, if token == "" { null } else { token })
}

## Whether the response status is successful.
export pure response_ok(response: Response) -> Bool {
  response.status >= 200 and response.status < 300
}

proc send(connection: Client, method: Str, route: Str, body: Str?, extra: List[Header]) -> Result[Response, Error] {
  let _ = client(connection.api_url, connection.token)?
  for header in extra {
    if header.name.trim().lower() in ["host", "authorization", "proxy-authorization"] {
      return Err(GithubError.Permanent("GitHub host and authorization headers are controlled by the client"))
    }
  }
  if route.starts_with("//") or "://" in route or "#" in route {
    return Err(GithubError.Permanent("GitHub route must be relative"))
  }
  var headers = [
    {name: "Accept", value: "application/vnd.github+json"},
    {name: "User-Agent", value: "xsh-github"},
    {name: "X-GitHub-Api-Version", value: "2022-11-28"},
  ] + extra
  let token = connection.token
  if token != null { headers = headers.push({name: "Authorization", value: "Bearer " + token}) }
  var path = route
  while path.starts_with("/") { path = path.byte_slice(1) }
  var base = connection.api_url
  if path == "graphql" and base.ends_with("/api/v3") { base = base.byte_slice(0, base.byte_len() - 7) + "/api" }
  let url = base + "/" + path
  let reply = if body != null {
    net.request({method: method, url: url, headers: headers, body: bytes.from_text(body), timeout: 30s, fail_status: false, redirects: 0})
  } else {
    net.request({method: method, url: url, headers: headers, timeout: 30s, fail_status: false, redirects: 0})
  }
  match reply {
    Ok(found) => {
      var table: Map[Str] = {}
      for header in found.headers {
        let key = header.name.lower()
        if key in table { table = table.set(key, (table.get(key) ?? "") + ", " + header.value) } else { table = table.set(key, header.value) }
      }
      match found.body.utf8() {
        Ok(text) => Ok(Response(status: found.status, headers: table, body: text))
        Err(_) => Err(GithubError.Permanent("GitHub response is not UTF-8"))
      }
    }
    Err(NetError.Connect {message, ..}) => Err(GithubError.Transient(redact.text(message, secrets: if token == null { [] } else { [token] })))
    Err(NetError.ConnectTimeout {message, ..}) => Err(GithubError.Transient(redact.text(message, secrets: if token == null { [] } else { [token] })))
    Err(NetError.Timeout {message, ..}) => Err(GithubError.Transient(redact.text(message, secrets: if token == null { [] } else { [token] })))
    Err(NetError.EmptyReply {message, ..}) => Err(GithubError.Transient(redact.text(message, secrets: if token == null { [] } else { [token] })))
    Err(failure) => Err(GithubError.Permanent(redact.text(failure.message, secrets: if token == null { [] } else { [token] })))
  }
}

## Send a request, retrying only GET within the client's budget.
export proc request(client: Client, method: Str, route: Str, body: Str?, headers: List[Header] = []) -> Result[Response, Error] {
  if client.attempts < 1 or client.attempts > ATTEMPTS { return Err(GithubError.Permanent("GitHub retry budget must be between one and three")) }
  for attempt in range(client.attempts) {
    let final = attempt == client.attempts - 1 or method != "GET"
    match send(client, method, route, body, headers) {
      Ok(response) => {
        let retryable = response.status in [500, 502, 503, 504] or (response.status in [403, 429] and "retry-after" in response.headers)
        if final or !retryable { return Ok(response) }
        let retry_after = response.headers.get("retry-after") ?? ""
        var delay = 0.25
        for step in range(attempt) { delay = delay * 2.0 }
        if retry_after != "" {
          match retry_after.parse_float() {
            Ok(value) => { delay = value }
            Err(_) => { return Ok(response) }
          }
        }
        if delay < 0.0 or delay > 60.0 { return Ok(response) }
        time.sleep(time.millis((delay * 1000.0).round()?))
      }
      Err(GithubError.Transient {message}) => {
        if final { return Err(GithubError.Transient(message)) }
        var delay = 0.25
        for step in range(attempt) { delay = delay * 2.0 }
        time.sleep(time.millis((delay * 1000.0).round()?))
      }
      Err(failure) => { return Err(failure) }
    }
  }
  Err(GithubError.Permanent("GitHub request made no attempt"))
}

## Send a request and require a successful HTTP status.
export proc call(client: Client, method: Str, route: Str, body: Str?, headers: List[Header] = []) -> Result[Response, Error] {
  let response = request(client, method, route, body, headers: headers)?
  if !response_ok(response) { return Err(GithubError.Api(status: response.status, message: f"GitHub returned HTTP {response.status}")) }
  Ok(response)
}

## Get one successful response.
export proc get(client: Client, route: Str) -> Result[Response, Error] {
  call(client, "GET", route, null)
}

proc next_path(link: Str, api_url: Str) -> Result[Str?, Error] {
  let pattern = regex.compile("<([^>]+)>\\s*;\\s*rel=\"next\"")?
  let found = pattern.captures(link)
  if found.len() < 2 { return Ok(null) }
  let target = split_url(found[1])
  let base = split_url(api_url)
  let prefix = base.route + "/"
  if target.scheme != base.scheme or target.authority != base.authority or !target.route.starts_with(prefix) or "#" in found[1] {
    return Err(GithubError.Permanent("GitHub pagination link is outside the API origin"))
  }
  let rest = target.route.byte_slice(prefix.byte_len())
  if target.query != "" { Ok(rest + "?" + target.query) } else { Ok(rest) }
}

## Get all pages, rejecting links outside the configured API origin.
export proc pages(client: Client, route: Str, headers: List[Header] = []) -> Result[List[Response], Error] {
  let separator = if "?" in route { "&" } else { "?" }
  var current: Str? = if "per_page=" in route { route } else { route + separator + "per_page=100" }
  var responses: List[Response] = []
  while current != null {
    if responses.len() == MAX_PAGES { return Err(GithubError.Permanent("GitHub pagination exceeded 100 pages")) }
    let response = call(client, "GET", current, null, headers: headers)?
    responses = responses.push(response)
    current = next_path(response.headers.get("link") ?? "", client.api_url)?
  }
  Ok(responses)
}
