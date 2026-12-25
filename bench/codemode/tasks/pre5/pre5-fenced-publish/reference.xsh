use svc

type Failure = {stage: Str, kind: Str}

pure service_kind(err: Error) -> Str {
  match err {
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

if args.len() != 1 {
  eprint "expected exactly one lock name"
  exit 2
}

let name = args[0]
let raw = json.read(p"/work/records.json")?
let checked = raw.require(List[Str])
if checked is Err(_) {
  eprint "records.json must contain an array of strings"
  exit 2
}

let records = checked?
let sorted = records |> sort()
var published: List[Str] = []
var failure: Failure? = null

if !sorted.is_empty() {
  match svc.locks_take(name) {
    Err(err) => {
      failure = Failure(stage: "take", kind: service_kind(err))
    }
    Ok(fence) => {
      let token = fence.token
      var in_batch = 0

      for record in sorted {
        if in_batch == 2 {
          match svc.locks_renew(name, token) {
            Ok(_) => ()
            Err(err) => {
              failure = Failure(stage: "renew", kind: service_kind(err))
            }
          }
          if failure != null {
            break
          }
          in_batch = 0
        }

        match svc.records_publish(name, token, record) {
          Ok(_) => {
            published += [record]
            in_batch += 1
          }
          Err(err) => {
            failure = Failure(stage: "publish", kind: service_kind(err))
          }
        }
        if failure != null {
          break
        }
      }

      let _released = svc.locks_release(name, token)?
    }
  }
}

print (json.encode({published, failure})?)
exit 5 if failure != null
exit 0
