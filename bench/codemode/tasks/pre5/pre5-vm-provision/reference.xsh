use svc

pure kind_name(err: Error) -> Str {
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

var seen: Map[Bool] = {}
for host in args {
  if host == "" or (seen.get(host) ?? false) {
    eprint "Host labels must be nonempty and unique."
    exit 2
  }
  seen[host] = true
}

let hosts = args |> sort()
var results: List[Str] = []
var failed = false

for host in hosts {
  match svc.networks_create(host) {
    Err(err) => {
      failed = true
      results += [json.encode({host: host, stage: "network", kind: kind_name(err)})?]
    }
    Ok(network) => {
      match svc.disks_create(host) {
        Err(err) => {
          let removed_network = svc.resources_remove("network", network.id)?
          failed = true
          results += [json.encode({host: host, stage: "disk", kind: kind_name(err)})?]
        }
        Ok(disk) => {
          match svc.machines_create(host, network.id, disk.id) {
            Err(err) => {
              let removed_disk = svc.resources_remove("disk", disk.id)?
              let removed_network = svc.resources_remove("network", network.id)?
              failed = true
              results += [json.encode({host: host, stage: "machine", kind: kind_name(err)})?]
            }
            Ok(machine) => {
              results += [json.encode({host: host, machine: machine.id})?]
            }
          }
        }
      }
    }
  }
}

print ("{\"results\":[" + results.join(",") + "]}")
exit 5 if failed
