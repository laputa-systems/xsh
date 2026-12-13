use svc

type Transfer = {id: Str, from: Str, to: Str, sku: Str, quantity: Int}

type Report = {id: Str, outcome: Str, kind: Str?}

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

proc handle(t: Transfer) -> Report {
  let level = match svc.stock_level(t.from, t.sku) {
    Ok(found) => found
    Err(error) => {
      return Report(id: t.id, outcome: "failed", kind: kind_of(error))
    }
  }

  if level.on_hand < t.quantity {
    return Report(id: t.id, outcome: "insufficient", kind: null)
  }

  if let Err(error) = svc.stock_withdraw(t.from, t.sku, t.quantity) {
    return Report(id: t.id, outcome: "failed", kind: kind_of(error))
  }

  let failure = match svc.stock_deposit(t.to, t.sku, t.quantity) {
    Ok(_) => {
      return Report(id: t.id, outcome: "done", kind: null)
    }
    Err(_) => match svc.stock_deposit(t.to, t.sku, t.quantity) {
      Ok(_) => {
        return Report(id: t.id, outcome: "done", kind: null)
      }
      Err(error) => error
    }
  }

  match svc.stock_deposit(t.from, t.sku, t.quantity) {
    Ok(_) => Report(id: t.id, outcome: "rolled-back", kind: kind_of(failure))
    Err(error) => Report(id: t.id, outcome: "stuck", kind: kind_of(error))
  }
}

let transfers = json.read(p"/work/transfers.json")?.require(List[Transfer])?
var clean = true
for transfer in transfers {
  let report = handle(transfer)
  print (json.encode(report)?)
  if report.outcome != "done" {
    clean = false
  }
}

exit 4 unless clean
