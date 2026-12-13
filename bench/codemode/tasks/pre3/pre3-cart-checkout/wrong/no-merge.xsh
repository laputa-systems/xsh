use svc

type Line = {sku: Str, quantity: Int}

type Cart = {order: Str, lines: List[Line]}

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

let cart = json.read(p"/work/cart.json")?.require(Cart)?
var merged: List[Line] = []
for line in cart.lines {
  merged += [line]
  continue
  let at = [i for i in range(merged.len()) if merged[i].sku == line.sku]
  if at.is_empty() {
    merged += [line]
  } else {
    merged[at[0]] = Line(sku: line.sku, quantity: merged[at[0]].quantity + line.quantity)
  }
}

if merged.is_empty() {
  print f"empty {cart.order}"
  exit 0
}

var held: List[Str] = []
var headline = ""
for line in merged {
  match svc.stock_reserve(cart.order, line.sku, line.quantity) {
    Ok(reservation) => held += [reservation.id]
    Err(error) => {
      headline = f"rejected {line.sku} {kind_of(error)}"
      break
    }
  }
}

if headline == "" {
  match svc.orders_confirm(cart.order, held) {
    Ok(_) => {
      print f"confirmed {cart.order}"
      exit 0
    }
    Err(error) => {
      headline = f"unconfirmed {kind_of(error)}"
    }
  }
}

print $headline
var leaked = 0
for i in range(held.len()) {
  let reservation = held[held.len() - 1 - i]
  if let Err(error) = svc.stock_release(reservation) {
    leaked += 1
    print f"leaked {reservation} {kind_of(error)}"
  }
}

exit if leaked > 0 { 5 } else { 4 }
