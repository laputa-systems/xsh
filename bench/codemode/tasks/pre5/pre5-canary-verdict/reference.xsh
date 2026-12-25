use svc

type Row = {window: Str, state: Str, kind: Str?}

pure sample_state(baseline_error: Int, canary_error: Int, baseline_p95: Int, canary_p95: Int) -> Str {
  if baseline_error < 0 or baseline_error > 10000 or canary_error < 0 or canary_error > 10000 or baseline_p95 < 0 or canary_p95 < 0 {
    return "invalid"
  }
  if canary_error - baseline_error > 20 or canary_p95 - baseline_p95 > 50 {
    return "regressed"
  }
  "ok"
}

pure unavailable(window: Str, kind: Str) -> Row {
  Row(window: window, state: "unavailable", kind: kind)
}

if args.len() != 1 {
  eprint "usage: main.xsh ROLLOUT"
  exit 2
}

let rollout = args[0]
let ids = svc.windows_list(rollout)?
let windows = ids |> sort()
var rows: List[Row] = []
var has_regression = false
var needs_hold = windows.is_empty()

for window in windows {
  let row = match svc.metrics_read(rollout, window) {
    Ok(sample) => {
      let state = sample_state(sample.baselineErrorBps, sample.canaryErrorBps, sample.baselineP95Ms, sample.canaryP95Ms)
      Row(window: window, state: state, kind: null)
    }
    Err(svc.ServiceError.Timeout {..}) => unavailable(window, "Timeout")
    Err(svc.ServiceError.Unavailable {..}) => unavailable(window, "Unavailable")
    Err(svc.ServiceError.RateLimited {..}) => unavailable(window, "RateLimited")
    Err(svc.ServiceError.NotFound {..}) => unavailable(window, "NotFound")
    Err(svc.ServiceError.PermissionDenied {..}) => unavailable(window, "PermissionDenied")
    Err(svc.ServiceError.Invalid {..}) => unavailable(window, "Invalid")
    Err(svc.ServiceError.Conflict {..}) => unavailable(window, "Conflict")
    else => unavailable(window, "Failed")
  }
  rows += [row]
  if row.state == "regressed" {
    has_regression = true
  }
  if row.state == "invalid" or row.state == "unavailable" {
    needs_hold = true
  }
}

var decision = "promote"
if needs_hold {
  decision = "hold"
}
if has_regression {
  decision = "rollback"
}

let failure_kind = match svc.verdict_apply(rollout, decision) {
  Ok(_) => ""
  Err(svc.ServiceError.Timeout {..}) => "Timeout"
  Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
  Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
  Err(svc.ServiceError.NotFound {..}) => "NotFound"
  Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
  Err(svc.ServiceError.Invalid {..}) => "Invalid"
  Err(svc.ServiceError.Conflict {..}) => "Conflict"
  else => "Failed"
}
var apply_error: Str? = null
if failure_kind != "" {
  apply_error = failure_kind
}

let report = {decision: decision, windows: rows, apply_error: apply_error}
print (json.encode(report)?)
exit 5 if failure_kind != ""
exit 0
