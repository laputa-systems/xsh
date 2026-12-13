type Parsed = {settings: Map[Str], bad_line: Int, message: Str}
type Diff = {key: Str, line: Str}

const trim_pattern = rx"^[ \t]*(.*?)[ \t]*$"
const skip_pattern = rx"^[ \t]*(#.*)?$"
const export_pattern = rx"^[ \t]*export[ \t]+(.*)$"
const key_pattern = rx"^[A-Za-z0-9_.-]+$"
const double_quote_pattern = rx"^\"(.*)\"$"
const single_quote_pattern = rx"^'(.*)'$"

pure trim_ascii(text: Str) -> Str {
  trim_pattern.captures(text)[1]
}

pure parse(text: Str) -> Parsed {
  var settings: Map[Str] = {}
  let lines = text.split("\n")

  for i in range(lines.len()) {
    let original = lines[i]
    if skip_pattern.matches(original) {
      continue
    }

    var line = original
    let exported = export_pattern.captures(line)
    if exported.len() > 0 {
      line = exported[1]
    }

    let parts = line.split("=", maxsplit: 1)
    if parts.len() != 2 {
      return Parsed(settings: settings, bad_line: i + 1, message: "malformed setting")
    }

    let key = trim_ascii(parts[0])
    if !key_pattern.matches(key) {
      return Parsed(settings: settings, bad_line: i + 1, message: "invalid key")
    }
    if key in settings {
      return Parsed(settings: settings, bad_line: i + 1, message: "duplicate key")
    }

    let value = trim_ascii(parts[1])
    var setting_value = value
    if value.starts_with("\"") {
      let quoted = double_quote_pattern.captures(value)
      if quoted.len() == 0 {
        return Parsed(settings: settings, bad_line: i + 1, message: "malformed quoted value")
      }
      setting_value = quoted[1]
    } else if value.starts_with("'") {
      let quoted = single_quote_pattern.captures(value)
      if quoted.len() == 0 {
        return Parsed(settings: settings, bad_line: i + 1, message: "malformed quoted value")
      }
      setting_value = quoted[1]
    }

    settings[key] = setting_value
  }

  Parsed(settings: settings, bad_line: 0, message: "")
}

let old_text = p"/work/old.env".read_text()?
let new_text = p"/work/new.env".read_text()?
let old_parsed = parse(old_text)
let new_parsed = parse(new_text)

if old_parsed.bad_line > 0 {
  eprint f"old.env:{old_parsed.bad_line}: {old_parsed.message}"
  exit 2
}
if new_parsed.bad_line > 0 {
  eprint f"new.env:{new_parsed.bad_line}: {new_parsed.message}"
  exit 2
}

var diffs: List[Diff] = []
var added = 0
var removed = 0
var changed = 0

for key in old_parsed.settings.keys() {
  if key in new_parsed.settings {
    if old_parsed.settings.get(key)? != new_parsed.settings.get(key)? {
      diffs += [Diff(key: key, line: f"~{key}")]
      changed += 1
    }
  } else {
    diffs += [Diff(key: key, line: f"-{key}")]
    removed += 1
  }
}

for key in new_parsed.settings.keys() {
  if key not in old_parsed.settings {
    diffs += [Diff(key: key, line: f"+{key}")]
    added += 1
  }
}

for difference in diffs |> sort-by .key {
  print (difference.line)
}

print f"added={added} removed={removed} changed={changed}"

if added + removed + changed > 0 {
  exit 4
}
