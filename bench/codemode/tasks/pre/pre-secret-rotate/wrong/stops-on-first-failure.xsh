use svc

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    else => "Failed"
  }
}

const valid_name = rx"^[a-z][a-z0-9_-]{0,31}$"

let list = p"/work/secrets.txt"
if !list.exists()? {
  eprint "/work/secrets.txt does not exist"
  exit 2
}

var seen: Map[Bool] = {}
var rotated: Map[Int] = {}
var failures = 0

for line in list.read_text()?.lines() {
  let name = line.trim()
  let repeated = seen.get(name) ?? false
  if name.is_empty() or name.starts_with("#") or repeated {
    continue
  }

  seen = seen.set(name, true)
  if !valid_name.matches(name) {
    print f"failed {name} InvalidName"
    failures += 1
    continue
  }

  match svc.secrets_rotate(name) {
    Ok(rotation) => {
      rotated = rotated.set(name, rotation.version)
      print f"rotated {name} {rotation.version}"
    }
    Err(error) => {
      print f"failed {name} {kind_of(error)}"
      failures += 1
      break
    }
  }
}

if !rotated.is_empty() {
  let file = p"/work/versions.json"
  let old: Map[Int] = if file.exists()? { json.read(file)?.require(Map[Int])? } else { {} }
  let merged: Map[Int] = {...old, ...rotated}
  file.write_atomic(json.encode(merged)?)
}

exit 4 unless failures == 0
