use svc

type ResultRow = {finding: Str, action: Str, kind: Str?}

if args.len() != 1 {
  eprint "expected exactly one argument: PROJECT"
  exit 2
}
let project = args[0]

let checked = try {
  json.read(p"/work/report.json")?.require(List[Str])?
}
if checked is Err(_) {
  eprint "invalid report: expected a JSON array of strings"
  exit 4
}
let report = checked?
let issues = svc.issues_list(project)?

var reported: Map[Bool] = {}
for finding in report {
  reported[finding] = true
}

var ids: Map[Str] = {}
var keys = reported.keys()
for issue in issues {
  ids[issue.finding] = issue.id
  if !(reported.get(issue.finding) ?? false) {
    keys += [issue.finding]
  }
}

let ordered = keys |> sort()
var results: List[ResultRow] = []
var failed = false

for finding in ordered {
  let present = reported.get(finding) ?? false
  let listed = ids.get(finding)
  let action = if listed is Err(_) {
    "open"
  } else {
    if present { "comment" } else { "close" }
  }

  let outcome = try {
    if action == "open" {
      svc.issues_open(project, finding)?
    } else {
      let id = listed?
      if action == "comment" {
        svc.issues_comment(id, "Still present in the latest scan.")?
      } else {
        svc.issues_close(id)?
      }
    }
  }

  let error_name = match outcome {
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

  var kind: Str? = null
  if error_name != "" {
    kind = error_name
    failed = true
  }
  results += [ResultRow(finding: finding, action: action, kind: kind)]
}

print (json.encode({results: results})?)
exit 5 if failed
exit 0
