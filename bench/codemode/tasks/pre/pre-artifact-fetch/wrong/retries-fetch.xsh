use svc

type Failure = {name: Str, kind: Str}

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

pure well_formed(name: Str) -> Bool {
  if name.is_empty() or name.starts_with("/") {
    return false
  }

  for part in name.split("/") {
    if part.is_empty() or part == "." or part == ".." {
      return false
    }
  }

  true
}

proc through_link(name: Str) -> Bool {
  var current = p"/work/out"
  for part in name.split("/") {
    current = fp"{current}/{part}"
    if current.is_symlink() ?? false {
      return true
    }
  }

  false
}

let release = args[0]
var fetched: List[Str] = []
var refused: List[Str] = []
var failed: List[Failure] = []

for name in svc.artifacts_list(release)? {
  if ! well_formed(name) or through_link(name) {
    refused += [name]
    continue
  }

  match svc.artifacts_fetch(release, name) {
    Ok(content) => {
      let destination = fp"/work/out/{name}"
      destination.parent().mkdir(parents: true)?
      destination.write(content.text)?
      fetched += [name]
    }
    Err(first) => {
      match svc.artifacts_fetch(release, name) {
        Ok(content) => {
          let destination = fp"/work/out/{name}"
          destination.parent().mkdir(parents: true)?
          destination.write(content.text)?
          fetched += [name]
        }
        Err(_) => failed += [Failure(name:, kind: kind_of(first))]
      }
    }
  }
}

print (json.encode({fetched, refused, failed})?)
if ! refused.is_empty() or ! failed.is_empty() {
  exit 4
}
