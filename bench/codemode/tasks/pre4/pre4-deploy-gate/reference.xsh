use svc

type Report = {allowed: Bool, reasons: List[Str], deployment: Str?, error: Str?}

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

if args.len() != 1 {
  eprint "usage: deploy-gate COMMIT"
  exit 2
}

let commit = args[0]
var error_kind: Str? = null
var checks: List[svc.Check] = []
match svc.checks_list(commit) {
  Ok(rows) => checks = rows
  Err(error) => error_kind = kind_of(error)
}

var approvals: List[svc.Approval] = []
if error_kind == null {
  match svc.approvals_list(commit) {
    Ok(rows) => approvals = rows
    Err(error) => error_kind = kind_of(error)
  }
}

if error_kind != null {
  print (json.encode(Report(allowed: false, reasons: [], deployment: null, error: error_kind))?)
  exit 5
}

var reasons: List[Str] = []
if checks.is_empty() {
  reasons += ["no-checks"]
} else {
  if ! [c for c in checks if c.status != "completed"].is_empty() {
    reasons += ["checks-pending"]
  }
  let failed = [c for c in checks if c.status == "completed" and c.conclusion != "success" and c.conclusion != "skipped"]
  if ! failed.is_empty() {
    reasons += ["checks-failed"]
  }
}
if ! [a for a in approvals if a.state == "changes_requested"].is_empty() {
  reasons += ["blocked-review"]
}
if [a for a in approvals if a.state == "approved"].len() < 2 {
  reasons += ["not-enough-approvals"]
}

if ! reasons.is_empty() {
  print (json.encode(Report(allowed: false, reasons: reasons, deployment: null, error: null))?)
  exit 4
}

var deployments: List[svc.Deployment] = []
match svc.deployments_list(commit) {
  Ok(rows) => deployments = rows
  Err(error) => error_kind = kind_of(error)
}
if error_kind != null {
  print (json.encode(Report(allowed: false, reasons: [], deployment: null, error: error_kind))?)
  exit 5
}

var deployment: Str? = null
if ! deployments.is_empty() {
  deployment = deployments[0].id
} else {
  match svc.deployments_create(commit) {
    Ok(made) => deployment = made.id
    Err(error) => error_kind = kind_of(error)
  }
  if error_kind != null {
    print (json.encode(Report(allowed: false, reasons: [], deployment: null, error: error_kind))?)
    exit 5
  }
}

print (json.encode(Report(allowed: true, reasons: [], deployment: deployment, error: null))?)
