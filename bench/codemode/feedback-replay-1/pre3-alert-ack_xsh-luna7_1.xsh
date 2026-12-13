use svc

type Task = {id: Str, action: Str}
type Outcome = {id: Str, action: Str, ok: Bool, ticket: Str?, kind: Str?}
type EscRow = {id: Str, ticket: Str}
type FailRow = {id: Str, action: Str, kind: Str}
type Report = {acked: List[Str], escalated: List[EscRow], failed: List[FailRow]}

proc date_ns(date: Str) -> Int {
  let parts = date.split("-")
  time.from_calendar(parts[0] as Int, parts[1] as Int, parts[2] as Int, utc: true)?
}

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

proc perform(task: Task) -> Outcome {
  if task.action == "ack" {
    let result = svc.alerts_ack(task.id)
    match result {
      Ok(_) => Outcome(id: task.id, action: task.action, ok: true, ticket: null, kind: null)
      Err(error) => Outcome(id: task.id, action: task.action, ok: false, ticket: null, kind: error_kind(error))
    }
  } else {
    let result = svc.alerts_escalate(task.id)
    match result {
      Ok(escalation) => Outcome(id: task.id, action: task.action, ok: true, ticket: escalation.ticket, kind: null)
      Err(error) => Outcome(id: task.id, action: task.action, ok: false, ticket: null, kind: error_kind(error))
    }
  }
}

let today = date_ns(args[0])?
let days = args[1] as Int
var alerts: List[svc.Alert] = []
var offset = 0

loop {
  let page = svc.alerts_list(offset, limit: 4)?
  alerts += page
  if page.len() < 4 {
    break
  }
  offset += 4
}

var tasks: List[Task] = []
for alert in alerts {
  let raised = date_ns(alert.raised)?
  let age = (today - raised) / 86400000000000
  if age > days {
    if alert.severity == "critical" {
      tasks += [Task(id: alert.id, action: "escalate")]
    } else {
      tasks += [Task(id: alert.id, action: "ack")]
    }
  }
}

let outcomes = tasks
  |> par-map(jobs: 3) { |task|
    perform(task)?
  }
  |> collect()

var acked: List[Str] = []
var escalated: List[EscRow] = []
var failed: List[FailRow] = []

for outcome in outcomes {
  if outcome.ok {
    if outcome.action == "ack" {
      acked += [outcome.id]
    } else {
      escalated += [EscRow(id: outcome.id, ticket: outcome.ticket ?? "")]
    }
  } else {
    failed += [FailRow(id: outcome.id, action: outcome.action, kind: outcome.kind ?? "Failed")]
  }
}

let report = Report(acked: acked, escalated: escalated, failed: failed)
print (json.encode(report)?)
exit 4 when failed.len() > 0
