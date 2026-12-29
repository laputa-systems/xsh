use svc

type Rule = {source: Str, action: Str, priority: Int}
type Change = {key: Str, op: Str, source: Str, action: Str, priority: Int, restrictive: Bool}
type Completed = {op: Str, source: Str, action: Str}
type Failure = {op: Str, source: Str, action: Str, kind: Str}

pure rule_key(source: Str, action: Str) -> Str {
  f"{source} {action}"
}

if args.len() == 0 {
  eprint "missing rule file path"
  exit 2
}

let file = fp"{args[0]}"
var desired: Map[Rule] = {}
for line in file.lines()? {
  let fields = line.fields()
  if fields.len() != 3 {
    eprint "malformed rule: expected three fields"
    exit 4
  }

  let source = fields[0]
  let action = fields[1]
  let key = rule_key(source, action)
  if desired.get(key) is Ok(_) {
    eprint f"duplicate rule: {source} {action}"
    exit 4
  }
  desired[key] = Rule(source: source, action: action, priority: fields[2] as Int)
}

let chain = "ingress"
let existing = svc.rules_list(chain)?
var current: Map[Int] = {}
var changes: List[Change] = []

for rule in existing {
  let key = rule_key(rule.source, rule.action)
  current[key] = rule.priority
  if desired.get(key) is Err(_) {
    changes += [Change(key: key, op: "delete", source: rule.source, action: rule.action, priority: rule.priority, restrictive: rule.action == "allow")]
  }
}

for {key, value} in desired {
  let prior = current.get(key)
  if prior is Err(_) {
    changes += [Change(key: key, op: "create", source: value.source, action: value.action, priority: value.priority, restrictive: value.action == "deny")]
  } else {
    let old_priority = prior?
    if old_priority != value.priority {
      let restrictive = if value.action == "deny" {
        value.priority < old_priority
      } else {
        value.priority > old_priority
      }
      changes += [Change(key: key, op: "update", source: value.source, action: value.action, priority: value.priority, restrictive: restrictive)]
    }
  }
}

let ordered = changes |> sort-by .key
var completed: List[Completed] = []

for restrictive in [true, false] {
  for change in ordered {
    continue if change.restrictive != restrictive

    let outcome = try {
      if change.op == "create" {
        let created = svc.rules_create(chain, change.source, change.action, change.priority)?
      } else if change.op == "update" {
        let updated = svc.rules_update(chain, change.source, change.action, change.priority)?
      } else {
        let deleted = svc.rules_delete(chain, change.source, change.action)?
      }
      ()
    }

    let kind = match outcome {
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
    if kind != "" {
      let failure = Failure(op: change.op, source: change.source, action: change.action, kind: kind)
      print (json.encode({completed, failure})?)
      exit 5
    }

    completed += [Completed(op: change.op, source: change.source, action: change.action)]
  }
}

let failure: Failure? = null
print (json.encode({completed, failure})?)
exit 0
