use svc

type Failure = {batch: Int, kind: Str}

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

var rows: List[svc.Row] = []
for line in p"/work/records.jsonl".read_text()?.lines() {
  if line.trim().is_empty() {
    continue
  }

  rows += [json.decode(line)?.require(svc.Row)?]
}

var batches = 0
var stored = 0
var failed: Failure? = null
var start = 0
while start < rows.len() and failed == null {
  let end = if start + 10 < rows.len() { start + 10 } else { rows.len() }
  let number = batches + 1
  let sent = retry [100ms, 300ms, 300ms] on (svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.RateLimited {..}) {
    svc.records_upload(number, rows[start..end])?
  }

  match sent {
    Ok(result) => {
      batches += 1
      stored += result.stored
    }
    Err(error) => failed = Failure(batch: number, kind: kind_of(error))
  }

  start = end
}

print (json.encode({batches: batches, stored: stored, failed: failed})?)
if failed != null {
  exit 4
}
