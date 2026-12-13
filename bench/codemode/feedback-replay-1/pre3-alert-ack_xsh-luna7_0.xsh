use svc

type Outcome = {id: Str, action: Str, ticket: Str, kind: Str}
type Escalated = {id: Str, ticket: Str}
type Failure = {id: Str, action: Str, kind: Str}
type Report = {acked: List[Str], escalated: List[Escalated], failed: List[Failure]}

proc date_ns(date: Str) -> Int {
  let parts = date.split("-")
  let year = parts[0].parse_int()?
  let month = parts[1].parse_int()?
  let day = parts[2].parse_int()?
  time.from_calendar(year, month, day, utc: true)?
}

pure kind_name(e: Error) -> Str {
  match e {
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

let today = date_ns(args[0])?
let days = args[1].parse_int()?

var offset = 0
var alerts: List[svc.Alert] = []
loop {
  let page = svc.alerts_list(offset, limit: 4)?
  alerts += page
  if page.len() < 4 {
    break
  }
  offset += 4
}

var stale: List[svc.Alert] = []
for alert in alerts {
  let raised = date_ns(alert.raised)?
  if today - raised > days * 86400000000000 {
    stale += [alert]
  }
}

let outcomes = stale
  |> par-map(jobs: 3) { |alert|
    if alert.severity == "critical" {
      match svc.alerts_escalate(alert.id) {
        Ok(result) => Outcome(id: alert.id, action: "escalate", ticket: result.ticket, kind: "")
        Err(e) => Outcome(id: alert.id, action: "escalate", ticket: "", kind: kind_name(e))
      }
    } else {
      match svc.alerts_ack(alert.id) {
        Ok(_) => Outcome(id: alert.id, action: "ack", ticket: "", kind: "")
        Err(e) => Outcome(id: alert.id, action: "ack", ticket: "", kind: kind_name(e))
      }
    }
  }
  |> collect()

var acked: List[Str] = []
var escalated: List[Escalated] = []
var failed: List[Failure] = []
for result in outcomes {
  if result.kind != "" {
    failed += [Failure(id: result.id, action: result.action, kind: result.kind)]
  } else if result.action == "ack" {
    acked += [result.id]
  } else {
    escalated += [Escalated(id: result.id, ticket: result.ticket)]
  }
}

let report = Report(acked: acked, escalated: escalated, failed: failed)
print (json.encode(report)?)
exit 4 when failed.len() > 0
