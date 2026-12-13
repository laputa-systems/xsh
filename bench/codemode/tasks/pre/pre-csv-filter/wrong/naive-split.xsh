type Test = {index: Int, op: Str, value: Str, number: Float?}

const argument_form = rx"^([^=!<>]*)(>=|<=|!=|>|<|=)(.*)$"
const decimal = rx"^-?[0-9]+(\.[0-9]+)?$"

pure number_of(text: Str) -> Float? {
  if decimal.matches(text) {
    return if let Ok(n) = text.parse_float() { n } else { null }
  }

  null
}

pure holds(check: Test, cell: Str) -> Bool {
  if check.op == "=" {
    return cell == check.value
  }

  if check.op == "!=" {
    return cell != check.value
  }

  let left = number_of(cell)
  let right = check.number
  if left == null or right == null {
    return false
  }

  match check.op {
    ">=" => left >= right
    "<=" => left <= right
    ">" => left > right
    else => left < right
  }
}

let table = [line.split(",") for line in p"/work/data.csv".read_text()?.lines()]
let header = table[0]

var tests: List[Test] = []
for argument in args {
  let parts = argument_form.captures(argument)
  if parts.len() != 4 {
    eprint f"usage: filter [COLUMN OP VALUE]...; cannot read {argument}"
    exit 2
  }

  var index = -1
  for i in range(header.len()) {
    if header[i] == parts[1] {
      index = i
    }
  }

  if index < 0 {
    eprint f"usage: no column named {parts[1]}"
    exit 2
  }

  let op = parts[2]
  let number = number_of(parts[3])
  if op not in ["=", "!="] and number == null {
    eprint f"usage: {argument} needs a number after {op}"
    exit 2
  }

  tests += [Test(index:, op:, value: parts[3], number:)]
}

var kept: List[List[Str]] = [header]
for row in table[1..] {
  if tests |> all { |t| t.index < row.len() and holds(t, row[t.index]) } {
    kept += [row]
  }
}

p"/work/out.csv".write_atomic([row.join(",") + "\n" for row in kept].join(""))?
print (kept.len() - 1)
