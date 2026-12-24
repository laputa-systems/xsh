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
    if new > old {
      print f"upgrade {name} {old} -> {new}"
    }
  } else if in_installed {
    print f"vanished {name} {installed.get(name) ?? ""}"
  } else {
    print f"new {name} {available.get(name) ?? ""}"
  }
}
