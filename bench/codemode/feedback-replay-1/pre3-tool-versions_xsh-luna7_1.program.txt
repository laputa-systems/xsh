type Tool = {name: Str, path: Str, arg: Str, min: Str, timeout_ms: Int}

pure older(version: Str, minimum: Str) -> Bool {
  let actual = version.split(".")
  let required = minimum.split(".")
  let count = if actual.len() > required.len() { actual.len() } else { required.len() }
  var decided = false
  var result = false
  for i in range(count) {
    let left = if i < actual.len() { actual[i] as Int } else { 0 }
    let right = if i < required.len() { required[i] as Int } else { 0 }
    if !decided and left != right {
      result = left < right
      decided = true
    }
  }
  result
}

let checks = json.read(p"/work/tools.json")?.require(List[Tool])?
const version_pattern = rx"[0-9]+(\.[0-9]+)+"
var all_ok = true

for check in checks {
  let program = check.path
  let limit = 1ms * check.timeout_ms
  let attempt = try run.capture --text --timeout=limit $program $check.arg

  match attempt {
    Ok(out) => {
      if !out.status.ok {
        print f"{check.name} unknown -"
        all_ok = false
      } else {
        let text = out.stdout + out.stderr
        let found = version_pattern.find(text)
        if found.len() == 0 {
          print f"{check.name} unknown -"
          all_ok = false
        } else {
          let version = found[0].text
          if older(version, check.min) {
            print f"{check.name} old {version}"
            all_ok = false
          } else {
            print f"{check.name} ok {version}"
          }
        }
      }
    }
    Err(error) => {
      if error is Timeout {
        print f"{check.name} timeout -"
      } else {
        print f"{check.name} missing -"
      }
      all_ok = false
    }
  }
}

exit 4 unless all_ok
