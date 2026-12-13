use svc

const cutoff_shape = rx"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$"

pure kind_of(failure: Error) -> Str {
  match failure {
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

## Delete the records of COLLECTION created before CUTOFF (YYYY-MM-DD).
cli main(collection: Str, cutoff: Str) {
  if ! cutoff_shape.matches(cutoff) {
    eprint f"purge: cutoff must be YYYY-MM-DD, got {cutoff}"
    exit 2
  }

  var ids: List[Str] = []
  for row in svc.records_list(collection)? {
    if row.created < cutoff and ! row.hold and row.id not in ids {
      ids += [row.id]
    }
  }

  let results = ids |> par-map(jobs: 3) { |id|
    {id, result: svc.records_delete(collection, id)}
  }

  var deleted: List[Str] = []
  var failed = 0
  for {id, result} in results {
    match result {
      Ok(_) => deleted += [id]
      Err(failure) => {
        failed += 1
        eprint f"purge: {id}: {kind_of(failure)}"
      }
    }
  }

  for id in deleted |> sort() {
    print $id
  }

  if failed > 0 {
    exit 4
  }
}
