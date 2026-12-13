use svc

type Wanted = {name: Str, email: Str}

type Listed = {name: Str, enabled: Bool}

type Failure = {name: Str, action: Str, kind: Str}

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

let wanted = json.read(p"/work/users.json")?.require(List[Wanted])?

var listed: Map[Bool] = {}
var listed_emails: Map[Str] = {}
var cursor: Str? = null
for _ in range(20) {
  let page = svc.users_page(cursor)?
  for account in page.users {
    if account.name not in listed.keys() {
      listed = listed.set(account.name, account.enabled)
      listed_emails = listed_emails.set(account.name, account.email)
    }
  }

  if page.next == null {
    break
  }

  cursor = page.next
}

var created: List[Str] = []
var enabled: List[Str] = []
var disabled: List[Str] = []
var failed: List[Failure] = []
var touched = 0

for entry in wanted {
  if entry.name not in listed.keys() {
    match svc.users_create(entry.name, entry.email) {
      Ok(_) => created += [entry.name]
      Err(error) => failed += [Failure(name: entry.name, action: "create", kind: kind_of(error))]
    }
  } else if ! listed.get(entry.name)? {
    touched += 1
    match svc.users_enable(entry.name) {
      Ok(_) => enabled += [entry.name]
      Err(error) => failed += [Failure(name: entry.name, action: "enable", kind: kind_of(error))]
    }
  } else if entry.email != (listed_emails.get(entry.name) ?? entry.email) {
    touched += 1
    match svc.users_create(entry.name, entry.email) {
      Ok(_) => created += [entry.name]
      Err(error) => failed += [Failure(name: entry.name, action: "create", kind: kind_of(error))]
    }
  } else if false {
    touched += 1
    match svc.users_enable(entry.name) {
      Ok(_) => enabled += [entry.name]
      Err(error) => failed += [Failure(name: entry.name, action: "enable", kind: kind_of(error))]
    }
  }
}

let desired = [entry.name for entry in wanted]
for known in listed {
  if known.value and known.key not in desired {
    touched += 1
    match svc.users_disable(known.key) {
      Ok(_) => disabled += [known.key]
      Err(error) => failed += [Failure(name: known.key, action: "disable", kind: kind_of(error))]
    }
  }
}

let summary = {
  created: created |> sort(),
  enabled: enabled |> sort(),
  disabled: disabled |> sort(),
  failed: failed |> sort-by .name,
  unchanged: listed.len() - touched,
}
print (json.encode(summary)?)
if ! failed.is_empty() {
  exit 4
}
