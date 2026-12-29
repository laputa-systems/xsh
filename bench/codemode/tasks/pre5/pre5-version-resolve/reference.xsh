type InvalidLine = {file: Str, line: Int}
type Bounds = {low: Int, high: Int}
type Pick = {code: Int, text: Str}
type Resolution = {name: Str, version: Str?}

pure valid_name(name: Str) -> Bool {
  let first = name.byte_at(0) ?? -1
  if first < 97 or first > 122 {
    return false
  }
  for i in range(name.byte_len()) {
    let b = name.byte_at(i) ?? -1
    if b != 45 and (b < 48 or b > 57) and (b < 97 or b > 122) {
      return false
    }
  }
  true
}

pure row_fields(line: Str) -> List[Str] {
  let fields = line.split("\t")
  if fields.len() != 2 {
    return []
  }
  if !valid_name(fields[0]) {
    return []
  }
  fields
}

pure version_code(text: Str) -> Int {
  let parts = text.split(".")
  if parts.len() != 3 {
    return -1
  }
  var code = 0
  for part in parts {
    let n = part.byte_len()
    if n == 0 or n > 3 or (n > 1 and part.starts_with("0")) {
      return -1
    }
    var component = 0
    for i in range(n) {
      let b = part.byte_at(i) ?? -1
      if b < 48 or b > 57 {
        return -1
      }
      component = component * 10 + b - 48
    }
    code = code * 1000 + component
  }
  code
}

pure constraint_bounds(text: Str) -> Bounds {
  let invalid = Bounds(low: -1, high: -1)
  if text == "" {
    return invalid
  }
  var low = 0
  var high = 1000000000
  for term in text.split(",") {
    let at_least = term.starts_with(">=")
    let equal = term.starts_with("=")
    let below = term.starts_with("<")
    if !at_least and !equal and !below {
      return invalid
    }
    let prefix_len = if at_least { 2 } else { 1 }
    let code = version_code(term[prefix_len..])
    if code < 0 {
      return invalid
    }
    if !below and code > low {
      low = code
    }
    if !at_least {
      let limit = if equal { code + 1 } else { code }
      if limit < high {
        high = limit
      }
    }
  }
  Bounds(low: low, high: high)
}

if args.len() != 0 {
  eprint "expected no arguments"
  exit 2
}

var wanted: Map[Bounds] = {}
var req_errors: List[InvalidLine] = []
let req_lines = p"/work/requirements.tsv".read_text()?.split("\n")
for i in range(req_lines.len()) {
  let line = req_lines[i]
  continue if line == ""
  let fields = row_fields(line)
  if fields.len() != 0 {
    let bounds = constraint_bounds(fields[1])
    if bounds.low >= 0 {
      let name = fields[0]
      let prev = wanted.get(name) ?? Bounds(low: 0, high: 1000000000)
      let low = if bounds.low > prev.low { bounds.low } else { prev.low }
      let high = if bounds.high < prev.high { bounds.high } else { prev.high }
      wanted[name] = Bounds(low: low, high: high)
      continue
    }
  }
  req_errors += [InvalidLine(file: "requirements.tsv", line: i + 1)]
}

var best: Map[Pick] = {}
var catalog_errors: List[InvalidLine] = []
let no_pick = Pick(code: -1, text: "")
let catalog_lines = p"/work/catalog.tsv".read_text()?.split("\n")
for i in range(catalog_lines.len()) {
  let line = catalog_lines[i]
  continue if line == ""
  let fields = row_fields(line)
  if fields.len() != 0 {
    let text = fields[1]
    let code = version_code(text)
    if code >= 0 {
      let name = fields[0]
      let bounds = wanted.get(name) ?? Bounds(low: 0, high: 0)
      if code >= bounds.low and code < bounds.high {
        let prev = best.get(name) ?? no_pick
        if code > prev.code {
          best[name] = Pick(code: code, text: text)
        }
      }
      continue
    }
  }
  catalog_errors += [InvalidLine(file: "catalog.tsv", line: i + 1)]
}

let invalid = catalog_errors + req_errors
if invalid.len() != 0 {
  print (json.encode({invalid: invalid})?)
  exit 4
}

var results: List[Resolution] = []
var conflict = false
let names = wanted.keys() |> sort()
for name in names {
  let pick = best.get(name) ?? no_pick
  var version: Str? = null
  if pick.code < 0 {
    conflict = true
  } else {
    version = pick.text
  }
  results += [Resolution(name: name, version: version)]
}
print (json.encode({results: results})?)
exit 5 if conflict
exit 0
