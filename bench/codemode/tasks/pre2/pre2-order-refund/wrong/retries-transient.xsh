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

proc issue(order: svc.Order) -> Result[svc.Refund] {
  var result = svc.refunds_issue(order.id, order.cents)
  for _ in range(2) {
    match result {
      Ok(_) => {
        break
      }
      Err(failure) => {
        if kind_of(failure) not in ["Timeout", "Unavailable", "RateLimited"] {
          break
        }

        result = svc.refunds_issue(order.id, order.cents)
      }
    }
  }

  result
}

cli main(store: Str) {
  let orders = match svc.orders_list(store) {
    Ok(rows) => rows
    Err(failure) => {
      eprint f"{kind_of(failure)}"
      exit 5
    }
  }

  var handled: List[Str] = []
  var failed = 0
  for order in orders {
    if order.id in handled {
      continue
    }

    handled += [order.id]
    if order.payment != "failed" or order.refunded {
      continue
    }

    match issue(order) {
      Ok(refund) => print f"refunded {order.id} {refund.id}"
      Err(failure) => {
        failed += 1
        print f"failed {order.id} {kind_of(failure)}"
      }
    }
  }

  if failed > 0 {
    exit 4
  }
}
