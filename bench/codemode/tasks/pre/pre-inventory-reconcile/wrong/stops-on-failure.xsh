use svc

type Count = {sku: Str, count: Int}

type Row = {sku: Str, count: Str, locked: Str}

type Posted = {sku: Str, delta: Int}

type Failure = {sku: Str, kind: Str}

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

pure transient(error: Error) -> Bool {
  error is (svc.ServiceError.Timeout | svc.ServiceError.Unavailable | svc.ServiceError.RateLimited)
}

proc list_counts(site: Str) -> Result[List[Count]] {
  var calls = 0
  while true {
    calls += 1
    match svc.stock_list(site) {
      Ok(rows) => {
        return Ok(rows)
      }
      Err(error) => {
        if calls == 3 or !transient(error) {
          return Err(error)
        }
      }
    }
  }

  Ok([])
}

let site = args[0]
let warehouse = match list_counts(site) {
  Ok(rows) => rows
  Err(error) => {
    eprint f"stock_list failed: {kind_of(error)}"
    exit 5
  }
}

var have: Map[Int] = {}
var locked_in_sheet: Map[Bool] = {}
for row in csv.read(p"/work/stock.csv")?.require(List[Row])? {
  have = have.set(row.sku, row.count as Int)
  locked_in_sheet = locked_in_sheet.set(row.sku, row.locked == "yes")
}

var want: Map[Int] = {}
for row in warehouse {
  want = want.set(row.sku, row.count)
}

var known: Map[Bool] = {}
for sku in have.keys() + want.keys() {
  known = known.set(sku, true)
}

var adjusted: List[Posted] = []
var locked: List[Str] = []
var failed: List[Failure] = []

for sku in known.keys() |> sort-by { |s| s } {
  let delta = (want.get(sku) ?? 0) - (have.get(sku) ?? 0)
  if delta == 0 {
    continue
  }

  if locked_in_sheet.get(sku) ?? false {
    locked += [sku]
    continue
  }

  match svc.ledger_adjust(site, sku, delta) {
    Ok(_) => adjusted += [Posted(sku: sku, delta: delta)]
    Err(error) => {
      failed += [Failure(sku: sku, kind: kind_of(error))]
      break
    }
  }
}

print (json.encode({adjusted: adjusted, locked: locked, failed: failed})?)
exit 4 unless failed.is_empty()
