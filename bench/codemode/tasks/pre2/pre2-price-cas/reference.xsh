use svc

type Applied = {sku: Str, old: Int, new: Int}
type Mismatch = {sku: Str, expected: Int, current: Int}
type Failure = {sku: Str, kind: Str}
type Step = {state: Str, current: Int, kind: Str}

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

proc settle(sku: Str, expected: Int, target: Int) -> Step {
  let current = match svc.prices_get(sku) {
    Ok(price) => price.cents
    Err(error) => {
      return Step(state: "failed", current: 0, kind: kind_of(error))
    }
  }

  if current != expected {
    return Step(state: "mismatched", current: current, kind: "")
  }

  if target == current {
    return Step(state: "unchanged", current: current, kind: "")
  }

  match svc.prices_set(sku, expected, target) {
    Ok(_) => {
      return Step(state: "applied", current: current, kind: "")
    }
    Err(error) => {
      if kind_of(error) != "Conflict" {
        return Step(state: "failed", current: 0, kind: kind_of(error))
      }
    }
  }

  let fresh = match svc.prices_get(sku) {
    Ok(price) => price.cents
    Err(error) => {
      return Step(state: "failed", current: 0, kind: kind_of(error))
    }
  }

  if fresh != expected {
    return Step(state: "mismatched", current: fresh, kind: "")
  }

  match svc.prices_set(sku, expected, target) {
    Ok(_) => Step(state: "applied", current: fresh, kind: "")
    Err(error) => Step(state: "failed", current: 0, kind: kind_of(error))
  }
}

var applied: List[Applied] = []
var unchanged: List[Str] = []
var mismatched: List[Mismatch] = []
var failed: List[Failure] = []
var header = true
for line in p"/work/prices.csv".read_text()?.lines() {
  if header {
    header = false
    continue
  }

  if line.trim().is_empty() {
    continue
  }

  let fields = line.split(",")
  let sku = fields[0].trim()
  let expected = fields[1].trim() as Int
  let target = fields[2].trim() as Int
  let step = settle(sku, expected, target)
  if step.state == "applied" {
    applied += [Applied(sku: sku, old: expected, new: target)]
  } else if step.state == "unchanged" {
    unchanged += [sku]
  } else if step.state == "mismatched" {
    mismatched += [Mismatch(sku: sku, expected: expected, current: step.current)]
  } else {
    failed += [Failure(sku: sku, kind: step.kind)]
  }
}

print (json.encode({applied: applied, unchanged: unchanged, mismatched: mismatched, failed: failed})?)
if mismatched.len() > 0 or failed.len() > 0 {
  exit 4
}
