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

pure transient(error: Error) -> Bool {
  error is (svc.ServiceError.Timeout | svc.ServiceError.Unavailable | svc.ServiceError.RateLimited)
}

let budget = args[1] as Int
let job = match svc.jobs_submit(args[0]) {
  Ok(job) => job
  Err(error) => {
    eprint f"jobs_submit failed: {kind_of(error)}"
    exit 5
  }
}

var state = "unknown"
var detail: Str? = null
var polls = 0

while polls < budget {
  if polls > 0 {
    time.sleep(100ms)?
  }

  match svc.jobs_status(job.id) {
    Ok(status) => {
      polls += 1
      state = status.state
      detail = status.detail
    }
    Err(error) => {
      if !transient(error) {
        eprint f"jobs_status failed: {kind_of(error)}"
        exit 5
      }
    }
  }

  if state == "done" or state == "failed" {
    break
  }
}

print (json.encode({id: job.id, state: state, detail: detail, polls: polls})?)
exit 4 unless state == "done"
