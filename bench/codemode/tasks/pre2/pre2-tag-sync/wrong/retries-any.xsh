use svc

type Change = {op: Str, repo: Str, label: Str}

type Failure = {repo: Str, op: Str, label: Str, kind: Str}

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

let loaded = try { json.read(p"/work/labels.json")?.require(Map[List[Str]])? }
let wanted = match loaded {
  Ok(found) => found
  Err(_) => {
    eprint "labels.json must be an object whose values are arrays of strings"
    exit 2
  }
}

var listed: Map[Bool] = {}
var current: Map[List[Str]] = {}
var after: Str? = null
for _ in range(20) {
  let page = match svc.repos_page(after) {
    Ok(found) => found
    Err(failure) => {
      eprint f"{kind_of(failure)}"
      exit 5
    }
  }

  for repo in page.repos {
    listed = listed.set(repo.name, repo.archived)
    current = current.set(repo.name, repo.labels)
  }

  if ! page.more {
    break
  }

  after = page.repos[page.repos.len() - 1].name
}

var removes: List[Change] = []
var adds: List[Change] = []
var archived: List[Str] = []
var missing: List[Str] = []

for repo in wanted.keys() |> sort() {
  if repo not in listed.keys() {
    missing += [repo]
  } else if listed.get(repo)? {
    archived += [repo]
  } else {
    let have = current.get(repo)?
    let want = wanted.get(repo)?
    for label in have |> sort() {
      if label not in want {
        removes += [Change(op: "remove", repo:, label:)]
      }
    }

    var seen: List[Str] = []
    for label in want |> sort() {
      if label not in have and label not in seen {
        seen += [label]
        adds += [Change(op: "add", repo:, label:)]
      }
    }
  }
}

var removed = 0
var added = 0
var retried = 0
var failed: List[Failure] = []

for change in removes + adds {
  var calls = 0
  let outcome = retry [0ms] on (svc.ServiceError.RateLimited {..} | svc.ServiceError.Timeout {..} | svc.ServiceError.Unavailable {..} | svc.ServiceError.Conflict {..} | svc.ServiceError.PermissionDenied {..}) {
    calls += 1
    if change.op == "remove" {
      svc.labels_remove(change.repo, change.label)?
    } else {
      svc.labels_add(change.repo, change.label)?
    }
  }

  retried += calls - 1
  match outcome {
    Ok(_) => {
      if change.op == "remove" {
        removed += 1
      } else {
        added += 1
      }
    }
    Err(failure) => {
      failed += [Failure(repo: change.repo, op: change.op, label: change.label, kind: kind_of(failure))]
    }
  }
}

print (json.encode({removed, added, retried, archived, missing, failed})?)
if ! failed.is_empty() {
  exit 4
}
