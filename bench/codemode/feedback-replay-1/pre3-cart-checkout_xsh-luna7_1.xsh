use svc

type InputLine = {sku: Str, quantity: Int}
type Cart = {order: Str, lines: List[InputLine]}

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
    else => "Unknown"
  }
}

let cart = json.read(p"/work/cart.json")?.require(Cart)?

if cart.lines.len() == 0 {
  print f"empty {cart.order}"
  exit 0
}

var lines: List[InputLine] = []
for incoming in cart.lines {
  var found: Int? = null
  for i in range(lines.len()) {
    if lines[i].sku == incoming.sku and found == null {
      found = i
    }
  }

  if found != null {
    lines[found].quantity += incoming.quantity
  } else {
    lines += [incoming]
  }
}

var held: List[svc.Reservation] = []
var rejected_sku: Str? = null
var rejected_kind = ""

for line in lines {
  if rejected_sku == null {
    let result = svc.stock_reserve(cart.order, line.sku, line.quantity)
    match result {
      Ok(reservation) => held += [reservation]
      Err(e) => {
        rejected_sku = line.sku
        rejected_kind = failure_kind(e)
      }
    }
  }
}

var confirmation_failed = false
var confirmation_kind = ""

if rejected_sku == null {
  let ids = [reservation.id for reservation in held]
  let result = svc.orders_confirm(cart.order, ids)
  match result {
    Ok(_) => ()
    Err(e) => {
      confirmation_failed = true
      confirmation_kind = failure_kind(e)
    }
  }
}

if rejected_sku == null and !confirmation_failed {
  print f"confirmed {cart.order}"
  exit 0
}

if rejected_sku != null {
  print f"rejected {rejected_sku} {rejected_kind}"
}
if confirmation_failed {
  print f"unconfirmed {confirmation_kind}"
}

var leaked = false
for step in range(held.len()) {
  let index = held.len() - 1 - step
  let result = svc.stock_release(held[index].id)
  match result {
    Ok(_) => ()
    Err(e) => {
      leaked = true
      print f"leaked {held[index].id} {failure_kind(e)}"
    }
  }
}

if leaked {
  exit 5
}
exit 4
