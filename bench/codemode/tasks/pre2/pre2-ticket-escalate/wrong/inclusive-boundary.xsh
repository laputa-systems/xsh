use svc

const now_shape = rx"^([0-9]{4})-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):([0-5][0-9]):([0-5][0-9])Z$"
const hours_shape = rx"^[1-9][0-9]*$"

type Failure = {id: Str, kind: Str}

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

proc epoch_ns(text: Str) -> Int {
  let f = now_shape.captures(text)
  time.from_calendar(f[1] as Int, f[2] as Int, f[3] as Int, f[4] as Int, f[5] as Int, f[6] as Int, utc: true) ?? 0
}

if args.len() != 2 or ! now_shape.matches(args[0]) or ! hours_shape.matches(args[1]) {
  eprint "usage: escalate NOW HOURS (NOW as YYYY-MM-DDTHH:MM:SSZ, HOURS a positive integer)"
  exit 2
}

let cutoff = epoch_ns(args[0]) - args[1] as Int * 3600 * 1000000000

var seen: List[Str] = []
var escalated: List[Str] = []
var failed: List[Failure] = []
var cursor: Str? = null
for _ in range(20) {
  let page = svc.tickets_page(cursor)?
  for ticket in page.tickets {
    if ticket.id in seen {
      continue
    }

    seen += [ticket.id]
    if ticket.state == "open" and ! ticket.escalated and epoch_ns(ticket.opened_at) <= cutoff {
      match svc.tickets_escalate(ticket.id) {
        Ok(_) => escalated += [ticket.id]
        Err(error) => failed += [Failure(id: ticket.id, kind: kind_of(error))]
      }
    }
  }

  if page.next == null {
    break
  }

  cursor = page.next
}

print (json.encode({seen: seen.len(), escalated: escalated, failed: failed})?)
exit 4 unless failed.is_empty()
