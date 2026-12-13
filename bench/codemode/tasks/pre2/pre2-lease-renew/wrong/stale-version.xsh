use svc

const count_shape = rx"^(0|[1-9][0-9]*)$"
const window_shape = rx"^[1-9][0-9]*$"

type Outcome = {renewed: Bool, kind: Str?}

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

if args.len() != 3 or args[0].is_empty() or ! count_shape.matches(args[1]) or ! window_shape.matches(args[2]) {
  eprint "usage: renew POOL NOW WINDOW"
  exit 2
}

let pool = args[0]
let now = args[1] as Int
let horizon = now + args[2] as Int

pure needs_renewal(expires_at: Int) -> Bool {
  expires_at >= now and expires_at <= horizon
}

proc renew(lease: svc.Lease) -> Outcome {
  match svc.leases_renew(pool, lease.id, lease.version) {
    Ok(_) => {
      return Outcome(renewed: true, kind: null)
    }
    Err(error) => {
      if kind_of(error) != "Conflict" {
        return Outcome(renewed: false, kind: kind_of(error))
      }
    }
  }

  let fresh = match svc.leases_get(pool, lease.id) {
    Ok(row) => row
    Err(error) => {
      return Outcome(renewed: false, kind: kind_of(error))
    }
  }

  if ! needs_renewal(fresh.expires_at) {
    return Outcome(renewed: false, kind: null)
  }

  match svc.leases_renew(pool, fresh.id, lease.version) {
    Ok(_) => Outcome(renewed: true, kind: null)
    Err(error) => Outcome(renewed: false, kind: kind_of(error))
  }
}

var seen: List[Str] = []
var renewed: List[Str] = []
var failed = 0
for lease in svc.leases_list(pool)? {
  if lease.id in seen or ! needs_renewal(lease.expires_at) {
    seen += [lease.id]
    continue
  }

  seen += [lease.id]
  let outcome = renew(lease)
  if outcome.renewed {
    renewed += [lease.id]
  } else if outcome.kind != null {
    failed += 1
    eprint f"{lease.id}: {outcome.kind}"
  }
}

for id in renewed |> sort() {
  print $id
}

exit 4 unless failed == 0
