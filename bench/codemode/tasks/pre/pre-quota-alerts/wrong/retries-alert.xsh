use svc

type Candidate = {volume: Str, owner: Str, percent: Int, usage: Int}

type Line = {volume: Str, percent: Int, alert: Str?, failed: Str?}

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

proc read_region(region: Str) -> List[svc.Quota]? {
  for _ in range(3) {
    match svc.quotas_list(region) {
      Ok(rows) => {
        return rows
      }
      Err(error) => {
        if ! transient(error) {
          return null
        }
      }
    }
  }

  null
}

var regions: List[Str] = []
for line in p"/work/regions.txt".read_text()?.lines() {
  let name = line.trim()
  if ! name.is_empty() and name not in regions {
    regions += [name]
  }
}

var candidates: List[Candidate] = []
var unreadable: List[Str] = []
for region in regions {
  let rows = read_region(region)
  if rows == null {
    unreadable += [region]
    continue
  }

  for row in rows {
    if row.limit_mb > 0 and row.used_mb * 100 > row.limit_mb * 90 {
      candidates += [Candidate(
        volume: row.volume,
        owner: row.owner,
        percent: row.used_mb * 100 / row.limit_mb,
        usage: row.used_mb * 1000000000000 / row.limit_mb,
      )]
    }
  }
}

let ordered = candidates |> sort-by .volume |> sort-by(desc: true) .usage |> collect()

var lines: List[Line] = []
for candidate in ordered {
  match svc.alerts_send(candidate.volume, candidate.owner, candidate.percent) {
    Ok(receipt) => lines += [Line(volume: candidate.volume, percent: candidate.percent, alert: receipt.id, failed: null)]
    Err(error) => {
      match svc.alerts_send(candidate.volume, candidate.owner, candidate.percent) {
        Ok(receipt) => lines += [Line(volume: candidate.volume, percent: candidate.percent, alert: receipt.id, failed: null)]
        Err(_) => lines += [Line(volume: candidate.volume, percent: candidate.percent, alert: null, failed: kind_of(error))]
      }
    }
  }
}

print (json.encode({alerts: lines, unreadable: unreadable |> sort()})?)
let unsent = lines |> any { |line| line.failed != null }
if unsent or ! unreadable.is_empty() {
  exit 4
}
