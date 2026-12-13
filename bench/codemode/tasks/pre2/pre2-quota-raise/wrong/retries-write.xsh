use svc

type Request = {team: Str, resource: Str, limit: Int}

type Rejection = {team: Str, resource: Str, reason: Str}

## The reason a request is rejected, or null when it was applied.
proc handle(request: Request) -> Str? {
  let current = match svc.quota_get(request.team, request.resource) {
    Ok(found) => found
    Err(_) => {
      return "unreadable"
    }
  }

  if request.limit <= current.limit {
    return "not-higher"
  }

  if current.used >= request.limit {
    return "in-use"
  }

  match svc.quota_set(request.team, request.resource, request.limit) {
    Ok(_) => null
    Err(_) => match svc.quota_set(request.team, request.resource, request.limit) {
      Ok(_) => null
      Err(_) => "write-failed"
    }
  }
}

let requests = json.read(p"/work/requests.json")?.require(List[Request])?

var order: List[Str] = []
var merged: Map[Request] = {}
for request in requests {
  let key = f"{request.team} {request.resource}"
  if key not in merged.keys() {
    order += [key]
    merged = merged.set(key, request)
  } else if request.limit > merged.get(key)?.limit {
    merged = merged.set(key, request)
  }
}

var applied: List[Request] = []
var rejected: List[Rejection] = []
var clean = true
for key in order {
  let request = merged.get(key)?
  let reason = handle(request)
  if reason == null {
    applied += [request]
  } else {
    rejected += [Rejection(team: request.team, resource: request.resource, reason:)]
    if reason in ["unreadable", "write-failed"] {
      clean = false
    }
  }
}

print (json.encode({applied, rejected})?)
exit 4 unless clean
