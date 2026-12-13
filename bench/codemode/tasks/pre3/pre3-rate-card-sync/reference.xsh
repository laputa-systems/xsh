use svc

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

pure prices(table: svc.RateTable) -> Map[Int] {
  var found: Map[Int] = {}
  for rate in table.rates {
    found = found.set(rate.sku, rate.cents)
  }

  found
}

pure stale(entries: List[svc.Rate], known: Map[Int]) -> List[svc.Rate] {
  [entry for entry in entries if (known.get(entry.sku) ?? -1) != entry.cents]
}

let card = args[0]
let size = args[1] as Int
let local = json.read(p"/work/rates.json")?.require(List[svc.Rate])?
let first = svc.rates_list(card)?
var version = first.version
let changes = stale(local, prices(first))
var skipped = local.len() - changes.len()
var updated = 0
var batches = 0
var failed: Str? = null

var at = 0
while at < changes.len() and failed == null {
  let stop = if at + size < changes.len() { at + size } else { changes.len() }
  var pending = changes[at..stop]
  at = stop
  var attempt = 0
  var done = false
  while ! done and failed == null {
    attempt += 1
    match svc.rates_update(card, version, pending) {
      Ok(answer) => {
        version = answer.version
        updated += pending.len()
        batches += 1
        done = true
      }
      Err(error) => {
        if kind_of(error) != "Conflict" or attempt == 2 {
          failed = kind_of(error)
        } else {
          match svc.rates_list(card) {
            Ok(fresh) => {
              version = fresh.version
              let remaining = stale(pending, prices(fresh))
              skipped += pending.len() - remaining.len()
              pending = remaining
              done = pending.is_empty()
            }
            Err(again) => {
              failed = kind_of(again)
            }
          }
        }
      }
    }
  }
}

print (json.encode({updated: updated, skipped: skipped, batches: batches, version: version, failed: failed})?)
if failed != null {
  exit 5
}
