use svc

type RemovalFailure = {stage: Str, target: Str, kind: Str}

if args.len() != 1 {
  eprint "usage: main.xsh REPOSITORY"
  exit 2
}

let repository = args[0]
var cursor = ""
var tags: List[svc.TagRow] = []

while true {
  let page = svc.tags_page(repository, cursor)?
  for row in page.tags {
    if row.digest.is_empty() {
      eprint "tag listing contains an empty digest"
      exit 4
    }
  }
  tags += page.tags
  break when page.next.is_empty()
  cursor = page.next
}

let ordered = tags |> sort-by .name
var kept: List[Str] = []
var protected: Map[Bool] = {}

# In name order, the first tag at a given timestamp wins the tie.
for _slot in range(2) {
  var best = -1
  for i in range(ordered.len()) {
    let row = ordered[i]
    continue when row.name in kept
    if best == -1 {
      best = i
    } else if row.pushedAt > ordered[best].pushedAt {
      best = i
    }
  }
  break when best == -1
  let row = ordered[best]
  kept += [row.name]
  protected[row.digest] = true
}

var removedTags: List[Str] = []
var removedDigests: List[Str] = []
var failures: List[RemovalFailure] = []
var candidates: Map[Bool] = {}

for row in ordered {
  continue when row.name in kept
  let result = svc.tags_remove(repository, row.name)
  let kind = match result {
    Ok(_) => ""
    Err(svc.ServiceError.Timeout {..}) => "Timeout"
    Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
    Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
    Err(svc.ServiceError.NotFound {..}) => "NotFound"
    Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
    Err(svc.ServiceError.Invalid {..}) => "Invalid"
    Err(svc.ServiceError.Conflict {..}) => "Conflict"
    Err(_) => "Failed"
  }
  if kind.is_empty() {
    removedTags += [row.name]
    candidates[row.digest] = true
  } else {
    protected[row.digest] = true
    failures += [RemovalFailure(stage: "tag", target: row.name, kind: kind)]
  }
}

let digests = candidates.keys() |> sort()
for digest in digests {
  continue when protected.get(digest) ?? false
  let result = svc.manifests_remove(repository, digest)
  let kind = match result {
    Ok(_) => ""
    Err(svc.ServiceError.Timeout {..}) => "Timeout"
    Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
    Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
    Err(svc.ServiceError.NotFound {..}) => "NotFound"
    Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
    Err(svc.ServiceError.Invalid {..}) => "Invalid"
    Err(svc.ServiceError.Conflict {..}) => "Conflict"
    Err(_) => "Failed"
  }
  if kind.is_empty() {
    removedDigests += [digest]
  } else {
    failures += [RemovalFailure(stage: "manifest", target: digest, kind: kind)]
  }
}

print (json.encode({kept, removedTags, removedDigests, failures})?)
exit 5 if failures.len() > 0
exit 0
