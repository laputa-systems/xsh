use svc

type Merge = {keep: Str, removed: Str, moved: Int}

type Stop = {account: Str, kind: Str}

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

proc settle(keep: Str, duplicate: Str) -> Result[Merge] {
  let items = svc.items_list(duplicate)?
  if items.is_empty() {
    return Ok(Merge(keep: keep, removed: duplicate, moved: 0))
  }

  var moved = 0
  for item in items {
    let _ = svc.items_move(item.id, keep)?
    moved += 1
  }

  let _ = svc.accounts_delete(duplicate)?
  Ok(Merge(keep: keep, removed: duplicate, moved: moved))
}

let accounts = svc.accounts_list(args[0])?
var groups: Map[List[svc.Account]] = {}
for account in accounts {
  let key = account.email.trim().lower()
  groups[key] = (groups.get(key) ?? []) + [account]
}

var merged: List[Merge] = []
var stopped: Stop? = null
for key in groups.keys() |> sort-by { |k| k } {
  let members = groups.get(key) ?? [] |> sort-by { |a| a.created }
  for i in range(1, members.len()) {
    if stopped != null {
      break
    }

    match settle(members[0].id, members[i].id) {
      Ok(done) => merged += [done]
      Err(error) => {
        stopped = Stop(account: members[i].id, kind: kind_of(error))
      }
    }
  }
}

print (json.encode({merged: merged, stopped: stopped})?)
if stopped != null {
  exit 5
}
