const digits = rx"^[0-9]+$"
const assignment = rx"^[A-Za-z_][A-Za-z0-9_]*="

pure trim_spaces_tabs(s: Str) -> Str {
  let n = s.count_chars()
  var start = n
  var end = 0
  for i in range(n) {
    let c = s[i..i + 1]
    if c != " " and c != "\t" {
      if start == n {
        start = i
      }
      end = i + 1
    }
  }
  if start == n {
    ""
  } else {
    s[start..end]
  }
}

pure fields_spaces_tabs(s: Str) -> List[Str] {
  var fields: List[Str] = []
  var current = ""
  for i in range(s.count_chars()) {
    let c = s[i..i + 1]
    if c == " " or c == "\t" {
      if current != "" {
        fields += [current]
        current = ""
      }
    } else {
      current += c
    }
  }
  if current != "" {
    fields += [current]
  }
  fields
}

pure field_limit(field: Int) -> Int {
  if field == 0 {
    59
  } else if field == 1 {
    23
  } else if field == 2 {
    31
  } else if field == 3 {
    12
  } else {
    7
  }
}

pure field_min(field: Int) -> Int {
  if field == 2 or field == 3 {
    1
  } else {
    0
  }
}

pure value_of(token: Str, field: Int) -> Int {
  if digits.matches(token) {
    match token.parse_int() {
      Ok(n) => n
      else => -1
    }
  } else if field == 3 {
    let name = token.lower()
    if name == "jan" { 1 }
    else if name == "feb" { 2 }
    else if name == "mar" { 3 }
    else if name == "apr" { 4 }
    else if name == "may" { 5 }
    else if name == "jun" { 6 }
    else if name == "jul" { 7 }
    else if name == "aug" { 8 }
    else if name == "sep" { 9 }
    else if name == "oct" { 10 }
    else if name == "nov" { 11 }
    else if name == "dec" { 12 }
    else { -1 }
  } else if field == 4 {
    let name = token.lower()
    if name == "sun" { 0 }
    else if name == "mon" { 1 }
    else if name == "tue" { 2 }
    else if name == "wed" { 3 }
    else if name == "thu" { 4 }
    else if name == "fri" { 5 }
    else if name == "sat" { 6 }
    else { -1 }
  } else {
    -1
  }
}

pure valid_item(item: Str, field: Int) -> Bool {
  let parts = item.split("/", maxsplit: 1)
  if parts.len() > 2 or item == "" {
    false
  } else {
    let has_step = parts.len() == 2
    let base = parts[0]
    let limit = field_limit(field)
    var step_ok = true
    if has_step {
      let step_text = parts[1]
      if !digits.matches(step_text) {
        step_ok = false
      } else {
        let step = value_of(step_text, 0)
        if step < 1 or step > limit {
          step_ok = false
        }
      }
    }

    if !step_ok {
      false
    } else if base == "*" {
      true
    } else if "-" in base {
      let ends = base.split("-", maxsplit: 1)
      if ends.len() != 2 {
        false
      } else {
        let first = value_of(ends[0], field)
        let last = value_of(ends[1], field)
        first >= field_min(field) and first <= limit and
          last >= field_min(field) and last <= limit and first <= last
      }
    } else if has_step {
      false
    } else {
      let value = value_of(base, field)
      value >= field_min(field) and value <= limit
    }
  }
}

pure valid_field(text: Str, field: Int) -> Bool {
  let items = text.split(",")
  var valid = true
  for item in items {
    if !valid_item(item, field) {
      valid = false
    }
  }
  valid
}

let content = p"/work/crontab".read_text()?
let lines = content.split("\n")
var invalid_count = 0
var valid_count = 0

for i in range(lines.len()) {
  let line = trim_spaces_tabs(lines[i])
  if line != "" and !line.starts_with("#") and !assignment.matches(line) {
    let fields = fields_spaces_tabs(line)
    let first = fields[0]
    var reason = ""

    if first.starts_with("@") {
      if first not in ["@reboot", "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly"] {
        reason = "unknown macro"
      } else if fields.len() < 2 {
        reason = "too few fields"
      }
    } else if fields.len() < 6 {
      reason = "too few fields"
    } else {
      let reasons = ["bad minute", "bad hour", "bad day-of-month", "bad month", "bad day-of-week"]
      for field in range(5) {
        if reason == "" and !valid_field(fields[field], field) {
          reason = reasons[field]
        }
      }
    }

    if reason != "" {
      invalid_count += 1
      print f"{i + 1}: {reason}"
    } else {
      valid_count += 1
    }
  }
}

print f"invalid={invalid_count} valid={valid_count}"
exit 4 when invalid_count > 0
