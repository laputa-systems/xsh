const assignment = rx"^[A-Za-z_][A-Za-z0-9_]*="
const digits = rx"^[0-9]+$"
const item_syntax = rx"^(\*|[0-9]+|[A-Za-z]+|([0-9]+|[A-Za-z]+)-([0-9]+|[A-Za-z]+))(/[0-9]+)?$"

pure trim_spaces_tabs(s: Str) -> Str {
  var start = 0
  var end = 0
  var found = false
  for i in range(s.count_chars()) {
    let ch = s[i..i + 1]
    if ch != " " and ch != "\t" {
      if !found {
        start = i
        found = true
      }
      end = i + 1
    }
  }
  if found {
    s[start..end]
  } else {
    ""
  }
}

pure split_fields(s: Str) -> List[Str] {
  var result: List[Str] = []
  var current = ""
  for i in range(s.count_chars()) {
    let ch = s[i..i + 1]
    if ch == " " or ch == "\t" {
      if current != "" {
        result += [current]
        current = ""
      }
    } else {
      current += ch
    }
  }
  if current != "" {
    result += [current]
  }
  result
}

pure value_of(token: Str, field_index: Int) -> Int {
  if digits.matches(token) {
    token.parse_int() ?? -1
  } else if field_index == 3 {
    let month_names: Map[Int] = {
      "jan": 1, "feb": 2, "mar": 3, "apr": 4,
      "may": 5, "jun": 6, "jul": 7, "aug": 8,
      "sep": 9, "oct": 10, "nov": 11, "dec": 12
    }
    month_names.get(token.lower()) ?? -1
  } else if field_index == 4 {
    let day_names: Map[Int] = {
      "sun": 0, "mon": 1, "tue": 2, "wed": 3,
      "thu": 4, "fri": 5, "sat": 6
    }
    day_names.get(token.lower()) ?? -1
  } else {
    -1
  }
}

pure field_ok(text: Str, field_index: Int) -> Bool {
  let limits = [59, 23, 31, 12, 7]
  let minimums = [0, 0, 1, 1, 0]
  let limit = limits[field_index]
  let minimum = minimums[field_index]
  let items = text.split(",")
  var ok = true

  for item in items {
    if !item_syntax.matches(item) {
      ok = false
    } else {
      let slash_parts = item.split("/")
      let base = slash_parts[0]
      var step_ok = true
      if slash_parts.len() == 2 {
        let step_text = slash_parts[1]
        if !digits.matches(step_text) {
          step_ok = false
        } else {
          let step = step_text.parse_int() ?? -1
          if step < 1 or step > limit {
            step_ok = false
          }
        }
      }

      var base_ok = false
      if base == "*" {
        base_ok = true
      } else {
        let range_parts = base.split("-")
        if range_parts.len() == 1 {
          let value = value_of(range_parts[0], field_index)
          base_ok = slash_parts.len() == 1 and value >= minimum and value <= limit
        } else if range_parts.len() == 2 {
          let first = value_of(range_parts[0], field_index)
          let last = value_of(range_parts[1], field_index)
          base_ok = first >= minimum and first <= limit and last >= minimum and last <= limit and first <= last
        }
      }

      if !step_ok or !base_ok {
        ok = false
      }
    }
  }
  ok
}

let text = p"/work/crontab".read_text()?
let lines = text.split("\n")
let macros = ["@reboot", "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly"]
let reasons = ["bad minute", "bad hour", "bad day-of-month", "bad month", "bad day-of-week"]
var invalid = 0
var valid = 0

for line_index in range(lines.len()) {
  let trimmed = trim_spaces_tabs(lines[line_index])
  if trimmed == "" or trimmed.starts_with("#") or assignment.matches(trimmed) {
    continue
  }

  let fields = split_fields(trimmed)
  var reason = ""

  if fields[0].starts_with("@") {
    if fields[0] not in macros {
      reason = "unknown macro"
    } else if fields.len() < 2 {
      reason = "too few fields"
    }
  } else if fields.len() < 6 {
    reason = "too few fields"
  } else {
    for field_index in range(5) {
      if reason == "" and !field_ok(fields[field_index], field_index) {
        reason = reasons[field_index]
      }
    }
  }

  if reason != "" {
    invalid += 1
    print f"{line_index + 1}: {reason}"
  } else {
    valid += 1
  }
}

print f"invalid={invalid} valid={valid}"
exit 4 when invalid > 0
