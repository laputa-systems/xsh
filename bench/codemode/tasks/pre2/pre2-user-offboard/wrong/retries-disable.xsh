use svc

type Report = {name: Str, result: Str, step: Str?, kind: Str?}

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

proc revoke(name: Str) -> Str? {
  var calls = 0
  while true {
    calls += 1
    match svc.tokens_revoke(name) {
      Ok(_) => {
        return null
      }
      Err(error) => {
        if ! transient(error) or calls == 3 {
          return kind_of(error)
        }
      }
    }
  }

  null
}

proc offboard(name: Str) -> Report {
  let revoked = revoke(name)
  if revoked != null {
    return Report(name:, result: "failed", step: "revoke", kind: revoked)
  }

  match svc.users_disable(name) {
    Ok(_) => Report(name:, result: "offboarded", step: null, kind: null)
    Err(error) => {
      if transient(error) {
        if let Ok(_) = svc.users_disable(name) {
          return Report(name:, result: "offboarded", step: null, kind: null)
        }
      }

      Report(name:, result: "failed", step: "disable", kind: kind_of(error))
    }
  }
}

let accounts = match svc.users_list("departed") {
  Ok(found) => found
  Err(error) => {
    eprint kind_of(error)
    exit 5
  }
}

var clean = true
for account in accounts {
  let report = if account.disabled {
    Report(name: account.name, result: "skipped", step: null, kind: null)
  } else {
    offboard(account.name)
  }

  print (json.encode(report)?)
  if report.result == "failed" {
    clean = false
  }
}

exit 4 unless clean
