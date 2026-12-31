#!/bin/xsh
##! A GitHub CLI for REST reads and explicit GraphQL requests.

use core.lib.gnu
use core.lib.http_transfer
use stdlib.github

error GhError = Usage : Usage | Unsupported : Usage

type Options = {route: Str, paginate: Bool, hostname: Str?, headers: List[github.Header], query: Str?, document: Str?, variables: Map[Any]}

proc parse_api(argv: List[Str]) -> Result[Options, Error] {
  var route = ""
  var paginate = false
  var hostname = null
  var query = null
  var document = null
  var variables: Map[Any] = {}
  var explicit_get = false
  var index = 0
  let headers: List[github.Header] = collect {
    while index < argv.len() {
      let arg = argv[index]
      if arg in ["--paginate"] {
        paginate = true
      } else if arg in ["--include", "-i"] {
        return Err(GhError.Unsupported("--include is not supported"))
      } else if arg in ["-f", "--raw-field", "-F", "--field"] {
        index += 1
        return Err(GhError.Usage(f"{arg} requires a value")) when index >= argv.len()
        let field = argv[index]
        let at = field.find("=")
        return Err(GhError.Usage("expected NAME=VALUE")) when at == null or at == 0
        let name = field.byte_slice(0, at)
        let raw = field.byte_slice(at + 1)
        let typed = arg in ["-F", "--field"]
        if typed and (raw.starts_with("@") or "{" in raw) {
          return Err(GhError.Unsupported("field files and placeholders are unsupported"))
        }
        if name == "query" {
          return Err(GhError.Usage("duplicate query")) when document != null
          document = raw
        } else {
          if name in variables or name == "operationName" or !rx"^[_A-Za-z][_A-Za-z0-9]*$".matches(name) {
            return Err(GhError.Unsupported("expected a unique GraphQL variable name"))
          }
          if typed and (raw in ["true", "false", "null"] or rx"^-?[0-9]+$".matches(raw)) {
            variables = variables.set(name, json.decode(raw)?)
          } else {
            variables = variables.set(name, raw)
          }
        }
      } else if arg in ["--method", "-X", "--hostname", "-H", "--header", "--jq", "-q"] {
        index += 1
        return Err(GhError.Usage(f"{arg} requires a value")) when index >= argv.len()
        let value = argv[index]
        if arg in ["--method", "-X"] {
          guard value == "GET" else { return Err(GhError.Unsupported("only GET is supported")) }
          explicit_get = true
        } else if arg == "--hostname" {
          hostname = value
        } else if arg in ["-H", "--header"] {
          let colon = value.find(":")
          return Err(GhError.Usage("invalid header")) when colon == null or colon == 0
          let name = value.byte_slice(0, colon).trim()
          if name.lower() == "authorization" {
            return Err(GhError.Unsupported("use the host credential environment variable"))
          }

          yield github.Header(name:, value: value.byte_slice(colon + 1).trim())
        } else {
          guard value in [".login", ".default_branch", ".status", ".id"] else {
            return Err(GhError.Unsupported("unsupported --jq expression"))
          }

          query = value
        }
      } else if arg.starts_with("-") {
        return Err(GhError.Unsupported(f"unsupported option: {arg}"))
      } else if route == "" {
        route = arg
      } else {
        return Err(GhError.Usage("expected one API endpoint"))
      }

      index += 1
    }
  }
  return Err(GhError.Usage("expected an API endpoint")) when route == ""
  if route == "graphql" {
    if explicit_get or paginate or query != null or document == null or document.trim() == "" {
      return Err(GhError.Usage("graphql requires a query without GET, pagination or --jq"))
    }
  } else if document != null or !variables.is_empty() {
    return Err(GhError.Unsupported("fields require graphql"))
  }
  Ok(Options(route:, paginate:, hostname:, headers:, query:, document:, variables:))
}

proc render_body(body: Str, query: Str?) -> Result[Str, Error] {
  guard query != null else { return Ok(body) }
  let value = json.decode(body)?
  let table = value.require(Map[Any])?
  let field = table.get(query.byte_slice(1)) ?? null
  if let text is Str = field {
    Ok(text + "\n")
  } else {
    Ok(json.encode(field)? + "\n")
  }
}

proc api(argv: List[Str]) {
  let opts = parse_api(argv)?
  let client = github.default_client()?
  if opts.hostname != null and opts.hostname.lower() != github.host(client)? { return Err(GhError.Unsupported("--hostname must match the selected API host")) }
  if let document = opts.document {
    let response = github.graphql(client, document, opts.variables, headers: opts.headers)?
    gnu.write_text(response.body)
    return Ok(())
  }
  let responses = if opts.paginate { github.pages(client, opts.route, headers: opts.headers)? } else { [github.call(client, "GET", opts.route, null, headers: opts.headers)?] }
  for response in responses {
    gnu.write_text(render_body(response.body, opts.query)?)
  }
  Ok(())
}

proc repo_view(argv: List[Str]) {
  if argv.len() != 3 or argv[1] != "--json" { return Err(GhError.Unsupported("repo view requires REPO --json FIELDS")) }
  let parts = argv[0].split("/")
  if parts.len() != 2 or parts[0] == "" or parts[1] == "" { return Err(GhError.Usage("repository must be owner/name")) }
  let fields = argv[2].split(",")
  for field in fields {
    guard field in ["defaultBranchRef", "nameWithOwner"] else { return Err(GhError.Unsupported(f"unsupported repository field: {field}")) }
  }
  let segments = [http_transfer.percent_encode(bytes.from_text(part), false) for part in parts]
  let response = github.get(github.default_client()?, "repos/" + segments.join(separator: "/"))?
  let table = json.decode(response.body)?.require(Map[Any])?
  var result: Map[Any] = {}
  for field in fields {
    if field == "nameWithOwner" { result = result.set(field, table.get("full_name") ?? null) }
    if field == "defaultBranchRef" { result = result.set(field, {name: table.get("default_branch") ?? null}) }
  }
  gnu.write_text(json.encode(result)? + "\n")
  Ok(())
}

type PullOptions = {repo: Str, fields: Str, operands: List[Str]}
enum PullField { Number, State, Draft, HeadOid }

proc pr_view(argv: List[Str]) {
  let opts: PullOptions = cli.applet(argv, {
    repo: {form: "-R --repo REPO", default: ""},
    fields: {form: "--json FIELDS", default: ""},
    operands: {form: "...NUMBER"},
  })?
  let parts = opts.repo.split("/")
  if parts.len() != 2 or opts.operands.len() != 1 or !rx"^[1-9][0-9]{0,9}$".matches(opts.operands[0]) {
    return Err(GhError.Usage("pr view requires NUMBER --repo OWNER/NAME --json FIELDS"))
  }
  var fields: List[PullField] = []
  for field in opts.fields.split(",") {
    let key: PullField = match field {
      "number" => Number
      "state" => State
      "isDraft" => Draft
      "headRefOid" => HeadOid
      else => { return Err(GhError.Unsupported(f"unsupported pull request field: {field}")) }
    }
    fields += [key]
  }
  let pull = github.pull_request(github.default_client()?, parts[0], parts[1], opts.operands[0] as Int)?
  var result: Map[Any] = {}
  for field in fields {
    match field {
      Number => { result = result.set("number", pull.number) }
      Draft => { result = result.set("isDraft", pull.isDraft) }
      HeadOid => { result = result.set("headRefOid", pull.headRefOid) }
      State => {
        result = result.set("state", github.pull_state_name(pull.state))
      }
    }
  }
  gnu.write_text(json.encode(result)? + "\n")
  Ok(())
}

type AuthOptions = {hostname: List[Str]}

proc auth_client(argv: List[Str]) -> Result[github.Client, Error] {
  let client = github.default_client()?
  let host = github.host(client)?
  let opts: AuthOptions = cli.applet(argv, {hostname: {form: "--hostname HOST", repeated: true}})?
  if opts.hostname.len() > 1 or (opts.hostname.len() == 1 and opts.hostname[0].lower() != host) {
    return Err(GhError.Unsupported("--hostname must match the selected API host"))
  }
  Ok(client)
}

proc auth_status(argv: List[Str]) {
  let client = auth_client(argv)?
  let host = github.host(client)?
  let login = github.authenticated_login(client)?
  gnu.write_text(f"Logged in to {host} account {login}\n")
  Ok(())
}

proc auth_token(argv: List[Str]) {
  let token = github.credential(auth_client(argv)?)?
  gnu.write_text(token + "\n")
  Ok(())
}

proc main(...argv: List[Str]) {
  if argv == ["--help"] or argv == ["-h"] {
    gnu.write_text("usage: gh api [--method GET] [--header NAME:VALUE] [--paginate] [--jq EXPR] ENDPOINT\n       gh api graphql -f query=DOCUMENT [-F NAME=VALUE ...]\n       gh repo view OWNER/NAME --json defaultBranchRef,nameWithOwner\n       gh pr view NUMBER --repo OWNER/NAME --json FIELDS\n       gh auth status|token [--hostname HOST]\n")
    return Ok(())
  }
  return api(argv[1..]) when argv.len() >= 1 and argv[0] == "api"
  if argv.len() >= 2 and argv[0] == "repo" and argv[1] == "view" { return repo_view(argv[2..]) }
  return pr_view(argv[2..]) when argv.len() >= 2 and argv[0] == "pr" and argv[1] == "view"
  return auth_status(argv[2..]) when argv.len() >= 2 and argv[0] == "auth" and argv[1] == "status"
  return auth_token(argv[2..]) when argv.len() >= 2 and argv[0] == "auth" and argv[1] == "token"
  Err(GhError.Unsupported("supported commands: api, repo view, pr view, auth status and auth token"))
}
