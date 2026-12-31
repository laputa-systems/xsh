#!/bin/xsh
##! A GitHub CLI for supported API reads.

use core.lib.gnu
use core.lib.http_transfer
use stdlib.github

error GhError = Usage : Usage | Unsupported : Usage

type Options = {route: Str, paginate: Bool, hostname: Str?, headers: List[github.Header], query: Str?}

proc parse_api(argv: List[Str]) -> Result[Options, Error] {
  var route = ""
  var paginate = false
  var hostname = null
  var query = null
  var index = 0
  let headers: List[github.Header] = collect {
    while index < argv.len() {
      let arg = argv[index]
      if arg in ["--paginate"] {
        paginate = true
      } else if arg in ["--include", "-i"] {
        return Err(GhError.Unsupported("--include is not supported"))
      } else if arg in ["--method", "-X", "--hostname", "-H", "--header", "--jq", "-q"] {
        index += 1
        return Err(GhError.Usage(f"{arg} requires a value")) when index >= argv.len()
        let value = argv[index]
        if arg in ["--method", "-X"] {
          guard value == "GET" else { return Err(GhError.Unsupported("only GET is supported")) }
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
  Ok(Options(route:, paginate:, hostname:, headers:, query:))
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

proc main(...argv: List[Str]) {
  if argv == ["--help"] or argv == ["-h"] {
    gnu.write_text("usage: gh api [--method GET] [--header NAME:VALUE] [--paginate] [--jq EXPR] ENDPOINT\n       gh repo view OWNER/NAME --json defaultBranchRef,nameWithOwner\n")
    return Ok(())
  }
  return api(argv[1..]) when argv.len() >= 1 and argv[0] == "api"
  if argv.len() >= 2 and argv[0] == "repo" and argv[1] == "view" { return repo_view(argv[2..]) }
  Err(GhError.Unsupported("supported commands: api and repo view"))
}
