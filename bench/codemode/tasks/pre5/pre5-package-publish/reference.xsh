use svc

type ReleaseResult = {name: Str, version: Str, status: Str, kind: Str?}

if args.len() != 1 {
  eprint "usage: main.xsh WORKSPACE"
  exit 2
}

let manifest = svc.workspace_manifest(args[0])?
let packages = manifest |> sort-by .name

var known: Map[Bool] = {}
for pkg in packages {
  known[pkg.name] = true
}
for pkg in packages {
  for dep in pkg.deps {
    if !(known.get(dep) ?? false) {
      eprint f"malformed manifest: {pkg.name} depends on missing package {dep}"
      exit 4
    }
  }
}

# Compute the complete handling order before calling the registry.
var ordered: List[Int] = []
var scheduled: Map[Bool] = {}
for step in range(packages.len()) {
  var chosen = -1
  for i in range(packages.len()) {
    let pkg = packages[i]
    if scheduled.get(pkg.name) ?? false {
      continue
    }
    var ready = true
    for dep in pkg.deps {
      if !(scheduled.get(dep) ?? false) {
        ready = false
        break
      }
    }
    if ready {
      chosen = i
      break
    }
  }
  if chosen == -1 {
    eprint "malformed manifest: dependency cycle"
    exit 4
  }
  let pkg = packages[chosen]
  scheduled[pkg.name] = true
  ordered += [chosen]
}

var satisfied: Map[Bool] = {}
var results: List[ReleaseResult] = []
var any_failed = false
for i in ordered {
  let pkg = packages[i]
  var blocked = false
  for dep in pkg.deps {
    if !(satisfied.get(dep) ?? false) {
      blocked = true
      break
    }
  }

  var status = "blocked"
  var kind: Str? = null
  if !blocked {
    let presence = svc.registry_check(pkg.name, pkg.version)?
    if presence.published {
      status = "already-published"
    } else {
      status = "failed"
      match svc.registry_publish(pkg.name, pkg.version) {
        Ok(_) => { status = "published" }
        Err(svc.ServiceError.Timeout {..}) => { kind = "Timeout" }
        Err(svc.ServiceError.Unavailable {..}) => { kind = "Unavailable" }
        Err(svc.ServiceError.RateLimited {..}) => { kind = "RateLimited" }
        Err(svc.ServiceError.NotFound {..}) => { kind = "NotFound" }
        Err(svc.ServiceError.PermissionDenied {..}) => { kind = "PermissionDenied" }
        Err(svc.ServiceError.Invalid {..}) => { kind = "Invalid" }
        Err(svc.ServiceError.Conflict {..}) => { kind = "Conflict" }
        else => { kind = "Failed" }
      }
    }
  }

  if status == "failed" {
    any_failed = true
  }
  satisfied[pkg.name] = status == "published" or status == "already-published"
  results += [ReleaseResult(name: pkg.name, version: pkg.version, status: status, kind: kind)]
}

print (json.encode({results})?)
exit 5 if any_failed
exit 0
