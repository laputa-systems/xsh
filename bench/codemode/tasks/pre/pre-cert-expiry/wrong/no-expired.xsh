use svc

const date_form = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})$"
const nanos_per_day = 86400000000000

type Expiring = {host: Str, expires: Str, days_left: Int}

type Broken = {host: Str, kind: Str}

proc day_number(text: Str) -> Int? {
  if ! date_form.matches(text) {
    return null
  }

  let parts = date_form.captures(text)
  match time.from_calendar(parts[1] as Int, parts[2] as Int, parts[3] as Int, utc: true) {
    Ok(epoch_ns) => epoch_ns / nanos_per_day
    Err(_) => null
  }
}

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

cli main(today: Str, days: Int = 30) {
  let start = day_number(today)
  if start == null or days < 0 {
    eprint "usage: cert-expiry [--days N] TODAY, with TODAY as YYYY-MM-DD and N at least 0"
    exit 2
  }

  var hosts: List[Str] = []
  for raw in p"/work/hosts.txt".read_text()?.lines() {
    let host = raw.trim()
    if host != "" and ! host.starts_with("#") and host not in hosts {
      hosts += [host]
    }
  }

  var expiring: List[Expiring] = []
  var unknown: List[Str] = []
  var errors: List[Broken] = []
  for host in hosts {
    let answer = retry [10ms, 10ms] on (svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.RateLimited {..}) {
      svc.certs_info(host)?
    }

    match answer {
      Ok(cert) => {
        let left = (day_number(cert.not_after.byte_slice(0, 10)) ?? 0) - start
        if left >= 0 and left <= days {
          expiring += [Expiring(host:, expires: cert.not_after, days_left: left)]
        }
      }
      Err(svc.ServiceError.NotFound {..}) => unknown += [host]
      Err(error) => errors += [Broken(host:, kind: kind_of(error))]
    }
  }

  let report = {
    expiring: expiring |> sort-by .host |> sort-by .expires,
    unknown: unknown |> sort(),
    errors: errors |> sort-by .host,
  }
  print (json.encode(report)?)
}
