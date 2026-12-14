use svc

type Due = {ref: Str, cents: Int}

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

pure limited(error: Error) -> Bool {
  error is (svc.ServiceError.RateLimited | svc.ServiceError.Timeout)
}

pure canon(ref: Str) -> Str {
  ref.trim().upper()
}

proc invoice_page(cursor: Str?) -> Result[svc.InvoicePage] {
  for _ in range(2) {
    match svc.invoices_page(cursor) {
      Ok(page) => {
        return Ok(page)
      }
      Err(error) => {
        if ! limited(error) {
          return Err(error)
        }
      }
    }
  }

  Ok(svc.invoices_page(cursor)?)
}

proc payment_page(cursor: Str?) -> Result[svc.PaymentPage] {
  for _ in range(2) {
    match svc.payments_page(cursor) {
      Ok(page) => {
        return Ok(page)
      }
      Err(error) => {
        if ! limited(error) {
          return Err(error)
        }
      }
    }
  }

  Ok(svc.payments_page(cursor)?)
}

proc all_invoices() -> Result[List[svc.Invoice]] {
  var found: List[svc.Invoice] = []
  var cursor: Str? = null
  for _ in range(10) {
    let page = invoice_page(cursor)?
    found += page.items
    if page.next == null {
      break
    }

    cursor = page.next
  }

  Ok(found)
}

proc all_payments() -> Result[List[svc.Payment]] {
  var found: List[svc.Payment] = []
  var cursor: Str? = null
  for _ in range(10) {
    let page = payment_page(cursor)?
    found += page.items
    if page.next == null {
      break
    }

    cursor = page.next
  }

  Ok(found)
}

let invoices = match all_invoices() {
  Ok(list) => list
  Err(error) => {
    eprint f"failed: {kind_of(error)}"
    exit 5
  }
}

let payments = match all_payments() {
  Ok(list) => list
  Err(error) => {
    eprint f"failed: {kind_of(error)}"
    exit 5
  }
}

let refs = [canon(invoice.ref) for invoice in invoices]
var paid: Map[Int] = {}
var orphans: List[Str] = []
for payment in payments {
  let key = canon(payment.ref)
  if key in refs {
    paid[key] = (paid.get(key) ?? 0) + payment.cents
  } else {
    orphans += [payment.id]
  }
}

var unpaid: List[Due] = []
var overpaid: List[Due] = []
for invoice in invoices |> sort-by { |i| i.ref } {
  let total = paid.get(canon(invoice.ref)) ?? 0
  if total < invoice.cents {
    unpaid += [Due(ref: invoice.ref, cents: invoice.cents - total)]
  } else if total > invoice.cents {
    overpaid += [Due(ref: invoice.ref, cents: total - invoice.cents)]
  }
}

print (json.encode({unpaid: unpaid, overpaid: overpaid, orphans: orphans})?)
if ! unpaid.is_empty() or ! overpaid.is_empty() or ! orphans.is_empty() {
  exit 4
}
