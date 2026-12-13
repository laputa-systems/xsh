use svc

type Outcome = {id: Str, action: Str, success: Bool, ticket: Str, kind: Str}
type Escalated = {id: Str, ticket: Str}
type Failed = {id: Str, action: Str, kind: Str}

pure error_kind(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    svc.ServiceError.Failed {..} => "Failed"
    else => "Failed"
  }
}

proc handle(alert: svc.Alert) -> Outcome {
  if alert.severity == "critical" {
    let result = svc.alerts_escalate(alert.id)
    match result {
      Ok(escalation) => Outcome(id: alert.id, action: "escalate", success: true, ticket: escalation.ticket, kind: "")
      Err(error) => Outcome(id: alert.id, action: "escalate", success: false, ticket: "", kind: error_kind(error))
    }
  } else {
    let result = svc.alerts_ack(alert.id)
    match result {
      Ok(_) => Outcome(id: alert.id, action: "ack", success: true, ticket: "", kind: "")
      Err(error) => Outcome(id: alert.id, action: "ack", success: false, ticket: "", kind: error_kind(error))
    }
  }
}

let today_fields = args[0].split("-")
let today_ns = time.from_calendar(
  today_fields[0] as Int,
  today_fields[1] as Int,
  today_fields[2] as Int,
  utc: true
)?
let days = args[1] as Int

var alerts: List[svc.Alert] = []
var offset = 0
var finished = false
while !finished {
  let page = svc.alerts_list(offset: offset, limit: 4)?
  alerts += page
  if page.len() < 4 {
    finished = true
  } else {
    offset += 4
  }
}

var stale: List[svc.Alert] = []
for alert in alerts {
  let fields = alert.raised.split("-")
  let raised_ns = time.from_calendar(
    fields[0] as Int,
    fields[1] as Int,
    fields[2] as Int,
    utc: true
  )?
  if today_ns - raised_ns > days * 86400000000000 {
    stale += [alert]
  }
}

let outcomes = stale
  |> par-map(jobs: 3) { |alert|
    handle(alert)?
  }
  |> collect()

var acked: List[Str] = []
var escalated: List[Escalated] = []
var failed: List[Failed] = []
for outcome in outcomes {
  if outcome.success {
    if outcome.action == "ack" {
      acked += [outcome.id]
    } else {
      escalated += [Escalated(id: outcome.id, ticket: outcome.ticket)]
    }
  } else {
    failed += [Failed(id: outcome.id, action: outcome.action, kind: outcome.kind)]
  }
}

print (json.encode({acked: acked, escalated: escalated, failed: failed})?)
exit 4 when failed.len() > 0
