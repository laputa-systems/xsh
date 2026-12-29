use svc

type Webhook = {name: Str, url: Str}
type Outcome = {name: Str, id: Str?, stage: Str?, kind: Str?}

if args.len() != 1 {
  eprint "usage: main.xsh FILE"
  exit 2
}

let filename = args[0]
let file = fp"{filename}"
let text = file.read_text()?
var rows: List[Webhook] = []

if !text.is_empty() {
  let records = text.split("\n")
  let count = if text.ends_with("\n") { records.len() - 1 } else { records.len() }
  for i in range(count) {
    let fields = records[i].split("\t")
    if fields.len() != 2 {
      eprint f"record {i + 1}: expected exactly one tab"
      exit 4
    }
    rows += [Webhook(name: fields[0], url: fields[1])]
  }
}

let ordered = rows |> sort-by .name
var results: List[Outcome] = []
var failed = false

for row in ordered {
  var attempt = svc.webhooks_create(row.name, row.url)
  var stage = "create"

  if attempt is Err(svc.ServiceError.Timeout {..}) {
    let lookup = svc.webhooks_lookup(row.name)
    if lookup is Err(svc.ServiceError.NotFound {..}) {
      attempt = svc.webhooks_create(row.name, row.url)
    } else {
      attempt = lookup
      stage = "lookup"
    }
  }

  match attempt {
    Ok(registration) => {
      results += [Outcome(name: row.name, id: registration.id, stage: null, kind: null)]
    }
    Err(_) => {
      let kind = match attempt {
        Err(svc.ServiceError.Timeout {..}) => "Timeout"
        Err(svc.ServiceError.Unavailable {..}) => "Unavailable"
        Err(svc.ServiceError.RateLimited {..}) => "RateLimited"
        Err(svc.ServiceError.NotFound {..}) => "NotFound"
        Err(svc.ServiceError.PermissionDenied {..}) => "PermissionDenied"
        Err(svc.ServiceError.Invalid {..}) => "Invalid"
        Err(svc.ServiceError.Conflict {..}) => "Conflict"
        else => "Failed"
      }
      results += [Outcome(name: row.name, id: null, stage: stage, kind: kind)]
      failed = true
    }
  }
}

print (json.encode({results})?)
exit 5 if failed
exit 0
