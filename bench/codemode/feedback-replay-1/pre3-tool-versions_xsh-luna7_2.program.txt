type Tool = {name: Str, path: Str, arg: Str, min: Str, timeout_ms: Int}

pure is_older(version: Str, minimum: Str) -> Bool {
  let parts = version.split(".")
  let limits = minimum.split(".")
  let count = if parts.len() > limits.len() { parts.len() } else { limits.len() }

  for i in range(count) {
    let actual = if i < parts.len() { parts[i].parse_int()? } else { 0 }
    let required = if i < limits.len() { limits[i].parse_int()? } else { 0 }
    if actual < required {
      return true
    }
    if actual > required {
      return false
    }
  }
  false
}

const version_pattern = rx"[0-9]+([.][0-9]+)+"
let tools = json.read(p"/work/tools.json")?.require(List[Tool])?
var every_ok = true

for tool in tools {
  let executable = tool.path
  let argument = tool.arg
  let limit = f"{tool.timeout_ms}ms" as Duration
  let attempt = try run.capture --text --timeout=limit $executable $argument

  var status = "unknown"
  var version = "-"

  match attempt {
    Ok(output) => {
      if output.status.ok {
        let matches = version_pattern.find(output.stdout + output.stderr)
        if matches.len() > 0 {
          version = matches[0].text
          if is_older(version, tool.min) {
            status = "old"
          } else {
            status = "ok"
          }
        }
      }
    }
    Err(error) => {
      if error is Timeout {
        status = "timeout"
      } else {
        status = "missing"
      }
    }
  }

  if status != "ok" {
    every_ok = false
  }
  print f"{tool.name} {status} {version}"
}

exit 4 unless every_ok
