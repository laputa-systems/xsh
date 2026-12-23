use svc

type Stop = {id: Str, kind: Str}

proc day_number(date: Str) -> Result[Int] {
  let parts = date.split("-")
  let nanos = time.from_calendar(parts[0].parse_int()?, parts[1].parse_int()?, parts[2].parse_int()?, utc: true)?
  nanos / 86400000000000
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

if args.len() != 2 {
  eprint "usage: snapshot-prune VOLUME TODAY"
  exit 2
}

let volume = args[0]
let today = day_number(args[1])?
let listed = match svc.snapshots_list(volume) {
  Ok(found) => found
  Err(_) => {
    eprint "cannot list snapshots"
    exit 5
  }
}

let ordered = listed |> sort-by { |snap| snap.taken }
let newest_id = if ordered.is_empty() { "" } else { ordered[ordered.len() - 1].id }

var newest_on_date: Map[Str] = {}
for snap in ordered {
  newest_on_date = newest_on_date.set(snap.taken[..10], snap.id)
}

var deletable: List[svc.Snapshot] = []
for snap in ordered {
  let date = snap.taken[..10]
  let day = day_number(date)?
  let age = today - day
  let daily = age >= 0 and age <= 6
  let weekly = age >= 0 and age <= 34 and (day + 4) % 7 == 0
  let keeper = newest_on_date.get(date) ?? ""
  let day_newest = keeper == snap.id
  let retained = day_newest and (daily or weekly)
  let protected = retained or snap.held or snap.id == newest_id
  if ! protected {
    deletable += [snap]
  }
}

var deleted: List[Str] = []
var stopped: Stop? = null
for snap in deletable {
  if stopped != null {
    break
  }

  match svc.snapshots_delete(snap.id) {
    Ok(_) => {
      deleted += [snap.id]
    }
    Err(_) => {
      match svc.snapshots_delete(snap.id) {
        Ok(_) => {
          deleted += [snap.id]
        }
        Err(again) => {
          stopped = Stop(id: snap.id, kind: kind_of(again))
        }
      }
    }
  }
}

var kept: List[Str] = []
for snap in ordered {
  if snap.id not in deleted {
    kept += [snap.id]
  }
}

print (json.encode({deleted: deleted, kept: kept, stopped: stopped})?)
if stopped != null {
  exit 5
}
