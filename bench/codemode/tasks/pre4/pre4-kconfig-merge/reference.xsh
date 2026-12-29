type Change = {key: Str, before: Str, after: Str}

type Assignment = {key: Str, value: Str}

const name_rx = rx"^[A-Z][A-Z0-9_]*$"

pure parse_line(line: Str) -> Assignment? {
  if line.is_empty() {
    return null
  }

  if line.starts_with("#") {
    let words = line.split(" ")
    if words.len() == 5 and words[0] == "#" and words[2] == "is" and words[3] == "not" and words[4] == "set" {
      if name_rx.matches(words[1]) {
        return Assignment(key: words[1], value: "n")
      }
    }
    return null
  }

  let sides = line.split("=", 1)
  if sides.len() == 2 and name_rx.matches(sides[0]) {
    return Assignment(key: sides[0], value: sides[1])
  }
  null
}

if args.is_empty() {
  eprint "usage: kconfig-merge FRAGMENT..."
  exit 2
}

var current: Map[Str] = {}
var overrides: List[Change] = []
for path in args {
  let text = match fp"{path}".read_text() {
    Ok(found) => found
    Err(_) => {
      eprint f"cannot read {path}"
      exit 2
    }
  }
  for raw in text.split("\n") {
    let assignment = parse_line(raw.trim())
    if assignment != null {
      let key = assignment.key
      let value = assignment.value
      match current.get(key) {
        Ok(before) => {
          overrides += [Change(key: key, before: before, after: value)]
        }
        Err(_) => {}
      }
      current = current.set(key, value)
    }
  }
}

let req_text = match p"/work/requested.txt".read_text() {
  Ok(found) => found
  Err(_) => {
    eprint "cannot read /work/requested.txt"
    exit 2
  }
}
var missing: List[Str] = []
for raw in req_text.split("\n") {
  let name = raw.trim()
  if name.is_empty() or name in missing {
    continue
  }
  if name not in current {
    missing += [name]
  }
}

print (json.encode({config: current, overridden: overrides, missing: missing})?)
