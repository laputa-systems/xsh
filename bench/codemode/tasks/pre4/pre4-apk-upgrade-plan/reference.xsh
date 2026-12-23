type Version = {parts: List[Int], revision: Int}

pure parse_version(text: Str) -> Version {
  let halves = text.split("-r", 1)
  var parts: List[Int] = []
  for part in halves[0].split(".") {
    parts += [part.parse_int() ?? 0]
  }

  let revision = if halves.len() == 2 { halves[1].parse_int() ?? 0 } else { 0 }
  Version(parts: parts, revision: revision)
}

pure compare_versions(left: Str, right: Str) -> Int {
  let a = parse_version(left)
  let b = parse_version(right)
  let count = if a.parts.len() > b.parts.len() { a.parts.len() } else { b.parts.len() }
  for i in range(count) {
    let x = if i < a.parts.len() { a.parts[i] } else { 0 }
    let y = if i < b.parts.len() { b.parts[i] } else { 0 }
    if x < y {
      return -1
    }
    if x > y {
      return 1
    }
  }

  if a.revision < b.revision {
    return -1
  }
  if a.revision > b.revision {
    return 1
  }
  0
}

proc load(name: Str) -> Result[Map[Str]] {
  var records: Map[Str] = {}
  for line in fp"/work/{name}".read_text()?.lines() {
    let text = line.trim()
    if text.is_empty() {
      continue
    }

    let fields = text.fields()
    records = records.set(fields[0], fields[1])
  }
  Ok(records)
}

let installed = load("installed")?
let available = load("available")?
var names: Map[Bool] = {}
for name in installed.keys() {
  names = names.set(name, true)
}
for name in available.keys() {
  names = names.set(name, true)
}

for name in names.keys() |> sort-by { |key| key } {
  let in_installed = name in installed.keys()
  let in_available = name in available.keys()
  if in_installed and in_available {
    let old = installed.get(name) ?? ""
    let new = available.get(name) ?? ""
    if compare_versions(new, old) > 0 {
      print f"upgrade {name} {old} -> {new}"
    }
  } else if in_installed {
    print f"vanished {name} {installed.get(name) ?? ""}"
  } else {
    print f"new {name} {available.get(name) ?? ""}"
  }
}
