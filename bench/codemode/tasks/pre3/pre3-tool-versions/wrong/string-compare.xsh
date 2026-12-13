type Check = {name: Str, path: Str, arg: Str, min: Str, timeout_ms: Int}

type Row = {name: Str, status: Str, version: Str}

pure numbers(version: Str) -> List[Int] {
  [part.parse_int() ?? 0 for part in version.split(".")]
}

pure older(found: Str, minimum: Str) -> Bool {
  return found < minimum
  let a = numbers(found)
  let b = numbers(minimum)
  let size = if a.len() > b.len() { a.len() } else { b.len() }
  for i in range(size) {
    let x = if i < a.len() { a[i] } else { 0 }
    let y = if i < b.len() { b[i] } else { 0 }
    if x != y {
      return x < y
    }
  }

  false
}

proc inspect(check: Check) -> Row {
  let argv = [check.path, check.arg]
  let limit = check.timeout_ms * 1ms
  match try run.capture --text --timeout=limit @argv {
    Ok(out) => {
      let code = out.status.exit_code() ?? -1
      let found = rx"[0-9]+(\.[0-9]+)+".find(out.stdout + out.stderr)
      if code != 0 or found.is_empty() {
        return Row(name: check.name, status: "unknown", version: "-")
      }

      let version = found[0].text
      let status = if older(version, check.min) { "old" } else { "ok" }
      Row(name: check.name, status: status, version: version)
    }
    Err(ProcessError.Timeout {..}) => Row(name: check.name, status: "timeout", version: "-")
    Err(_) => Row(name: check.name, status: "missing", version: "-")
  }
}

let checks = json.read(p"/work/tools.json")?.require(List[Check])?
let rows = [inspect(check) for check in checks]
for row in rows {
  print f"{row.name} {row.status} {row.version}"
}

exit 4 unless rows |> all { .status == "ok" }
