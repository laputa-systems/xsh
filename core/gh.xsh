#!/bin/xsh
##! A GitHub CLI for supported API reads.

use stdlib.github
use core.lib.gnu

error GhError = Usage : Usage | Unsupported : Usage

type Options = {route: Str, paginate: Bool, include: Bool, headers: List[github.Header], query: Str?}

proc parse_api(argv: List[Str]) -> Result[Options, Error] {
  var route = ""
  var paginate = false
  var include = false
  var headers: List[github.Header] = []
  var query: Str? = null
  var index = 0
  while index < argv.len() {
    let arg = argv[index]
    if arg in ["--paginate"] { paginate = true } else if arg in ["--include", "-i"] { include = true } else if arg in ["--method", "-X", "--hostname", "-H", "--header", "--jq", "-q"] {
      index += 1
      if index >= argv.len() { return Err(GhError.Usage(f"{arg} requires a value")) }
      let value = argv[index]
      if arg in ["--method", "-X"] {
        if value != "GET" { return Err(GhError.Unsupported("only GET is supported")) }
      } else if arg == "--hostname" {
        if value != (env.get("GH_HOST") ?? "github.com") { return Err(GhError.Unsupported("--hostname must match GH_HOST")) }
      } else if arg in ["-H", "--header"] {
        let colon = value.find(":")
        if colon == null or colon == 0 { return Err(GhError.Usage("invalid header")) }
        let name = value.byte_slice(0, colon).trim()
        if name.lower() == "authorization" { return Err(GhError.Unsupported("use the host credential environment variable")) }
        headers = headers.push(github.Header(name: name, value: value.byte_slice(colon + 1).trim()))
      } else { query = value }
    } else if arg.starts_with("-") { return Err(GhError.Unsupported(f"unsupported option: {arg}")) } else if route == "" { route = arg } else { return Err(GhError.Usage("expected one API endpoint")) }
    index += 1
  }
  if route == "" { return Err(GhError.Usage("expected an API endpoint")) }
  Ok(Options(route: route, paginate: paginate, include: include, headers: headers, query: query))
}

proc render_body(body: Str, query: Str?) -> Result[Str, Error] {
  if query == null { return Ok(body) }
  if !(query in [".login", ".default_branch", ".status", ".id"]) { return Err(GhError.Unsupported("unsupported --jq expression")) }
  let value = json.decode(body)?
  let table = value.require(Map[Any])?
  let field = table.get(query.byte_slice(1)) ?? null
  match field {
    text is Str => Ok(text + "\n")
    else => Ok(json.encode(field)? + "\n")
  }
}

proc api(argv: List[Str]) -> Result[Unit, Error] {
  let opts = parse_api(argv)?
  let client = github.default_client()?
  let responses = if opts.paginate { github.pages(client, opts.route, headers: opts.headers)? } else { [github.call(client, "GET", opts.route, null, headers: opts.headers)?] }
  for response in responses {
    if opts.include {
      gnu.write_text(f"HTTP/1.1 {response.status}\r\n")
      for key in response.headers.keys() { gnu.write_text(f"{key}: {response.headers.get(key) ?? ""}\r\n") }
      gnu.write_text("\r\n")
    }
    gnu.write_text(render_body(response.body, opts.query)?)
  }
  Ok(())
}

proc repo_view(argv: List[Str]) -> Result[Unit, Error] {
  if argv.len() != 3 or argv[1] != "--json" { return Err(GhError.Unsupported("repo view requires REPO --json FIELDS")) }
  let parts = argv[0].split("/")
  if parts.len() != 2 or parts[0] == "" or parts[1] == "" { return Err(GhError.Usage("repository must be owner/name")) }
  let fields = argv[2].split(",")
  for field in fields {
    if !(field in ["defaultBranchRef", "nameWithOwner"]) { return Err(GhError.Unsupported(f"unsupported repository field: {field}")) }
  }
  let response = github.get(github.default_client()?, "repos/" + github.quote(parts[0]) + "/" + github.quote(parts[1]))?
  let table = (json.decode(response.body)?).require(Map[Any])?
  var result: Map[Any] = {}
  for field in fields {
    if field == "nameWithOwner" { result = result.set(field, table.get("full_name") ?? null) }
    if field == "defaultBranchRef" { result = result.set(field, {name: table.get("default_branch") ?? null}) }
  }
  gnu.write_text(json.encode(result)? + "\n")
  Ok(())
}

proc main(...argv: List[Str]) -> Result[Unit, Error] {
  if argv == ["--help"] or argv == ["-h"] {
    gnu.write_text("usage: gh api [--method GET] [--header NAME:VALUE] [--paginate] [--include] [--jq EXPR] ENDPOINT\n       gh repo view OWNER/NAME --json defaultBranchRef,nameWithOwner\n")
    return Ok(())
  }
  if argv.len() >= 1 and argv[0] == "api" { return api(argv[1..]) }
  if argv.len() >= 2 and argv[0] == "repo" and argv[1] == "view" { return repo_view(argv[2..]) }
  Err(GhError.Unsupported("supported commands: api and repo view"))
}
