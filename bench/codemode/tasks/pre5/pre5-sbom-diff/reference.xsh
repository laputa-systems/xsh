type Package = {name: Str, version: Str}
type Change = {name: Str, from: Str, to: Str}

pure valid_version(version: Str) -> Bool {
  var need_digit = true
  for i in range(version.byte_len()) {
    let b = version.byte_at(i) ?? -1
    if b >= 48 and b <= 57 {
      need_digit = false
    } else if b == 46 and !need_digit {
      need_digit = true
    } else {
      return false
    }
  }
  !need_digit
}

pure significant_start(component: Str) -> Int {
  var start = 0
  for i in range(component.byte_len()) {
    let b = component.byte_at(i) ?? -1
    break when b != 48
    start += 1
  }
  start
}

pure compare_component(a: Str, b: Str) -> Int {
  let a_start = significant_start(a)
  let b_start = significant_start(b)
  let a_len = a.byte_len() - a_start
  let b_len = b.byte_len() - b_start
  return -1 if a_len < b_len
  return 1 if a_len > b_len
  for i in range(a_len) {
    let a_digit = a.byte_at(a_start + i) ?? -1
    let b_digit = b.byte_at(b_start + i) ?? -1
    return -1 if a_digit < b_digit
    return 1 if a_digit > b_digit
  }
  0
}

pure compare_versions(a: Str, b: Str) -> Int {
  let left = a.split(".")
  let right = b.split(".")
  let count = if left.len() > right.len() { left.len() } else { right.len() }
  for i in range(count) {
    let x = if i < left.len() { left[i] } else { "0" }
    let y = if i < right.len() { right[i] } else { "0" }
    let order = compare_component(x, y)
    return order if order != 0
  }
  0
}

if args.len() != 0 {
  eprint "This program takes no arguments."
  exit 2
}

let before_result = try {
  json.read(p"/work/before.json")?.require(List[List[Str]])?
}
let after_result = try {
  json.read(p"/work/after.json")?.require(List[List[Str]])?
}
if before_result is Err(_) {
  eprint "Invalid before inventory."
  exit 4
}
if after_result is Err(_) {
  eprint "Invalid after inventory."
  exit 4
}

let before_rows = before_result?
let after_rows = after_result?
var before: Map[Str] = {}
var after: Map[Str] = {}

for row in before_rows {
  let name = row[0]
  let version = row[1]
  if !valid_version(version) {
    eprint "Invalid version in before inventory."
    exit 4
  }
  before[name] = version
}

for row in after_rows {
  let name = row[0]
  let version = row[1]
  if !valid_version(version) {
    eprint "Invalid version in after inventory."
    exit 4
  }
  let prior = after.get(name) ?? ""
  if prior != "" {
    eprint "Repeated name in after inventory."
    exit 4
  }
  after[name] = version
}

var added: List[Package] = []
var removed: List[Package] = []
var upgraded: List[Change] = []
var downgraded: List[Change] = []

for {key, value} in after {
  let old_version = before.get(key) ?? ""
  if old_version == "" {
    added += [Package(name: key, version: value)]
  } else {
    let order = compare_versions(value, old_version)
    if order > 0 {
      upgraded += [Change(name: key, from: old_version, to: value)]
    } else if order < 0 {
      downgraded += [Change(name: key, from: old_version, to: value)]
    }
  }
}

for {key, value} in before {
  let new_version = after.get(key) ?? ""
  if new_version == "" {
    removed += [Package(name: key, version: value)]
  }
}

let sorted_added = added |> sort-by .name
let sorted_removed = removed |> sort-by .name
let sorted_upgraded = upgraded |> sort-by .name
let sorted_downgraded = downgraded |> sort-by .name
let report = {added: sorted_added, removed: sorted_removed, upgraded: sorted_upgraded, downgraded: sorted_downgraded}
print (json.encode(report)?)
