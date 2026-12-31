##! GitHub HTTP access, adapted from usr ci-campaign ghapi.xsh.
# Copyright 2026 Joshua Li. Apache-2.0. Modified for XSH.

use stdlib.redact

## The public GitHub REST API origin.
export const API_URL = "https://api.github.com"
const ATTEMPTS = 3
const MAX_PAGES = 100
## Read-only operation for transports with their own account selection.
export const PULL_QUERY = r"""query Pull($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      number state isDraft headRefOid isInMergeQueue
      mergeQueueEntry { id position state headCommit { oid } }
    }
  }
}"""

## API, transient transport, and permanent failures.
export error GithubError = Api(status: Int, message: Str) | Transient | Permanent
## An API origin, its isolated credential, and retry budget.
export type Client = {api_url: Str, token: Str?, attempts: Int}
## An HTTP response with lower-case header names.
export type Response = {status: Int, headers: Map[Str], body: Str}
## An HTTP request header.
export type Header = {name: Str, value: Str}

## Create a client, requiring HTTPS except on loopback.
export proc client(api_url: Str, token: Str?) -> Result[Client, Error] {
  var base = api_url
  while base.ends_with("/") { base = base.byte_slice(0, base.byte_len() - 1) }
  let parts = net.parse_url(base)?
  if parts.host == null or "@" in base or parts.query != null or parts.fragment != null or !base.starts_with(parts.scheme + "://") {
    return Err(GithubError.Permanent("invalid GitHub API URL"))
  }
  if parts.scheme != "https" and !(parts.scheme == "http" and parts.host in ["127.0.0.1", "[::1]", "localhost"]) {
    return Err(GithubError.Permanent("GitHub API URL must use HTTPS or loopback HTTP"))
  }
  Ok(Client(api_url: base, token:, attempts: ATTEMPTS))
}

## The host selected by the client, including a nondefault port.
export proc host(client: Client) -> Result[Str, Error] {
  return Ok("github.com") when client.api_url == API_URL
  let url = net.parse_url(client.api_url)?
  guard let origin = url.origin else { return Err(GithubError.Permanent("invalid API origin")) }
  Ok(origin.byte_slice(url.scheme.byte_len() + 3))
}

## Select an API and matching environment credential.
export proc default_client() -> Result[Client, Error] {
  let configured_host = (env.get("GH_HOST") ?? "").lower()
  let base = if configured_host in ["", "github.com"] { API_URL } else { "https://" + configured_host + "/api/v3" }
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
  if token != null { headers += [{name: "Authorization", value: "Bearer " + token}] }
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
      if let Ok(text) = found.body.utf8() {
        Ok(Response(found.status, table, text))
      } else {
        Err(GithubError.Permanent("GitHub response is not UTF-8"))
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
    var delay = 0.25
    for _ in range(attempt) { delay = delay * 2.0 }
    match send(client, method, route, body, headers) {
      Ok(response) => {
        let retryable = response.status in [500, 502, 503, 504] or (response.status in [403, 429] and "retry-after" in response.headers)
        return Ok(response) when final or ! retryable
        let retry_after = response.headers.get("retry-after") ?? ""
        if retry_after != "" {
          if let Ok(value) = retry_after.parse_float() { delay = value } else { return Ok(response) }
        }
        return Ok(response) when delay < 0.0 or delay > 60.0
      }
      Err(GithubError.Transient {message}) => {
        return Err(GithubError.Transient(message)) when final
      }
      Err(failure) => { return Err(failure) }
    }
    time.sleep(time.millis((delay * 1000.0).round()?))
  }
  Err(GithubError.Permanent("GitHub request made no attempt"))
}

## Send a request and require a successful HTTP status.
export proc call(client: Client, method: Str, route: Str, body: Str?, headers: List[Header] = []) -> Result[Response, Error] {
  let response = request(client, method, route, body, headers:)?
  if !response_ok(response) { return Err(GithubError.Api(status: response.status, message: f"GitHub returned HTTP {response.status}")) }
  Ok(response)
}

## Submit a GraphQL operation once. Partial data with errors is not a usable result.
export proc graphql(client: Client, query: Str, variables: Map[Any], headers: List[Header] = []) -> Result[Response, Error] {
  let body = json.encode({query: query, variables: variables})?
  let response = call(client, "POST", "graphql", body, headers: headers + [Header(name: "Content-Type", value: "application/json")])?
  let _ = graphql_data(response.body, response.status)?
  Ok(response)
}

proc graphql_data(body: Str, status: Int) -> Result[Map[Any], Error] {
  let envelope = json.decode(body)?.require(Map[Any])?
  if "errors" in envelope {
    let errors = (envelope.get("errors") ?? null).require(List[Any])?
    if !errors.is_empty() { return Err(GithubError.Api(status:, message: "GitHub GraphQL operation returned errors")) }
  }
  match (envelope.get("data") ?? null).require(Map[Any]) {
    Ok(data) => Ok(data)
    Err(_) => Err(GithubError.Permanent("GitHub GraphQL response has no data object"))
  }
}

## GitHub pull request lifecycle.
export enum PullState { Open, Merged, Closed }

## GraphQL and CLI spelling of a lifecycle state.
export pure pull_state_name(state: PullState) -> Str {
  match state {
    Open => "OPEN"
    Merged => "MERGED"
    Closed => "CLOSED"
  }
}

## Identity and head commit, independent of checks and merge readiness.
export type PullRequest = {number: Int, state: PullState, isDraft: Bool, headRefOid: Str, entry: QueueEntry?}

## A mergeable entry still awaits the final pull request disposition.
export enum QueueState: Str {
  Queued = "QUEUED", AwaitingChecks = "AWAITING_CHECKS", Mergeable = "MERGEABLE",
  Unmergeable = "UNMERGEABLE", Locked = "LOCKED",
}
## Commit the caller qualified before enqueuing.
export type QualifiedHead = {oid: Str}
## Opaque GitHub node identifier for one attempt to enter the queue.
export type EntryId = {value: Str}
type Commit = {oid: Str}
## The queue commit may be unavailable while the group is rebuilding.
export type QueueEntry = {id: Str, position: Int, state: QueueState, headCommit: Commit?}
type WirePull = {
  number: Int, state: Str, isDraft: Bool, headRefOid: Str,
  isInMergeQueue: Bool, mergeQueueEntry: QueueEntry?,
}

## Only a merged pull on the expected head proves integration.
export enum Integration { Pending, InQueue(QueueEntry), Removed, Replaced, Integrated, Abandoned, Stale }

## Reconcile the observed entry with the caller's last known queue identity.
export pure integration(pull: PullRequest, expected_head: QualifiedHead, previous_entry: EntryId?) -> Integration {
  return Stale when pull.headRefOid != expected_head.oid
  return Integrated when pull.state == .Merged
  return Abandoned when pull.state == .Closed
  if let entry = pull.entry {
    if let prior = previous_entry { return Replaced when prior.value != entry.id }
    return InQueue(entry)
  }
  if previous_entry == null { Pending } else { Removed }
}

## Look up one numbered pull request without interpolating caller input into GraphQL.
export proc pull_request(client: Client, owner: Str, name: Str, number: Int) -> Result[PullRequest, Error] {
  if owner == "" or name == "" or number < 1 or number > 2147483647 {
    return Err(GithubError.Permanent("expected a repository and a positive pull request number"))
  }
  let variables: Map[Any] = {owner: owner, name: name, number: number}
  let response = graphql(client, PULL_QUERY, variables)?
  decode_pull(response.body, number)
}

## Validate a successful PULL_QUERY response, including partial GraphQL errors.
export proc decode_pull(body: Str, number: Int) -> Result[PullRequest, Error] {
  let pull = json.get(graphql_data(body, 200)?, ["repository", "pullRequest"])?.require(WirePull)?
  if pull.number != number { return Err(GithubError.Permanent("unexpected pull request number")) }
  let state: PullState = match pull.state {
    "OPEN" => Open
    "CLOSED" => Closed
    "MERGED" => Merged
    else => { return Err(GithubError.Permanent("unexpected pull request state")) }
  }
  let entry = pull.mergeQueueEntry
  if pull.isInMergeQueue != (entry != null) or pull.headRefOid == "" {
    return Err(GithubError.Permanent("inconsistent pull request identity or queue membership"))
  }
  if let found = entry {
    if found.id == "" or state != .Open or pull.isDraft {
      return Err(GithubError.Permanent("invalid merge queue entry"))
    }
  }
  Ok(PullRequest(number:, state:, isDraft: pull.isDraft, headRefOid: pull.headRefOid, entry:))
}

## Return the credential selected for this client.
export proc credential(client: Client) -> Result[Str, Error] {
  let token = client.token
  if token == null or token == "" {
    return Err(GithubError.Permanent("no environment credential for this GitHub host"))
  }
  Ok(token)
}

## Verify the configured credential against the selected host and return its login.
export proc authenticated_login(client: Client) -> Result[Str, Error] {
  let token = credential(client)?
  let response = get(client, "user")?
  let login = json.get(json.decode(response.body)?, ["login"])?.require(Str)?
  guard rx"^[A-Za-z0-9_-]+$".matches(login) and token not in login else {
    return Err(GithubError.Permanent("invalid GitHub account name"))
  }
  Ok(login)
}

## Get one successful response.
export proc get(client: Client, route: Str) -> Result[Response, Error] {
  call(client, "GET", route, null)
}

proc next_path(link: Str, api_url: Str) -> Result[Str?, Error] {
  let pattern = regex.compile("<([^>]+)>\\s*;\\s*rel=\"next\"")?
  let found = pattern.captures(link)
  return Ok(null) when found.len() < 2
  let target = net.parse_url(found[1])?
  let base = net.parse_url(api_url)?
  let prefix = if base.path == "/" { "/" } else { base.path + "/" }
  if target.origin != base.origin or !target.path.starts_with(prefix) or target.fragment != null or target.username != "" or target.password != "" {
    return Err(GithubError.Permanent("GitHub pagination link is outside the API origin"))
  }
  let rest = target.path.byte_slice(prefix.byte_len())
  if let query = target.query { Ok(rest + "?" + query) } else { Ok(rest) }
}

## Get all pages, rejecting links outside the configured API origin.
export proc pages(client: Client, route: Str, headers: List[Header] = []) -> Result[List[Response], Error] {
  let separator = if "?" in route { "&" } else { "?" }
  var current: Str? = if "per_page=" in route { route } else { route + separator + "per_page=100" }
  var responses: List[Response] = []
  while current != null {
    if responses.len() == MAX_PAGES { return Err(GithubError.Permanent("GitHub pagination exceeded 100 pages")) }
    let response = call(client, "GET", current, null, headers:)?
    responses += [response]
    current = next_path(response.headers.get("link") ?? "", client.api_url)?
  }
  Ok(responses)
}
