use svc

type Outcome = {id: Str, kind: Str?}
type Failed = {id: Str, kind: Str}
type Protected = {id: Str, reason: Str}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout => "Timeout"
    svc.ServiceError.Unavailable => "Unavailable"
    svc.ServiceError.RateLimited => "RateLimited"
    svc.ServiceError.NotFound => "NotFound"
    svc.ServiceError.PermissionDenied => "PermissionDenied"
    svc.ServiceError.Invalid => "Invalid"
    svc.ServiceError.Conflict => "Conflict"
    else => "Failed"
  }
}

let grace = args[0].parse_int()?
var manifests: List[svc.Manifest] = []
var offset = 0
while true {
  let page = svc.manifests_list(offset, 4)?
  manifests += page
  if page.len() < 4 { break }
  offset += 4
}

var blobs: List[svc.Blob] = []
var boffset = 0
while true {
  let page = svc.blobs_list(boffset, 5)?
  blobs += page
  if page.len() < 5 { break }
  boffset += 5
}

var referenced: List[Str] = []
for manifest in manifests {
  referenced += [manifest.blob]
}

var eligible: List[svc.Blob] = []
var protected_rows: List[Protected] = []
for blob in blobs {
  if blob.id in referenced {
    protected_rows += [Protected(id: blob.id, reason: "referenced")]
  } else if blob.age_s < grace {
    protected_rows += [Protected(id: blob.id, reason: "young")]
  } else {
    eligible += [blob]
  }
}

let outcomes = eligible |> par-map(jobs: 3) { |blob|
  match svc.blobs_delete(blob.id) {
    Ok(_) => Outcome(id: blob.id, kind: null)
    Err(error) => {
      let _ = svc.blobs_delete(blob.id)
      Outcome(id: blob.id, kind: kind_of(error))
    }
  }
}

var deleted: List[Str] = []
var failed: List[Failed] = []
for outcome in outcomes {
  if outcome.kind == null {
    deleted += [outcome.id]
  } else {
    failed += [Failed(id: outcome.id, kind: outcome.kind ?? "Failed")]
  }
}

print (json.encode({deleted: deleted |> sort(), failed: failed |> sort-by .id, protected: protected_rows |> sort-by .id})?)
if ! failed.is_empty() {
  exit 4
}
