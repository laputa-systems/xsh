use svc

type Stop = {group: Str?, host: Str?, stage: Str, kind: Str?}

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

if args.len() != 2 {
  eprint "usage: cert-rollout ROLLOUT CERT"
  exit 2
}

let rollout = args[0]
let cert = args[1]
var installed: List[Str] = []
var healthy: List[Str] = []
var stopped: Stop? = null

var groups: List[svc.HostGroup] = []
match svc.groups_list(rollout) {
  Ok(rows) => groups = rows
  Err(error) => stopped = Stop(group: null, host: null, stage: "groups", kind: kind_of(error))
}

if stopped == null {
  for group in groups {
    if stopped != null {
      break
    }
    let hosts = group.hosts |> sort()
    for host in hosts {
      match svc.cert_install(host, cert) {
        Ok(_) => installed += [host]
        Err(error) => {
          stopped = Stop(group: group.name, host: host, stage: "install", kind: kind_of(error))
          break
        }
      }
    }
    if stopped == null {
      for host in hosts {
        match svc.health_check(host) {
          Ok(health) => {
            if health.healthy {
              healthy += [host]
            } else {
              stopped = Stop(group: group.name, host: host, stage: "health", kind: null)
              break
            }
          }
          Err(error) => {
            stopped = Stop(group: group.name, host: host, stage: "health", kind: kind_of(error))
            break
          }
        }
      }
    }
  }
}

print (json.encode({installed: installed, healthy: healthy, stopped: stopped})?)
if stopped != null {
  if stopped.kind == null {
    exit 4
  }
  exit 5
}
