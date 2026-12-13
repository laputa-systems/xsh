type Parsed = {values: Map[Str], bad_line: Int?}

const horizontal_trim = rx"^[ \t]*(.*?)[ \t]*$"
const export_prefix = rx"^export[ \t]+(.*)$"
const valid_key = rx"^[A-Za-z0-9_.-]+$"

pure htrim(text: Str) -> Str {
  horizontal_trim.captures(text)[1]
}

proc parse_file(file_path: Path) -> Parsed {
  var values: Map[Str] = {}
  var bad_line: Int? = null
  var line_number = 0

  for line in file_path.lines()? {
    line_number += 1
    let clean = htrim(line)

    if clean == "" or clean.starts_with("#") {
      continue
    }

    var setting = clean
    if export_prefix.matches(clean) {
      setting = export_prefix.captures(clean)[1]
    }

    let parts = setting.split("=", maxsplit: 1)
    var invalid = parts.len() != 2

    if !invalid {
      let key = htrim(parts[0])
      var value = htrim(parts[1])

      if !valid_key.matches(key) {
        invalid = true
      } else {
        let value_len = value.byte_len()
        if value_len > 0 {
          let first = value.byte_slice(offset: 0, length: 1)
          if first == "\"" or first == "'" {
            if value_len < 2 {
              invalid = true
            } else {
              let last = value.byte_slice(offset: value_len - 1, length: 1)
              if last != first {
                invalid = true
              } else {
                value = value.byte_slice(offset: 1, length: value_len - 2)
              }
            }
          }
        }

        if !invalid and key in values {
          invalid = true
        }
        if !invalid {
          values[key] = value
        }
      }
    }

    if invalid {
      bad_line = line_number
      break
    }
  }

  Parsed(values: values, bad_line: bad_line)
}

let old_file = parse_file(p"/work/old.env")?
if old_file.bad_line != null {
  eprint f"old.env:{old_file.bad_line}: malformed line"
  exit 2
}

let new_file = parse_file(p"/work/new.env")?
if new_file.bad_line != null {
  eprint f"new.env:{new_file.bad_line}: malformed line"
  exit 2
}

var keys: List[Str] = old_file.values.keys()
for key in new_file.values.keys() {
  if key not in keys {
    keys += [key]
  }
}

let sorted_keys = keys |> sort()
var added = 0
var removed = 0
var changed = 0

for key in sorted_keys {
  let in_old = key in old_file.values
  let in_new = key in new_file.values

  if !in_old {
    print f"+{key}"
    added += 1
  } else if !in_new {
    print f"-{key}"
    removed += 1
  } else if old_file.values[key] != new_file.values[key] {
    print f"~{key}"
    changed += 1
  }
}

print f"added={added} removed={removed} changed={changed}"
if added + removed + changed > 0 {
  exit 4
}
