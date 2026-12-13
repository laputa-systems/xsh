const assign_rx = rx"^[A-Za-z_][A-Za-z0-9_]*="
const digits_rx = rx"^[0-9]+$"
const macros = ["@reboot", "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly"]
const month_names = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
const day_names = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]

type Field = {label: Str, low: Int, high: Int, names: List[Str], base: Int}

const specs: List[Field] = [
  {label: "minute", low: 0, high: 59, names: [], base: 0},
  {label: "hour", low: 0, high: 23, names: [], base: 0},
  {label: "day-of-month", low: 1, high: 31, names: [], base: 0},
  {label: "month", low: 1, high: 12, names: month_names, base: 1},
  {label: "day-of-week", low: 0, high: 6, names: day_names, base: 0},
]

pure number_of(text: Str, spec: Field) -> Int? {
  var found: Int? = null
  if digits_rx.matches(text) {
    found = text.parse_int() ?? -1
  } else {
    for i in range(spec.names.len()) {
      if spec.names[i] == text.lower() {
        found = spec.base + i
      }
    }
  }

  if found == null or found < spec.low or found > spec.high {
    return null
  }

  found
}

pure item_ok(item: Str, spec: Field) -> Bool {
  let halves = item.split("/")
  if halves.len() > 2 {
    return false
  }

  let stepped = halves.len() == 2
  if stepped {
    let step = if digits_rx.matches(halves[1]) { halves[1].parse_int() ?? 0 } else { 0 }
    if step < 1 or step > spec.high {
      return false
    }
  }

  let body = halves[0]
  if body == "*" {
    return true
  }

  let ends = body.split("-")
  if ends.len() == 1 {
    return ! stepped and number_of(ends[0], spec) != null
  }

  if ends.len() == 2 {
    let first = number_of(ends[0], spec)
    let last = number_of(ends[1], spec)
    return first != null and last != null and first <= last
  }

  false
}

pure field_ok(field: Str, spec: Field) -> Bool {
  field.split(",") |> all { |item| item_ok(item, spec) }
}

pure reason_for(line: Str) -> Str {
  let words = line.fields()
  if words[0].starts_with("@") {
    if words[0] not in macros {
      return "unknown macro"
    }

    if words.len() < 2 {
      return "too few fields"
    }

    return ""
  }

  if words.len() < 6 {
    return "too few fields"
  }

  for i in range(5) {
    if ! field_ok(words[i], specs[i]) {
      return f"bad {specs[i].label}"
    }
  }

  ""
}

var number = 0
var invalid = 0
var valid = 0
for raw in p"/work/crontab".read_text()?.lines() {
  number += 1
  let line = raw.trim()
  if line.is_empty() or line.starts_with("#") or assign_rx.matches(line) {
    continue
  }

  let reason = reason_for(line)
  if reason.is_empty() {
    valid += 1
  } else {
    invalid += 1
    print f"{number}: {reason}"
  }
}

print f"invalid={invalid} valid={valid}"
if invalid > 0 {
  exit 4
}
