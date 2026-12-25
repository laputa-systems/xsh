use svc

type CatalogRow = {database: Str, backup: Str, created: Int, complete: Bool}
type ReportRow = {database: Str, backup: Str?, outcome: Str, kind: Str?}

proc drill(database: Str, backup: Str) {
  let started = svc.restore_start(database, backup)
  let start_kind = match started {
    Ok(_) => ""
    Err(svc.ServiceError.Timeout {..}) => "Timeout"
    Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
    Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
    Err(svc.ServiceError.NotFound {..}) => "NotFound"
    Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
    Err(svc.ServiceError.Invalid {..}) => "Invalid"
    Err(svc.ServiceError.Conflict {..}) => "Conflict"
    Err(_) => "Failed"
  }
  if start_kind != "" {
    return ReportRow(database: database, backup: backup, outcome: "start-error", kind: start_kind)
  }

  let job = (started?).job
  for attempt in range(3) {
    let polled = svc.restore_poll(job)
    let poll_kind = match polled {
      Ok(_) => ""
      Err(svc.ServiceError.Timeout {..}) => "Timeout"
      Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
      Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
      Err(svc.ServiceError.NotFound {..}) => "NotFound"
      Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
      Err(svc.ServiceError.Invalid {..}) => "Invalid"
      Err(svc.ServiceError.Conflict {..}) => "Conflict"
      Err(_) => "Failed"
    }
    if poll_kind != "" {
      return ReportRow(database: database, backup: backup, outcome: "poll-error", kind: poll_kind)
    }
    let status = polled?
    if status.state == "passed" {
      return ReportRow(database: database, backup: backup, outcome: "passed", kind: null)
    }
  }

  ReportRow(database: database, backup: backup, outcome: "budget-exhausted", kind: null)
}

if args.len() != 0 {
  eprint "usage: this program takes no arguments"
  exit 2
}

let catalog_path = p"/work/catalog.json"
let checked = try {
  let raw = json.decode(catalog_path.read_text()?)?
  raw.require(List[CatalogRow])?
}
if checked is Err(_) {
  eprint "invalid backup catalog: expected valid JSON and boolean complete fields"
  exit 4
}
let catalog = checked?

var databases: Map[Bool] = {}
var best: Map[CatalogRow] = {}
for row in catalog {
  databases[row.database] = true
  continue if !row.complete
  let replace = match best.get(row.database) {
    Ok(previous) => row.created > previous.created or (row.created == previous.created and row.backup < previous.backup)
    Err(_) => true
  }
  if replace {
    best[row.database] = row
  }
}

var results: List[ReportRow] = []
var failed = false
for database in databases.keys() |> sort() {
  let result = match best.get(database) {
    Ok(row) => drill(database, row.backup)?
    Err(_) => ReportRow(database: database, backup: null, outcome: "no-backup", kind: null)
  }
  results += [result]
  if result.outcome != "passed" {
    failed = true
  }
}

let report_path = p"/work/restore-report.json"
report_path.write_atomic(json.encode({results})?)
exit 5 if failed
exit 0
