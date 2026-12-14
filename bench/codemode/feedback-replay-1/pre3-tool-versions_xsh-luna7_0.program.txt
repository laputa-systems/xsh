type Tool = {name: Str, path: Str, arg: Str, min: Str, timeout_ms: Int}

const version_pattern = rx"[0-9]+(\.[0-9]+)+"

proc older(version: Str, minimum: Str) -> Bool {
  let actual_parts = version.split(".")
  let minimum_parts = minimum.split(".")
  let count = if actual_parts.len() > minimum_parts.len() {
    actual_parts.len()
  } else {
    minimum_parts.len()
  }

  for i in range(count) {
    let actual = if i < actual_parts.len() {
      actual_parts[i].parse_int()?
    } else {
      0
    }
    let required = if i < minimum_parts.len() {
      minimum_parts[i].parse_int()?
    } else {
      0
    }

    if actual < required {
      return true
    }
    if actual > required {
      return false
    }
  }
  false
}

let tools = json.read(p"/work/tools.json")?.require(List[Tool])?
var all_ok = true

for tool in tools {
  let executable = tool.path
  let argument = tool.arg
  let limit = f"{tool.timeout_ms}ms" as Duration
  let result = try run.capture --text --timeout=limit $executable $argument

  match result {
    Ok(output) => {
      if !output.status.ok {
        print f"{tool.name} unknown -"
        all_ok = false
      } else {
        let combined = output.stdout + output.stderr
        let found = version_pattern.find(combined)
        if found.len() == 0 {
          print f"{tool.name} unknown -"
          all_ok = false
        } else {
          let reported = found[0].text
          if older(reported, tool.min)? {
            print f"{tool.name} old {reported}"
            all_ok = false
          } else {
            print f"{tool.name} ok {reported}"
          }
        }
      }
    }
    Err(problem) => {
      if problem is Timeout {
        print f"{tool.name} timeout -"
      } else {
        print f"{tool.name} missing -"
      }
      all_ok = false
    }
  }
}

exit 4 unless all_ok
