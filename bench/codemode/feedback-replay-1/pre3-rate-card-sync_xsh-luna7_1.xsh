use svc

pure failure_kind(e: Error) -> Str {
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

pure price_map(table: svc.RateTable) -> Map[Int] {
  var found: Map[Int] = {}
  for rate in table.rates {
    found[rate.sku] = rate.cents
  }
  found
}

let card = args[0]
let size = args[1] as Int
let local_rates = json.read(p"/work/rates.json")?.require(List[svc.Rate])?
let initial = svc.rates_list(card)?
var version = initial.version
var service_prices = price_map(initial)
var changes: List[svc.Rate] = []
var skipped = 0

for rate in local_rates {
  if rate.sku in service_prices {
    if service_prices[rate.sku] == rate.cents {
      skipped += 1
    } else {
      changes += [rate]
    }
  } else {
    changes += [rate]
  }
}

var batches: List[List[svc.Rate]] = []
var pending: List[svc.Rate] = []
for rate in changes {
  pending += [rate]
  if pending.len() == size {
    batches += [pending]
    pending = []
  }
}
if pending.len() > 0 {
  batches += [pending]
}

var updated = 0
var successful_batches = 0
var failed: Str? = null
var stopped = false

for batch in batches {
  if !stopped {
    let first = svc.rates_update(card, version, batch)
    match first {
      Ok(result) => {
        version = result.version
        updated += batch.len()
        successful_batches += 1
      }
      Err(err) => {
        if failure_kind(err) == "Conflict" {
          let reread = svc.rates_list(card)
          match reread {
            Ok(table) => {
              version = table.version
              service_prices = price_map(table)
              var remaining: List[svc.Rate] = []
              for rate in batch {
                if rate.sku in service_prices and service_prices[rate.sku] == rate.cents {
                  skipped += 1
                } else {
                  remaining += [rate]
                }
              }
              if remaining.len() > 0 {
                let second = svc.rates_update(card, version, remaining)
                match second {
                  Ok(result) => {
                    version = result.version
                    updated += remaining.len()
                    successful_batches += 1
                  }
                  Err(second_err) => {
                    failed = failure_kind(second_err)
                    stopped = true
                  }
                }
              }
            }
            Err(read_err) => {
              failed = failure_kind(read_err)
              stopped = true
            }
          }
        } else {
          failed = failure_kind(err)
          stopped = true
        }
      }
    }
  }
}

print (json.encode({
  "updated": updated,
  "skipped": skipped,
  "batches": successful_batches,
  "version": version,
  "failed": failed
})?)
if failed != null {
  exit 5
}
