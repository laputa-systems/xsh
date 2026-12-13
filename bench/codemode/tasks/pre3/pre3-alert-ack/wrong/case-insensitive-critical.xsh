use svc

type Alert = {id: Str, severity: Str, raised: Str}

type Done = {id: Str, action: Str, ticket: Str?, kind: Str?}

type Escalated = {id: Str, ticket: Str}

type Failed = {id: Str, action: Str, kind: Str}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout => "Timeout"
    svc.ServiceError.Unavailable => "Unavailable"
    svc.ServiceError.RateLimited => "RateLimited"
    svc.ServiceError.NotFound => "NotFound"
    svc.ServiceError.PermissionDenied => "PermissionDenied"
    svc.ServiceError.Invalid => "Invalid"
    svc.ServiceError.Conflict => "Conflict"
    else => "Failed"
  }
}

proc day_number(date: Str) -> Result[Int] {
  let parts = date.split("-")
  let nanos = time.from_calendar(parts[0].parse_int()?, parts[1].parse_int()?, parts[2].parse_int()?, utc: true)?
  nanos / 86400000000000
}

let today = day_number(args[0])?
let days = args[1].parse_int()?

var alerts: List[Alert] = []
var offset = 0
while true {
  let page = svc.alerts_list(offset, 4)?
  alerts += [Alert(id: a.id, severity: a.severity, raised: a.raised) for a in page]
  if page.len() < 4 {
    break
  }

  offset += 4
}

var stale: List[Alert] = []
for alert in alerts {
  if today - day_number(alert.raised)? > days {
    stale += [alert]
  }
}

let done = stale |> par-map(jobs: 3) { |alert|
  if alert.severity.lower() == "critical" {
    match svc.alerts_escalate(alert.id) {
      Ok(opened) => Done(id: alert.id, action: "escalate", ticket: opened.ticket, kind: null)
      Err(error) => Done(id: alert.id, action: "escalate", ticket: null, kind: kind_of(error))
    }
  } else {
    match svc.alerts_ack(alert.id) {
      Ok(_) => Done(id: alert.id, action: "ack", ticket: null, kind: null)
      Err(error) => Done(id: alert.id, action: "ack", ticket: null, kind: kind_of(error))
    }
  }
}

var acked: List[Str] = []
var escalated: List[Escalated] = []
var failed: List[Failed] = []
for item in done {
  if item.kind != null {
    failed += [Failed(id: item.id, action: item.action, kind: item.kind)]
  } else if item.action == "ack" {
    acked += [item.id]
  } else if item.ticket != null {
    escalated += [Escalated(id: item.id, ticket: item.ticket)]
  }
}

print (json.encode({acked: acked, escalated: escalated, failed: failed})?)
if ! failed.is_empty() {
  exit 4
}
