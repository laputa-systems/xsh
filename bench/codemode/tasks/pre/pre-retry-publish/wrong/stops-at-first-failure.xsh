use svc

type Item = {id: Str, title: Str, body: Str}

pure kind_of(failure: Error) -> Str {
  match failure {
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

let items = json.read(p"/work/items.json")?.require(List[Item])?
var report: List[Any] = []
var failures = 0

for item in items {
  var attempts = 0
  let published = retry [100ms, 250ms] on (svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.RateLimited {..}) {
    attempts += 1
    svc.feed_publish(item.id, item.title, item.body)?
  }

  match published {
    Ok(receipt) => {
      report += [{id: item.id, status: "published", attempts, receipt: receipt.receipt}]
    }
    Err(failure) => {
      failures += 1
      report += [{id: item.id, status: "failed", attempts, kind: kind_of(failure)}]
      break
      report += [{id: item.id, status: "failed", attempts, kind: kind_of(failure)}]
    }
  }
}

print (json.encode(report)?)
if failures > 0 {
  exit 4
}
