use svc

type Lookup = {name: Str, license: Str?, failed: Bool}

type Violation = {name: Str, license: Str?}

var allowed: List[Str] = []
for raw in p"/work/allowed.txt".read_text()?.lines() {
  let line = raw.trim()
  if line != "" and ! line.starts_with("#") {
    allowed += [line]
  }
}

var names: List[Str] = []
for number in range(1, 21) {
  let page = svc.packages_page(number)?
  for name in page.names {
    if name not in names {
      names += [name]
    }
  }

  if ! page.more {
    break
  }
}

let lookups = names |> par-map(jobs: 4) { |name|
  match svc.licenses_get(name) {
    Ok(found) => Lookup(name:, license: found.license, failed: false)
    Err(_) => Lookup(name:, license: null, failed: true)
  }
}

var violations: List[Violation] = []
var unchecked: List[Str] = []
for lookup in lookups |> sort-by .name {
  if lookup.failed {
    violations += [Violation(name: lookup.name, license: null)]
  } else if lookup.license == null or lookup.license not in allowed {
    violations += [Violation(name: lookup.name, license: lookup.license)]
  }
}

print (json.encode({violations: violations, unchecked: unchecked})?)
if ! violations.is_empty() or ! unchecked.is_empty() {
  exit 4
}
