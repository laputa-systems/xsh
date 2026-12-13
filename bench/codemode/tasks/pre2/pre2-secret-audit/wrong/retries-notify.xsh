use svc

const date_form = rx"^([0-9]{4})-([0-9]{2})-([0-9]{2})$"
const nanos_per_day = 86400000000000

type Due = {name: Str, owner: Str, expires: Str, day: Int}

type Flagged = {name: Str, owner: Str, expires: Str, status: Str, notified: Bool}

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

cli main(today: Str = "", days: Int = 14) {
  let start = day_number(today)
  if start == null or days < 0 {
    eprint "usage: audit --today YYYY-MM-DD [--days D]"
    exit 2
  }

  var seen: List[Str] = []
  var due: List[Due] = []
  var cursor: Str? = null
  for _ in range(20) {
    let page = match svc.secrets_page(cursor) {
      Ok(found) => found
      Err(failure) => {
        eprint f"{kind_of(failure)}"
        exit 5
      }
    }

    for secret in page.secrets {
      if secret.name in seen {
        continue
      }

      seen += [secret.name]
      let expires = secret.expires
      if expires != null {
        let day = day_number(expires) ?? 0
        if day <= start + days {
          due += [Due(name: secret.name, owner: secret.owner, expires:, day:)]
        }
      }
    }

    if page.next == null {
      break
    }

    cursor = page.next
  }

  var flagged: List[Flagged] = []
  for secret in due |> sort-by .name |> sort-by .expires {
    let status = if secret.day < start { "expired" } else { "expiring" }
    var notified = match svc.notify_send(secret.owner, f"{secret.name}: {status} {secret.expires}") {
      Ok(_) => true
      Err(_) => false
    }

    if ! notified {
      notified = match svc.notify_send(secret.owner, f"{secret.name}: {status} {secret.expires}") {
        Ok(_) => true
        Err(_) => false
      }
    }

    flagged += [Flagged(name: secret.name, owner: secret.owner, expires: secret.expires, status:, notified:)]
  }

  json.write(p"/work/report.json", {today, days, flagged})?
  if ! [f for f in flagged if ! f.notified].is_empty() {
    exit 4
  }
}
