type Line = {kind: Str, name: Str, value: Str, text: Str}

type Problem = {file: Str, number: Int}

type Edit = {lines: List[Line], change: Str}

pure classify(text: Str) -> Line {
  let t = text.trim()
  if t.is_empty() {
    return Line(kind: "blank", name: "", value: "", text: text)
  }

  if t.starts_with("#") or t.starts_with(";") {
    return Line(kind: "comment", name: "", value: "", text: text)
  }

  if t.starts_with("[") and t.ends_with("]") {
    let inner = t.byte_slice(1, t.byte_len() - 2).trim()
    if ! inner.is_empty() and "[" not in inner and "]" not in inner {
      return Line(kind: "header", name: inner, value: "", text: text)
    }

    return Line(kind: "bad", name: "", value: "", text: text)
  }

  let sides = text.split("=", 1)
  if sides.len() == 2 {
    let key = sides[0].trim()
    if ! key.is_empty() and ! key.starts_with("[") {
      return Line(kind: "setting", name: key, value: sides[1].trim(), text: text)
    }
  }

  Line(kind: "bad", name: "", value: "", text: text)
}

pure parse(text: Str) -> List[Line] {
  [classify(line) for line in text.lines()]
}

pure first_problem(lines: List[Line]) -> Int? {
  var sections: List[Str] = []
  var keys: List[Str] = []
  var current: Str? = null
  for i in range(lines.len()) {
    let line = lines[i]
    if line.kind == "bad" {
      return i + 1
    }

    if line.kind == "header" {
      if line.name in sections {
        return i + 1
      }

      sections += [line.name]
      keys = []
      current = line.name
    } else if line.kind == "setting" {
      if current == null or line.name in keys {
        return i + 1
      }

      keys += [line.name]
    }
  }

  null
}

pure render(key: Str, value: Str) -> Str {
  if value.is_empty() { f"{key} =" } else { f"{key} = {value}" }
}

pure has_section(lines: List[Line], name: Str) -> Bool {
  lines |> any { .kind == "header" and .name == name }
}

pure apply(lines: List[Line], section: Str, key: Str, value: Str) -> Edit {
  var start = 0
  for i in range(lines.len()) {
    if lines[i].kind == "header" and lines[i].name == section {
      start = i
    }
  }

  var end = lines.len()
  for i in range(lines.len()) {
    if i > start and lines[i].kind == "header" and end == lines.len() {
      end = i
    }
  }

  for i in range(lines.len()) {
    if i > start and i < end and lines[i].kind == "setting" and lines[i].name == key {
      if lines[i].value == value {
        return Edit(lines: lines, change: "same")
      }

      var out = lines
      out[i] = Line(kind: "setting", name: key, value: value, text: render(key, value))
      return Edit(lines: out, change: "updated")
    }
  }

  var last = start
  for i in range(lines.len()) {
    if i > start and i < end and lines[i].kind != "blank" {
      last = i
    }
  }

  let added = Line(kind: "setting", name: key, value: value, text: render(key, value))
  Edit(lines: lines[..last + 1] + [added] + lines[last + 1..], change: "added")
}

proc read_lines(file: Str) -> Result[List[Line]] {
  let lines = parse(fp"/work/{file}".read_text()?)
  let bad = first_problem(lines)
  if bad != null {
    eprint f"{file}:{bad}: malformed line"
    exit 2
  }

  Ok(lines)
}

let base = read_lines("base.ini")?
let override = parse(p"/work/override.ini".read_text()?)
let base_sections = [line.name for line in base if line.kind == "header"]

var merged = base
var updated = 0
var added = 0
var appended = 0
var current = ""
for line in override {
  if line.kind == "header" {
    current = line.name
    if ! has_section(merged, current) {
      if ! merged.is_empty() {
        merged += [Line(kind: "blank", name: "", value: "", text: "")]
      }

      merged += [Line(kind: "header", name: current, value: "", text: f"[{current}]")]
      appended += 1
    }
  } else if line.kind == "setting" {
    let edit = apply(merged, current, line.name, line.value)
    merged = edit.lines
    if edit.change == "updated" {
      updated += 1
    } else if edit.change == "added" and current in base_sections {
      added += 1
    }
  }
}

let text = [line.text + "\n" for line in merged].join("")
p"/work/merged.ini".write_atomic(text)
let late = first_problem(override)
if late != null {
  eprint f"override.ini:{late}: malformed line"
  exit 2
}

print f"updated={updated} added={added} sections={appended}"
