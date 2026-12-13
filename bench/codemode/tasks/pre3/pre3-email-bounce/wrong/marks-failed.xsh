use svc

type State = {last_seq: Int, counts: Map[Int], suppressed: List[Str]}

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

let file = p"/work/state.json"
let state = if file.exists()? {
  json.read(file)?.require(State)?
} else {
  State(last_seq: 0, counts: {}, suppressed: [])
}

var counts = state.counts
var after = state.last_seq
var events = 0
var more = true
while more {
  let page = match svc.bounces_page(after) {
    Ok(found) => found
    Err(failure) => {
      eprint kind_of(failure)
      exit 5
    }
  }

  for event in page.events {
    events += 1
    after = event.seq
    if event.kind == "hard" {
      let address = event.address.lower()
      counts[address] = (counts.get(address) ?? 0) + 1
    }
  }

  more = page.more
}

var suppressed = state.suppressed
var added = 0
var failed = 0
for address in counts.keys() |> sort() {
  if (counts.get(address) ?? 0) >= 3 and address not in state.suppressed {
    match svc.suppressions_add(address) {
      Ok(_) => {
        suppressed += [address]
        added += 1
      }
      Err(_) => {
        suppressed += [address]
        failed += 1
      }
    }
  }
}

let next = State(last_seq: after, counts: counts, suppressed: suppressed |> sort())
file.write_atomic(json.encode(next)?)
print f"events={events} suppressed={added} failed={failed}"
exit 4 unless failed == 0
