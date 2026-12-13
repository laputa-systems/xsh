use svc

type Row = {url: Str, status: Str, calls: Int, kind: Str?}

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

proc purge(url: Str) -> Result[Row] {
  var calls = 0
  while true {
    calls += 1
    match svc.cache_purge(url) {
      Ok(_) => {
        return Ok(Row(url: url, status: "purged", calls: calls, kind: null))
      }
      Err(error) => {
        let kind = kind_of(error)
        if kind == "NotFound" {
          return Ok(Row(url: url, status: "absent", calls: calls, kind: null))
        }

        if kind != "RateLimited" or calls == 3 {
          return Ok(Row(url: url, status: "failed", calls: calls, kind: kind))
        }
      }
    }

    time.sleep(100ms)?
  }

  Ok(Row(url: url, status: "failed", calls: calls, kind: null))
}

var urls: List[Str] = []
for line in p"/work/urls.txt".lines()? {
  let url = line.trim()
  if ! url.is_empty() and ! url.starts_with("#") and url not in urls {
    urls += [url]
  }
}

let rows = urls |> par-map(jobs: 3) { |url| purge(url)? }
for row in rows {
  print (json.encode(row)?)
}

exit 4 unless rows |> all { .status != "failed" }
