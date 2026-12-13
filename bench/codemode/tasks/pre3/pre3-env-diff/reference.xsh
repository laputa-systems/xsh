const key_rx = rx"^[A-Za-z0-9_.-]+$"
const export_rx = rx"^export[ \t]+(.*)$"

type Parsed = {kind: Str, key: Str, value: Str}

type Loaded = {values: Map[Str], bad: Int}

pure parse_line(raw: Str) -> Parsed {
  let skip = Parsed(kind: "skip", key: "", value: "")
  let bad = Parsed(kind: "bad", key: "", value: "")
  var text = raw.trim()
  if text.is_empty() or text.starts_with("#") {
    return skip
  }

  let exported = export_rx.captures(text)
  if exported.len() == 2 {
    text = exported[1]
  }

  let sides = text.split("=", 1)
  if sides.len() != 2 {
    return bad
  }

  let key = sides[0].trim()
  if ! key_rx.matches(key) {
    return bad
  }

  let value = sides[1].trim()
  if value.starts_with("\"") or value.starts_with("'") {
    let quote = value.byte_slice(0, 1)
    if value.byte_len() < 2 or ! value.ends_with(quote) {
      return bad
    }

    return Parsed(kind: "setting", key: key, value: value.byte_slice(1, value.byte_len() - 2))
  }

  Parsed(kind: "setting", key: key, value: value)
}

proc load(name: Str) -> Result[Loaded] {
  var values: Map[Str] = {}
  var number = 0
  for line in fp"/work/{name}".read_text()?.lines() {
    number += 1
    let parsed = parse_line(line)
    if parsed.kind == "skip" {
      continue
    }

    if parsed.kind == "bad" or parsed.key in values.keys() {
      return Ok(Loaded(values: values, bad: number))
    }

    values = values.set(parsed.key, parsed.value)
  }

  Ok(Loaded(values: values, bad: 0))
}

let before = load("old.env")?
if before.bad > 0 {
  eprint f"old.env:{before.bad}: malformed line"
  exit 2
}

let after = load("new.env")?
if after.bad > 0 {
  eprint f"new.env:{after.bad}: malformed line"
  exit 2
}

var known: Map[Bool] = {}
for key in before.values.keys() + after.values.keys() {
  known = known.set(key, true)
}

var added = 0
var removed = 0
var changed = 0
for key in known.keys() |> sort-by { |k| k } {
  let was = before.values.get(key) ?? ""
  let now = after.values.get(key) ?? ""
  if key not in before.values.keys() {
    print f"+{key}"
    added += 1
  } else if key not in after.values.keys() {
    print f"-{key}"
    removed += 1
  } else if was != now {
    print f"~{key}"
    changed += 1
  }
}

print f"added={added} removed={removed} changed={changed}"
if added + removed + changed > 0 {
  exit 4
}
