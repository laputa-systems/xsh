##! Reconciles a test runner's event stream with the cases it was asked to run,
##! and reads Cargo diagnostics, Cargo test discovery and trace files.
##!
##!     xsh dev/performance/cli/results.xsh -- --runner xsht --events FILE --cases-json FILE --child-status N [--outside-lane N]
##!     xsh dev/performance/cli/results.xsh -- --runner cargo --events FILE --discover-cargo
##!     xsh dev/performance/cli/results.xsh -- --runner cargo --events FILE --cargo-diagnostics
##!
##! This is the port of `dev/performance/results.py`. `cli_main` gives the old
##! command line's standard output, standard error and exit status. The
##! readers decode JSON as Python's `json.loads` did: a number written with a
##! fraction or an exponent is a `Float` even when it is integral (`1.0`),
##! `NaN` and `Infinity` are accepted, a repeated object key is the error
##! `duplicate field: KEY`, and a malformed document gives Python's
##! `JSONDecodeError` text. An integer outside the 64-bit range is kept as an
##! object with the single key `BIG_INT_KEY`, which no check accepts; Python
##! accepted it where only a nonnegative integer was required. A `\uXXXX`
##! escape of an unpaired surrogate is rejected, as XSH text cannot hold it.
##! File and decoding failures carry Python's `OSError` and
##! `UnicodeDecodeError` text.

## The terminal outcomes of a case, in report order.
export const OUTCOMES = ["passed", "failed", "skipped", "timed_out", "cancelled", "not_executed"]

## A failure of a reader or a check. `Invalid` is Python's `ResultError`;
## `Os`, `Text` and `Json` are the `OSError`, `UnicodeDecodeError` and
## `JSONDecodeError` that Python raised instead, with the same text.
export error ResultError = Invalid | Os | Text | Json

## The terminal result of one case: its outcome, Python's reason (null or an
## object with `kind` and `detail`) and its duration, null when Cargo gave
## none.
export type Case = {outcome: Str, reason: Any, duration_ns: Int?}

## Why coverage is incomplete.
export type Coverage = {kind: Str, detail: Str}

## A reconciled run. `cases` holds the selected cases that reached a terminal
## event; `reason` is null or an object with `kind` and `detail`;
## `coverage_reason` is set when `coverage_complete` is false.
export type Reconciled = {
  runner: Str,
  selected: List[Str],
  cases: Map[Case],
  child_status: Int,
  status: Int,
  reason: Any,
  coverage_complete: Bool,
  unreconciled_selected: List[Str],
  coverage_reason: Coverage?,
}

## The identity and change times of a file, compared before and after a
## trace is read.
export type Fingerprint = {dev: Int, ino: Int, mode: Int, size: Int, mtime_ns: Int, ctime_ns: Int}

## An open trace file: its descriptor, its path and its fingerprint when it
## was opened.
export type TraceFile = {fd: Int, file: Path, before: Fingerprint}

## What the command line wrote and its exit status.
export type CliOutcome = {stdout: Str, stderr: Str, status: Int}

# The sorted fields of the native case and summary events.
const CASE_START_FIELDS = ["case_id", "event", "run_id", "schema", "start_offset_ns", "worker"]
const CASE_FINISH_FIELDS = ["case_id", "duration_ns", "event", "outcome", "reason", "run_id", "schema"]
const FINISH_FIELDS = ["completed", "counts", "duration_ns", "event", "reason", "run_id", "schema", "selected", "status"]

## The key of the object that stands for an integer outside the 64-bit
## range; its value is the integer's decimal text.
export const BIG_INT_KEY = "\u{0}xsh.python.int"

const EVENT_LIMIT = 16777216
const DIAGNOSTIC_LIMIT = 2097152
const TRACE_LIMIT = 134217728
const TRACE_LINE_LIMIT = 1048576
const HEX = "0123456789abcdef"
const MAX_INT = 9223372036854775807

# Python's `json.loads` recursion limit, as the depth of nested containers.
const MAX_DEPTH = 990

const PROCESS_KINDS = [
  "run.start",
  "run.end",
  "pipeline.enter",
  "pipeline.exit",
  "pipeline.segment.start",
  "pipeline.segment.end",
  "spawn.start",
  "spawn.ready",
  "wait.start",
  "wait.end",
  "spawn.cancel",
]

# A parsed JSON value and the index of the character after it.
type Scanned = {value: Any, end: Int}

# A parsed JSON string and the index of the character after it.
type ScannedText = {text: Str, end: Int}

# One member of a parsed JSON object, in document order.
type Member = {key: Str, value: Any}

# A file opened for reading and its kind.
type Opened = {fd: Int, kind: Str}

## The parsed command line.
export type Options = {
  runner: Str,
  events: Str,
  cases_json: Str?,
  outside_lane: Int,
  child_status: Int?,
  discover_cargo: Bool,
  cargo_diagnostics: Bool,
}

## The usage line of the command line, as `argparse` wraps it.
export const USAGE = """
  usage: results.xsh [-h] --runner {xsht,cargo} --events EVENTS
                     [--cases-json CASES_JSON] [--outside-lane OUTSIDE_LANE]
                     [--child-status CHILD_STATUS] [--discover-cargo]
                     [--cargo-diagnostics]

  """

## The help text of the command line, as `argparse` writes it.
export const HELP = USAGE + "\noptions:\n"
  + "  -h, --help            show this help message and exit\n"
  + "  --runner {xsht,cargo}\n"
  + "  --events EVENTS\n"
  + "  --cases-json CASES_JSON\n"
  + "  --outside-lane OUTSIDE_LANE\n"
  + "  --child-status CHILD_STATUS\n"
  + "  --discover-cargo\n"
  + "  --cargo-diagnostics\n"

## Fails with `ResultError.Invalid(message)` unless `condition` holds.
export pure ensure(condition: Bool, message: Str) -> Result[Unit, Error] {
  return Err(ResultError.Invalid(message)) unless condition
  Ok()
}

# Python-compatible text.

# The Unicode scalar value of one character.
pure code_point(character: Str) -> Int {
  let data = bytes.from_text(character)
  let first = data.byte_at(0) ?? 0
  return first when first < 128
  let second = (data.byte_at(1) ?? 128) - 128
  return (first - 192) * 64 + second when first < 224
  let third = (data.byte_at(2) ?? 128) - 128
  return (first - 224) * 4096 + second * 64 + third when first < 240
  (first - 240) * 262144 + second * 4096 + third * 64 + (data.byte_at(3) ?? 128) - 128
}

# The character with Unicode scalar value `value`.
pure character_of(value: Int) -> Result[Str, Error] {
  let units = if value < 128 {
    [value]
  } else if value < 2048 {
    [192 + value / 64, 128 + value % 64]
  } else if value < 65536 {
    [224 + value / 4096, 128 + value / 64 % 64, 128 + value % 64]
  } else {
    [240 + value / 262144, 128 + value / 4096 % 64, 128 + value / 64 % 64, 128 + value % 64]
  }
  bytes.from_ints(units)?.utf8()
}

# `text` repeated `count` times.
pure repeat(text: Str, count: Int) -> Str {
  var result = ""
  for _ in range(count) {
    result += text
  }
  result
}

# `value` in lower-case hexadecimal with at least `width` digits.
pure hex(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 or digits.byte_len() < width {
    digits = HEX.byte_slice(rest % 16, length: 1) + digits
    rest /= 16
  }
  digits
}

# One character as Python's `json.dumps` escapes it with `ensure_ascii`.
pure json_escape(character: Str) -> Str {
  match character {
    "\"" => "\\\""
    "\\" => "\\\\"
    "\n" => "\\n"
    "\r" => "\\r"
    "\t" => "\\t"
    "\u{8}" => "\\b"
    "\u{c}" => "\\f"
    else => {
      let value = code_point(character)
      if value >= 65536 {
        let offset = value - 65536
        f"\\u{hex(55296 + offset / 1024, 4)}\\u{hex(56320 + offset % 1024, 4)}"
      } else {
        f"\\u{hex(value, 4)}"
      }
    }
  }
}

## `text` as Python's `json.dumps` writes a string, with `ensure_ascii`.
export pure py_quote(text: Str) -> Str {
  let special = rx"[^\x20\x21\x23-\x5b\x5d-\x7e]".find(text)
  return "\"" + text + "\"" when special.is_empty()
  var result = "\""
  var start = 0
  for piece in special {
    result += text.byte_slice(start, length: piece.start - start) + json_escape(piece.text)
    start = piece.end
  }
  result + text.byte_slice(start) + "\""
}

## `value` as Python's `repr` writes a float.
export pure float_repr(value: Float) -> Str {
  return "nan" when value != value
  return "inf" when value > 1.7976931348623157e308
  return "-inf" when value < -1.7976931348623157e308
  let text = f"{value}"
  let negative = text.starts_with("-")
  let sign = if negative { "-" } else { "" }
  let body = if negative { text.byte_slice(1) } else { text }
  let parts = body.split(".")
  let whole = parts[0]
  let all = whole + (if parts.len() > 1 { parts[1] } else { "" })
  var first = 0
  while first < all.byte_len() and all.byte_slice(first, length: 1) == "0" {
    first += 1
  }
  return sign + "0.0" when first == all.byte_len()
  let point = whole.byte_len() - first
  var digits = all.byte_slice(first)
  while digits.ends_with("0") {
    digits = digits.byte_slice(0, length: digits.byte_len() - 1)
  }
  let count = digits.byte_len()
  if point > -4 and point <= 16 {
    return sign + "0." + repeat("0", -point) + digits when point <= 0
    return sign + digits + repeat("0", point - count) + ".0" when point >= count
    return sign + digits.byte_slice(0, length: point) + "." + digits.byte_slice(point)
  }
  let exponent = point - 1
  let mantissa = if count > 1 { digits.byte_slice(0, length: 1) + "." + digits.byte_slice(1) } else { digits }
  let magnitude = if exponent < 0 { -exponent } else { exponent }
  let padded = if magnitude < 10 { f"0{magnitude}" } else { f"{magnitude}" }
  sign + mantissa + "e" + (if exponent < 0 { "-" } else { "+" }) + padded
}

# A float as Python's `json.dumps` writes it.
pure json_float(value: Float) -> Str {
  match float_repr(value) {
    "nan" => "NaN"
    "inf" => "Infinity"
    "-inf" => "-Infinity"
    else => float_repr(value)
  }
}

# The object behind `value`, unless it stands for a big integer.
pure object_of(value: Any) -> Map[Any]? {
  guard let object = value.require(Map[Any]) else { return null }
  return null when object.len() == 1 and BIG_INT_KEY in object
  object
}

# The decimal text of a big integer that `value` stands for.
pure big_int_of(value: Any) -> Str? {
  guard let object = value.require(Map[Any]) else { return null }
  return null unless object.len() == 1 and BIG_INT_KEY in object
  str_of(object.get(BIG_INT_KEY) ?? null)
}

## The integer `value` holds: Python's `type(value) is int`, within 64
## bits.
export pure int_of(value: Any) -> Int? {
  guard let number = value.require(Int) else { return null }
  number
}

## The text `value` holds: Python's `isinstance(value, str)`.
export pure str_of(value: Any) -> Str? {
  guard let text = value.require(Str) else { return null }
  text
}

## The field `key` of `row`, or null, as Python's `row.get(key)`.
export pure field(row: Map[Any], key: Str) -> Any {
  row.get(key) ?? null
}

## `value` as Python's `json.dumps(value, sort_keys=True)` writes it, with
## `indent` spaces per level when `indent` is positive.
export pure py_dumps(value: Any, indent = 0, level = 0) -> Result[Str, Error] {
  return Ok("null") when value == null
  if let Ok(flag) = value.require(Bool) {
    return Ok(if flag { "true" } else { "false" })
  }
  if let number = int_of(value) {
    return Ok(f"{number}")
  }
  if let Ok(number) = value.require(Float) {
    return Ok(json_float(number))
  }
  if let text = str_of(value) {
    return Ok(py_quote(text))
  }
  if let digits = big_int_of(value) {
    return Ok(digits)
  }
  let inner = if indent > 0 { "\n" + repeat(" ", indent * (level + 1)) } else { "" }
  let outer = if indent > 0 { "\n" + repeat(" ", indent * level) } else { "" }
  let separator = if indent > 0 { "," + inner } else { ", " }
  if let Ok(items) = value.require(List[Any]) {
    return Ok("[]") when items.is_empty()
    let parts: List[Str] = collect {
      for item in items {
        let part = py_dumps(item, indent:, level: level + 1)?
        yield part
      }
    }
    return Ok("[" + inner + parts.join(separator) + outer + "]")
  }
  let object = value.require(Map[Any])?
  return Ok("{}") when object.is_empty()
  let parts: List[Str] = collect {
    for key in object.keys() |> sort() {
      let part = py_dumps(field(object, key), indent:, level: level + 1)?
      yield py_quote(key) + ": " + part
    }
  }
  Ok("{" + inner + parts.join(separator) + outer + "}")
}

## `text` as Python's `repr` writes a string. Characters that Python does not
## print are escaped for the ASCII and Latin-1 controls and the line and
## paragraph separators only.
export pure py_repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var result = quote
  for character in text {
    let value = code_point(character)
    result += if character == "\\" {
      "\\\\"
    } else if character == quote {
      "\\" + character
    } else if character == "\n" {
      "\\n"
    } else if character == "\r" {
      "\\r"
    } else if character == "\t" {
      "\\t"
    } else if value < 32 or (value >= 127 and value < 161) or value == 173 {
      "\\x" + hex(value, 2)
    } else if value == 8232 or value == 8233 {
      "\\u" + hex(value, 4)
    } else {
      character
    }
  }
  result + quote
}

## `value` as Python's `str` writes it: text as is, other values as `repr`.
## Object members follow key order, where Python kept document order.
export pure py_str(value: Any) -> Result[Str, Error] {
  if let text = str_of(value) {
    return Ok(text)
  }
  py_value_repr(value)
}

# `value` as Python's `repr` writes it.
pure py_value_repr(value: Any) -> Result[Str, Error] {
  return Ok("None") when value == null
  if let Ok(flag) = value.require(Bool) {
    return Ok(if flag { "True" } else { "False" })
  }
  if let number = int_of(value) {
    return Ok(f"{number}")
  }
  if let Ok(number) = value.require(Float) {
    return Ok(float_repr(number))
  }
  if let text = str_of(value) {
    return Ok(py_repr(text))
  }
  if let digits = big_int_of(value) {
    return Ok(digits)
  }
  if let Ok(items) = value.require(List[Any]) {
    let parts: List[Str] = collect {
      for item in items {
        let part = py_value_repr(item)?
        yield part
      }
    }
    return Ok("[" + parts.join(", ") + "]")
  }
  let object = value.require(Map[Any])?
  let parts: List[Str] = collect {
    for key in object.keys() {
      let part = py_value_repr(field(object, key))?
      yield py_repr(key) + ": " + part
    }
  }
  Ok("{" + parts.join(", ") + "}")
}

## The lines of `text` as Python's `str.splitlines` splits it, at line feeds,
## carriage returns, the other ASCII line and record separators, NEL and the
## Unicode line and paragraph separators.
export pure py_splitlines(text: Str) -> List[Str] {
  guard rx"[\r\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}]".matches(text) else {
    let pieces = text.split("\n")
    return if pieces[-1] == "" { pieces[..-1] } else { pieces }
  }
  let breaks = rx"\r\n|[\n\r\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}]".find(text)
  var start = 0
  let lines: List[Str] = collect {
    for piece in breaks {
      yield text.byte_slice(start, length: piece.start - start)
      start = piece.end
    }
    yield text.byte_slice(start) when start < text.byte_len()
  }
  lines
}

## The lines of `text` as Python's `str.splitlines(keepends=True)` splits it:
## the same boundaries as `py_splitlines`, each line with its ending.
export pure py_splitlines_keepends(text: Str) -> List[Str] {
  let breaks = rx"\r\n|[\n\r\x0b\x0c\x1c-\x1e\x{85}\x{2028}\x{2029}]".find(text)
  var start = 0
  let lines: List[Str] = collect {
    for piece in breaks {
      yield text.byte_slice(start, length: piece.end - start)
      start = piece.end
    }
    yield text.byte_slice(start) when start < text.byte_len()
  }
  lines
}

## `text` as Python's `str(Path(text))` normalizes it.
export pure py_path(text: Str) -> Str {
  let anchor = if text.starts_with("//") and ! text.starts_with("///") {
    "//"
  } else if text.starts_with("/") {
    "/"
  } else {
    ""
  }
  let parts = [part for part in text.split("/") if part != "" and part != "."]
  let normalized = anchor + parts.join("/")
  if normalized == "" { "." } else { normalized }
}

## The integer that Python's `int(text)` reads: surrounding ASCII whitespace,
## an optional sign and ASCII digits with single underscores between them.
export pure py_int(text: Str) -> Int? {
  let body = text.trim()
  return null unless rx"^[+-]?[0-9](?:_?[0-9])*$".matches(body)
  guard let number = body.replace("_", with: "").replace("+", with: "").parse_int() else { return null }
  number
}

# Python's `UnicodeDecodeError` text for invalid UTF-8 in `data`, which is
# valid before byte `start`.
pure utf8_failure(data: Bytes, start: Int) -> Error {
  let size = data.len()
  let lead = data.byte_at(start) ?? 0
  let need = if lead >= 194 and lead <= 223 { 1 } else if lead >= 224 and lead <= 239 { 2 } else if lead >= 240 and lead <= 244 { 3 } else { 0 }
  let low = if lead == 224 { 160 } else if lead == 240 { 144 } else { 128 }
  let high = if lead == 237 { 159 } else if lead == 244 { 143 } else { 191 }
  var end = start + 1
  var problem = "invalid start byte"
  if need > 0 {
    problem = ""
    for offset in range(1, need + 1) {
      if start + offset >= size {
        problem = "unexpected end of data"
        end = size
        break
      }
      let unit = data.byte_at(start + offset) ?? 0
      let floor = if offset == 1 { low } else { 128 }
      let ceiling = if offset == 1 { high } else { 191 }
      if unit < floor or unit > ceiling {
        problem = "invalid continuation byte"
        end = start + offset
        break
      }
    }
  }
  if end - start == 1 {
    ResultError.Text(f"'utf-8' codec can't decode byte 0x{hex(lead, 2)} in position {start}: {problem}")
  } else {
    ResultError.Text(f"'utf-8' codec can't decode bytes in position {start}-{end - 1}: {problem}")
  }
}

## `data` as UTF-8 text, or Python's `UnicodeDecodeError` text.
export pure utf8_text(data: Bytes) -> Result[Str, Error] {
  match data.utf8() {
    Ok(text) => Ok(text)
    Err(failure) => {
      let parts = rx"at byte ([0-9]+)".captures(failure.message)
      var start = if parts.len() == 2 { parts[1].parse_int() ?? 0 } else { 0 }
      start = 0 when start > data.len()
      Err(utf8_failure(data, start))
    }
  }
}

## Python's `OSError` text for `cause`, naming `file` when it is set.
export pure os_failure(cause: Error, file: Str?) -> Error {
  let parts = rx"^(?s:.*): (.*) \(os error ([0-9]+)\)$".captures(cause.message)
  let strerror = if parts.len() == 3 { parts[1] } else { cause.message }
  let number = cause.errno ?? (if parts.len() == 3 { parts[2].parse_int() ?? 0 } else { 0 })
  let prefix = f"[Errno {number}] {strerror}"
  if let name = file {
    ResultError.Os(prefix + ": " + py_repr(name))
  } else {
    ResultError.Os(prefix)
  }
}

# Python-compatible JSON decoding.

# Python's `JSONDecodeError` text for `message` at character `position`.
pure json_failure(message: Str, characters: List[Str], position: Int) -> Error {
  var line = 1
  var last = -1
  for index in range(position) {
    if characters[index] == "\n" {
      line += 1
      last = index
    }
  }
  ResultError.Json(f"{message}: line {line} column {position - last} (char {position})")
}

# The index of the first character at or after `start` that is not JSON
# whitespace.
pure skip_space(characters: List[Str], start: Int) -> Int {
  var index = start
  while index < characters.len() {
    let character = characters[index]
    break unless character == " " or character == "\t" or character == "\n" or character == "\r"
    index += 1
  }
  index
}

pure is_digit(character: Str) -> Bool {
  character.byte_len() == 1 and character >= "0" and character <= "9"
}

# The value of four hexadecimal digits from `start`, or null.
pure hex_value(characters: List[Str], start: Int) -> Int? {
  var value = 0
  for index in range(start, start + 4) {
    let digit = HEX.find(characters[index].lower())
    return null when digit == null or characters[index].byte_len() != 1
    value = value * 16 + digit
  }
  value
}

# The string whose opening quote is just before `start`, as CPython's
# `scanstring` reads it.
pure scan_string(characters: List[Str], start: Int) -> Result[ScannedText, Error] {
  let size = characters.len()
  let begin = start - 1
  var end = start
  let parts: List[Str] = collect {
    while true {
      var next = end
      var terminator = ""
      while next < size {
        let character = characters[next]
        if character == "\"" or character == "\\" {
          terminator = character
          break
        }

        return Err(json_failure("Invalid control character at", characters, next)) when character.byte_len() == 1 and character < " "
        next += 1
      }

      return Err(json_failure("Unterminated string starting at", characters, begin)) when terminator == ""
      yield characters[end..next].join("")
      next += 1
      if terminator == "\"" {
        end = next
        break
      }

      return Err(json_failure("Unterminated string starting at", characters, begin)) when next == size
      let escape = characters[next]
      if escape != "u" {
        end = next + 1
        let decoded = match escape {
          "\"" => "\"",
          "\\" => "\\",
          "/" => "/",
          "b" => "\u{8}",
          "f" => "\u{c}",
          "n" => "\n",
          "r" => "\r",
          "t" => "\t",
          else => "",
        }
        return Err(json_failure("Invalid \\escape", characters, end - 2)) when decoded == ""
        yield decoded
        continue
      }

      next += 1
      end = next + 4
      return Err(json_failure("Invalid \\uXXXX escape", characters, next - 1)) when end >= size
      guard let first = hex_value(characters, next) else {
        return Err(json_failure("Invalid \\uXXXX escape", characters, end - 5))
      }
      var value = first
      if first >= 55296 and first <= 56319 and end + 6 < size and characters[end] == "\\" and characters[end + 1] == "u" {
        guard let second = hex_value(characters, end + 2) else {
          return Err(json_failure("Invalid \\uXXXX escape", characters, end + 1))
        }
        if second >= 56320 and second <= 57343 {
          value = 65536 + (first - 55296) * 1024 + second - 56320
          end += 6
        }
      }

      if value >= 55296 and value <= 57343 {
        return Err(
          ResultError.Json(f"unpaired surrogate escape \\u{hex(value, 4)} at char {next - 2} cannot be held in XSH text"),
        )
      }

      yield character_of(value)?
    }
  }
  Ok(ScannedText(text: parts.join(""), end:))
}

# The number at `start`, as CPython's `_match_number` reads it.
pure scan_number(characters: List[Str], start: Int) -> Result[Scanned, Error] {
  let last = characters.len() - 1
  var index = start
  if characters[index] == "-" {
    index += 1
    return Err(json_failure("Expecting value", characters, start)) when index > last
  }
  let lead = characters[index]
  if is_digit(lead) and lead != "0" {
    index += 1
    while index <= last and is_digit(characters[index]) {
      index += 1
    }
  } else if lead == "0" {
    index += 1
  } else {
    return Err(json_failure("Expecting value", characters, start))
  }
  var fractional = false
  if index < last and characters[index] == "." and is_digit(characters[index + 1]) {
    fractional = true
    index += 2
    while index <= last and is_digit(characters[index]) {
      index += 1
    }
  }
  if index < last and (characters[index] == "e" or characters[index] == "E") {
    let exponent = index
    index += 1
    index += 1 when index < last and (characters[index] == "-" or characters[index] == "+")
    while index <= last and is_digit(characters[index]) {
      index += 1
    }
    if is_digit(characters[index - 1]) {
      fractional = true
    } else {
      index = exponent
    }
  }
  let text = characters[start..index].join("")
  if fractional {
    let number: Any = text as Float
    return Ok(Scanned(value: number, end: index))
  }
  if let Ok(number) = text.parse_int() {
    let whole: Any = number
    return Ok(Scanned(value: whole, end: index))
  }
  var big: Map[Any] = {}
  big[BIG_INT_KEY] = text
  let wrapped: Any = big
  Ok(Scanned(value: wrapped, end: index))
}

# The word `word` at `start`, with the value `value`, or null.
pure scan_word(characters: List[Str], start: Int, word: Str, value: Any) -> Scanned? {
  let size = word.count_chars()
  return null unless start + size - 1 < characters.len()
  return null unless characters[start..start + size].join("") == word
  Scanned(value:, end: start + size)
}

# The value at `start`, as CPython's `scan_once` reads it. `unique` rejects
# a repeated object key as `object_pairs_hook` did.
pure scan_value(characters: List[Str], start: Int, unique: Bool, depth: Int) -> Result[Scanned, Error] {
  return Err(json_failure("Expecting value", characters, start)) when start >= characters.len()
  if depth > MAX_DEPTH {
    return Err(ResultError.Json("maximum recursion depth exceeded while decoding a JSON object from a unicode string"))
  }
  let none: Any = null
  match characters[start] {
    "\"" => {
      let scanned = scan_string(characters, start + 1)?
      let text: Any = scanned.text
      return Ok(Scanned(value: text, end: scanned.end))
    }
    "{" => {
      let scanned: Scanned = scan_object(characters, start + 1, unique, depth + 1)?
      return Ok(scanned)
    }
    "[" => {
      let scanned: Scanned = scan_array(characters, start + 1, unique, depth + 1)?
      return Ok(scanned)
    }
    "n" => {
      if let found = scan_word(characters, start, "null", none) {
        return Ok(found)
      }
    }
    "t" => {
      let yes: Any = true
      if let found = scan_word(characters, start, "true", yes) {
        return Ok(found)
      }
    }
    "f" => {
      let no: Any = false
      if let found = scan_word(characters, start, "false", no) {
        return Ok(found)
      }
    }
    "N" => {
      let number: Any = "NaN" as Float
      if let found = scan_word(characters, start, "NaN", number) {
        return Ok(found)
      }
    }
    "I" => {
      let number: Any = "Infinity" as Float
      if let found = scan_word(characters, start, "Infinity", number) {
        return Ok(found)
      }
    }
    "-" => {
      let number: Any = "-Infinity" as Float
      if let found = scan_word(characters, start, "-Infinity", number) {
        return Ok(found)
      }
    }
    else => {}
  }
  scan_number(characters, start)
}

# The object whose opening brace is just before `start`, as CPython's
# `_parse_object` reads it.
pure scan_object(characters: List[Str], start: Int, unique: Bool, depth: Int) -> Result[Scanned, Error] {
  let size = characters.len()
  var index = skip_space(characters, start)
  let members: List[Member] = collect {
    if index >= size or characters[index] != "}" {
      while true {
        if index >= size or characters[index] != "\"" {
          return Err(json_failure("Expecting property name enclosed in double quotes", characters, index))
        }

        let key = scan_string(characters, index + 1)?
        index = skip_space(characters, key.end)
        return Err(json_failure("Expecting ':' delimiter", characters, index)) when index >= size or characters[index] != ":"
        index = skip_space(characters, index + 1)
        let value: Scanned = scan_value(characters, index, unique, depth)?
        yield Member(key: key.text, value: value.value)
        index = skip_space(characters, value.end)
        break when index < size and characters[index] == "}"
        return Err(json_failure("Expecting ',' delimiter", characters, index)) when index >= size or characters[index] != ","
        let comma = index
        index = skip_space(characters, index + 1)
        return Err(json_failure("Illegal trailing comma before end of object", characters, comma)) when index < size and characters[index] == "}"
      }
    }
  }
  var object: Map[Any] = {}
  for member in members {
    return Err(ResultError.Invalid(f"duplicate field: {member.key}")) when unique and member.key in object
    object[member.key] = member.value
  }
  let value: Any = object
  Ok(Scanned(value:, end: index + 1))
}

# The array whose opening bracket is just before `start`, as CPython's
# `_parse_array` reads it.
pure scan_array(characters: List[Str], start: Int, unique: Bool, depth: Int) -> Result[Scanned, Error] {
  let size = characters.len()
  var index = skip_space(characters, start)
  let items: List[Any] = collect {
    if index >= size or characters[index] != "]" {
      while true {
        let item: Scanned = scan_value(characters, index, unique, depth)?
        yield item.value
        index = skip_space(characters, item.end)
        break when index < size and characters[index] == "]"
        return Err(json_failure("Expecting ',' delimiter", characters, index)) when index >= size or characters[index] != ","
        let comma = index
        index = skip_space(characters, index + 1)
        return Err(json_failure("Illegal trailing comma before end of array", characters, comma)) when index < size and characters[index] == "]"
      }
    }
  }
  let value: Any = items
  Ok(Scanned(value:, end: index + 1))
}

## `text` decoded as Python's `json.loads` decodes it, with
## `object_pairs_hook` rejecting a repeated key when `unique` is set.
export pure py_loads(text: Str, unique: Bool) -> Result[Any, Error] {
  let characters = [character for character in text]
  if ! characters.is_empty() and characters[0] == "\u{feff}" {
    return Err(json_failure("Unexpected UTF-8 BOM (decode using utf-8-sig)", characters, 0))
  }
  let scanned = scan_value(characters, skip_space(characters, 0), unique, 0)?
  let end = skip_space(characters, scanned.end)
  return Err(json_failure("Extra data", characters, end)) when end != characters.len()
  Ok(scanned.value)
}

# Whether a JSON text may hold a number with a fraction or an exponent
# outside its strings.
pure may_hold_float(text: Str) -> Bool {
  return false unless rx"(?:^|[:,\[])[ \t\n\r]*-?[0-9]+[.eE]".matches(text)
  rx"[0-9][.eE]".matches(rx"\x22(?:[^\x22\\\n]|\\.)*\x22".replace(text, with: "\"\""))
}

## `text` decoded as `py_loads` decodes it. Text that `json.decode` accepts
## and that holds no fraction or exponent takes the native decoder.
export pure decode_json(text: Str, unique: Bool, floats = true) -> Result[Any, Error] {
  if let Ok(value) = json.decode(text) {
    return Ok(value) unless floats and may_hold_float(text)
  }

  py_loads(text, unique)
}

# Records and checks.

## The rows of a JSON Lines event stream, as Python's `_records` reads them:
## the text must end with a line feed, every line must hold one JSON object,
## and a malformed line is `malformed event stream: ...`.
export pure records(text: Str) -> Result[List[Map[Any]], Error] {
  ensure(text != "" and text.ends_with("\n"), "truncated or empty event stream")
  let floats = may_hold_float(text)
  let values: List[Any] = collect {
    for line in py_splitlines(text) {
      match decode_json(line, true, floats:) {
        Ok(value) => yield value
        Err(ResultError.Json {message}) => return Err(ResultError.Invalid(f"malformed event stream: {message}"))
        Err(failure) => return Err(failure)
      }
    }
  }
  let rows: List[Map[Any]] = collect {
    for value in values {
      guard let row = object_of(value) else { return Err(ResultError.Invalid("events must be objects")) }
      yield row
    }
  }
  Ok(rows)
}

## `selected` sorted, after checking that its IDs are unique nonempty
## strings.
export pure ids(selected: List[Str]) -> Result[List[Str], Error] {
  ensure(! selected.is_empty() and ! ("" in selected), "selected IDs must be nonempty strings")
  let sorted = selected |> sort()
  ensure((sorted |> unique-by { . }).len() == sorted.len(), "duplicate selected ID")
  Ok(sorted)
}

## `values` as selected IDs, which must all be nonempty strings.
export pure ids_of(values: List[Any]) -> Result[List[Str], Error] {
  let names: List[Str] = collect {
    for value in values {
      guard let name = str_of(value) else { return Err(ResultError.Invalid("selected IDs must be nonempty strings")) }
      yield name
    }
  }
  ensure(! values.is_empty(), "selected IDs must be nonempty strings")
  ids(names)
}

## Whether `value` is a nonnegative 64-bit integer; Python's `_integer`.
export pure integer(value: Any) -> Bool {
  (int_of(value) ?? -1) >= 0
}

## Whether `value` is an object with a nonempty `kind` text and a `detail`
## text; Python's `_reason`.
export pure reason(value: Any) -> Bool {
  guard let object = object_of(value) else { return false }
  let kind = str_of(field(object, "kind")) ?? ""
  kind != "" and str_of(field(object, "detail")) != null
}

## Fails unless the fields of `row` are exactly `schema`, `run_id`, `event`
## and `extra`; Python's `_fields`.
export pure fields(row: Map[Any], extra: List[Str]) -> Result[Unit, Error] {
  exact_fields(row, ["schema", "run_id", "event", @extra] |> sort() |> unique-by { . })
}

# Fails unless the keys of `row`, which a map holds in sorted order, are
# exactly the sorted `wanted`.
pure exact_fields(row: Map[Any], wanted: List[Str]) -> Result[Unit, Error] {
  ensure(row.keys() == wanted, "missing or unknown native event fields")
}

# Whether `value` equals the integer `number` as Python's `==` compares
# numbers, booleans included.
pure numeric_equal(value: Any, number: Int) -> Bool {
  if let Ok(whole) = value.require(Int) {
    return whole == number
  }
  if let Ok(flag) = value.require(Bool) {
    return number == (if flag { 1 } else { 0 })
  }
  if let Ok(real) = value.require(Float) {
    return real == number.float()
  }
  false
}

# How many cases have each outcome.
pure outcome_counts(cases: Map[Case]) -> Map[Int] {
  var counts: Map[Int] = {outcome: 0 for outcome in OUTCOMES}
  for {key: _, value: entry} in cases {
    counts[entry.outcome] = (counts.get(entry.outcome) ?? 0) + 1
  }
  counts
}

# A reason object with `kind` and `detail`.
pure reason_of(kind: Str, detail: Str) -> Any {
  var object: Map[Any] = {}
  object["kind"] = kind
  object["detail"] = detail
  let value: Any = object
  value
}

## The Cargo tests that a `--list --format json` discovery stream names,
## sorted; Python's `discover_cargo`.
export pure discover_cargo(text: Str) -> Result[List[Str], Error] {
  let rows = records(text)?
  let first = rows[0]
  ensure(str_of(field(first, "type")) == "suite" and str_of(field(first, "event")) == "discovery", "missing Cargo discovery start")
  let last = rows[-1]
  ensure(rows.len() >= 2 and str_of(field(last, "type")) == "suite" and str_of(field(last, "event")) == "completed",
    "missing Cargo discovery completion")
  var ignored = 0
  let names: List[Str] = collect {
    for row in rows[1..rows.len() - 1] {
      ensure(
        str_of(field(row, "type")) == "test" and str_of(field(row, "event")) == "discovered",
        "unexpected Cargo discovery event",
      )
      let name = str_of(field(row, "name")) ?? ""
      ensure(name != "" and ! ("\n" in name) and ! ("\r" in name), "invalid Cargo test name")
      guard let flag = field(row, "ignore").require(Bool) else {
        return Err(ResultError.Invalid("invalid Cargo ignore status"))
      }
      yield name
      ignored += 1 when flag
    }
  }
  let selected = ids(names)?
  let count = selected.len()
  ensure(int_of(field(last, "tests")) == count and int_of(field(last, "benchmarks")) == 0
    and int_of(field(last, "total")) == count and int_of(field(last, "ignored")) == ignored,
    "Cargo discovery counts disagree")
  Ok(selected)
}

# The reconciled result of a run whose terminal events were all read.
pure finish(runner: Str, selected: List[Str], cases: Map[Case], child_status: Int, run_reason: Any) -> Reconciled {
  let outcomes = [entry.outcome for {key: _, value: entry} in cases]
  let status = if child_status == 130 or "cancelled" in outcomes {
    130
  } else if "failed" in outcomes or "timed_out" in outcomes or child_status == 1 {
    1
  } else if child_status != 0 or (outcomes |> any { . != "passed" }) {
    2
  } else {
    0
  }
  Reconciled(runner:, selected:, cases:, child_status:, status:, reason: run_reason, coverage_complete: true,
    unreconciled_selected: [], coverage_reason: null)
}

# Python's `_reconcile_xsht`: the native runner's events checked against
# the selected cases and the runner's status.
pure parse_xsht(text: Str, selected: List[Str], child_status: Int, allow_skips = false) -> Result[Reconciled, Error] {
  let chosen = ids(selected)?
  let rows = records(text)?
  var states: Map[Str] = {name: "pending" for name in chosen}
  var cases: Map[Case] = {}
  var run_id = ""
  var workers = 0
  var summaries = []
  for index in range(rows.len()) {
    let row = rows[index]
    ensure(int_of(field(row, "schema")) == 1, "unsupported XSHT event schema")
    let identity = str_of(field(row, "run_id")) ?? ""
    ensure(identity != "", "missing run identity")
    let event = field(row, "event")
    let name_of_event = str_of(event) ?? ""
    if index == 0 {
      ensure(name_of_event == "run_started", "missing initial run_started")
      fields(row, ["selected", "workers"])
      ensure(integer(field(row, "workers")) and (int_of(field(row, "workers")) ?? 0) > 0, "invalid worker count")
      workers = int_of(field(row, "workers")) ?? 0
      let listed = field(row, "selected").require(List[Any])
      ensure(listed is Ok(_), "selected scope differs from runner")
      ensure(ids_of(listed ?? [])? == chosen, "selected scope differs from runner")
      run_id = identity
      continue
    }
    ensure(identity == run_id, "mixed run identities")
    ensure(summaries.is_empty(), "event after final summary")
    if name_of_event == "case_started" or name_of_event == "case_finished" {
      let name = str_of(field(row, "case_id")) ?? ""
      ensure(str_of(field(row, "case_id")) != null and name in states, "unselected case result")
      let state = states.get(name) ?? ""
      if name_of_event == "case_started" {
        exact_fields(row, CASE_START_FIELDS)
        let scheduled = integer(field(row, "worker")) and (int_of(field(row, "worker")) ?? 0) < workers
          and integer(field(row, "start_offset_ns"))
        return Err(ResultError.Invalid(f"invalid schedule: {name}")) unless scheduled
        return Err(ResultError.Invalid(f"duplicate or out-of-order start: {name}")) unless state == "pending"
        states[name] = "running"
      } else {
        exact_fields(row, CASE_FINISH_FIELDS)
        let outcome = str_of(field(row, "outcome")) ?? ""
        return Err(ResultError.Invalid(f"unknown terminal outcome: {name}")) unless outcome in OUTCOMES
        let ordered = (state == "running" and outcome != "not_executed") or (state == "pending" and outcome == "not_executed")
        return Err(ResultError.Invalid(f"duplicate or out-of-order terminal: {name}")) unless ordered
        return Err(ResultError.Invalid(f"invalid duration: {name}")) unless integer(field(row, "duration_ns"))
        let terminal_reason = field(row, "reason")
        let explained = if outcome == "passed" { terminal_reason == null } else { reason(terminal_reason) }
        return Err(ResultError.Invalid(f"invalid terminal reason: {name}")) unless explained
        states[name] = "finished"
        cases[name] = Case(outcome:, reason: terminal_reason, duration_ns: int_of(field(row, "duration_ns")))
      }
    } else if name_of_event == "run_finished" {
      exact_fields(row, FINISH_FIELDS)
      ensure(states.values() |> all { . == "finished" }, "missing mandatory terminal result")
      ensure(int_of(field(row, "selected")) == chosen.len() and int_of(field(row, "completed")) == chosen.len(), "summary scope count mismatch")
      let counts = outcome_counts(cases)
      let given = object_of(field(row, "counts"))
      var equal = given != null
      if let object = given {
        equal = (object.keys() |> sort()) == (OUTCOMES |> sort())
        for outcome in OUTCOMES {
          equal = false when ! numeric_equal(field(object, outcome), counts.get(outcome) ?? 0)
        }
      }
      ensure(equal, "summary outcome counts mismatch")
      ensure(OUTCOMES |> all { |outcome| int_of(field(given ?? {}, outcome)) != null }, "invalid summary count")
      ensure(integer(field(row, "duration_ns")), "invalid run duration")
      ensure((int_of(field(row, "status")) ?? -1) in [0, 1, 2, 130], "invalid runner status")
      let run_reason = field(row, "reason")
      ensure(run_reason == null or reason(run_reason), "invalid run reason")
      summaries = [row]
    } else {
      return Err(ResultError.Invalid(f"unknown or out-of-order event: {py_str(event)?}"))
    }
  }
  return Err(ResultError.Invalid("missing final summary")) when summaries.is_empty()
  let finished = summaries[0]
  ensure(int_of(field(finished, "status")) == child_status, "child status contradicts summary")
  let outcomes = [entry.outcome for {key: _, value: entry} in cases]
  ensure(child_status == 130 or ! ("cancelled" in outcomes), "cancelled case contradicts run status")
  let run_reason = field(finished, "reason")
  let case_failed = "failed" in outcomes or "timed_out" in outcomes
  if let object = object_of(run_reason) {
    let kind = str_of(field(object, "kind")) ?? ""
    let expected = if kind == "coverage_failure" { 1 } else if kind == "cancellation" { 130 } else { -1 }
    ensure(((kind == "cleanup_failure" or kind == "runner_failure") and (child_status == 2 or (child_status == 1 and case_failed)))
      or expected == child_status, "run reason contradicts status")
  }
  ensure(child_status != 0 or (outcomes |> all { . == "passed" or (allow_skips and . == "skipped") }),
    "successful summary has unresolved required results")
  ensure(child_status != 0 or run_reason == null, "successful summary has unresolved run reason")
  ensure(child_status == 0 or run_reason != null or (outcomes |> any { . != "passed" }), "nonzero status has no unresolved result or run reason")
  ensure(child_status != 2 or run_reason != null or ! case_failed, "incomplete status contradicts a failed case")
  Ok(finish("xsht", chosen, cases, child_status, run_reason))
}

## The nanoseconds of `seconds`, rounded as Python's `round` rounds, to
## even at a tie; a value beyond the 64-bit range saturates.
export pure rounded_ns(seconds: Float) -> Int {
  let scaled = seconds * 1000000000.0
  guard let floor = scaled.floor() else { return MAX_INT }
  let rest = scaled - floor.float()
  return floor + 1 when rest > 0.5
  return floor when rest < 0.5
  floor + floor % 2
}

# Python's `_reconcile_cargo`: libtest's JSON events checked against the
# selected tests and the harness's status.
pure parse_cargo(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  let chosen = ids(selected)?
  let rows = records(text)?
  let first = rows[0]
  ensure(str_of(field(first, "type")) == "suite" and str_of(field(first, "event")) == "started", "missing Cargo suite start")
  ensure(int_of(field(first, "test_count")) == chosen.len(), "Cargo selected count mismatch")
  var states: Map[Str] = {name: "pending" for name in chosen}
  var cases: Map[Case] = {}
  var summaries = []
  for row in rows[1..] {
    ensure(summaries.is_empty(), "event after Cargo summary")
    let kind = str_of(field(row, "type")) ?? ""
    let event = str_of(field(row, "event")) ?? ""
    if field(row, "type").require(Str) is Ok(_) and kind == "test" {
      let name = str_of(field(row, "name")) ?? ""
      ensure(str_of(field(row, "name")) != null and name in states, "unselected Cargo test")
      let state = states.get(name) ?? ""
      if event == "started" {
        ensure(state == "pending", "duplicate Cargo start")
        states[name] = "running"
        continue
      }
      if event == "timeout" {
        ensure(state == "running", "Cargo timeout progress without a running test")
        continue
      }
      ensure(event in ["ok", "failed", "ignored"], "unknown Cargo test outcome")
      let output = if "stdout" in row { str_of(field(row, "stdout")) } else { "" }
      ensure(output != null, "invalid Cargo output")
      ensure(state == "running" or (event == "ignored" and state == "pending"), "out-of-order Cargo terminal")
      states[name] = "finished"
      let elapsed = field(row, "exec_time")
      var duration: Int? = null
      if let Ok(whole) = elapsed.require(Int) {
        ensure(whole >= 0 and whole < 10000000000, "invalid Cargo test duration")
        duration = if whole > 9223372036 { MAX_INT } else { whole * 1000000000 }
      } else if let Ok(real) = elapsed.require(Float) {
        ensure(real >= 0.0 and real < 10000000000.0, "invalid Cargo test duration")
        duration = rounded_ns(real)
      } else {
        ensure(elapsed == null, "invalid Cargo test duration")
      }
      let outcome = if event == "ok" { "passed" } else if event == "failed" { "failed" } else { "skipped" }
      let none: Any = null
      let case_reason = if event == "ok" { none } else { reason_of(event, output ?? "") }
      cases[name] = Case(outcome:, reason: case_reason, duration_ns: duration)
    } else if kind == "suite" and (event == "ok" or event == "failed") {
      ensure(states.values() |> all { . == "finished" }, "missing Cargo terminal result")
      let counts = outcome_counts(cases)
      for pair in [["passed", "passed"], ["failed", "failed"], ["ignored", "skipped"]] {
        ensure(int_of(field(row, pair[0])) == (counts.get(pair[1]) ?? 0), "Cargo summary count mismatch")
      }
      ensure(event == (if (counts.get("failed") ?? 0) > 0 { "failed" } else { "ok" }), "Cargo summary contradicts results")
      summaries = [row]
    } else {
      return Err(ResultError.Invalid("unknown Cargo event"))
    }
  }
  return Err(ResultError.Invalid("missing Cargo final summary")) when summaries.is_empty()
  let finished = summaries[0]
  let succeeded = child_status == 0
  ensure(succeeded == (str_of(field(finished, "event")) == "ok"), "Cargo child status contradicts summary")
  Ok(finish("cargo", chosen, cases, child_status, null))
}

# Python's `_reconcile`: a parse failure keeps a cancellation or a failed
# child as the run's result, with incomplete coverage.
pure reconcile_with(runner: Str, text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  let chosen = ids(selected)?
  let cancellation = child_status == 130
  let child_failure = child_status != 0 and child_status != 130 and (runner == "cargo" or child_status != 2)
  let parsed = if runner == "cargo" { parse_cargo(text, chosen, child_status) } else { parse_xsht(text, chosen, child_status) }
  match parsed {
    Ok(result) => {
      return Ok(result) unless cancellation
      let run_reason = if result.reason == null { reason_of("cancellation", "controller observed user cancellation") } else { result.reason }
      Ok({...result, status: 130, reason: run_reason})
    }
    Err(failure) => {
      return Err(failure) unless cancellation or child_failure
      let run_reason = if cancellation {
        reason_of("cancellation", "controller observed user cancellation")
      } else {
        reason_of("child_failure", f"required {runner} invocation exited {child_status}")
      }
      let empty: Map[Case] = {}
      Ok(Reconciled(runner:, selected: chosen, cases: empty, child_status:, status: if cancellation { 130 } else { 1 },
        reason: run_reason, coverage_complete: false, unreconciled_selected: chosen,
        coverage_reason: Coverage(kind: "unreconciled_results", detail: failure.message)))
    }
  }
}

## The native runner's events reconciled with the selected cases and the
## runner's exit status; Python's `reconcile_xsht`.
export pure reconcile_xsht(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  reconcile_with("xsht", text, selected, child_status)
}

## Validated timing evidence from an ordinary native test run, whose
## selected tests may be skipped. This is not an exact-lane acceptance gate.
export pure xsht_timing_run(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  parse_xsht(text, selected, child_status, allow_skips: true)
}

## libtest's JSON events reconciled with the selected tests and the
## harness's exit status; Python's `reconcile_cargo`.
export pure reconcile_cargo(text: Str, selected: List[Str], child_status: Int) -> Result[Reconciled, Error] {
  reconcile_with("cargo", text, selected, child_status)
}

## The compact report of a reconciled run; Python's `render_report`.
export pure render_report(result: Reconciled, outside_lane = 0) -> Result[Str, Error] {
  let counts = outcome_counts(result.cases)
  let verdict = match result.status {
    0 => "passed"
    1 => "failed"
    2 => "incomplete"
    130 => "cancelled"
    else => { return Err(ResultError.Invalid(f"unknown status {result.status}")) }
  }
  let unresolved: List[Str] = collect {
    for {key: name, value: entry} in result.cases {
      yield f"{py_quote(name)}: {entry.outcome} {py_dumps(entry.reason)?}" when entry.outcome != "passed"
    }
    if result.reason != null {
      yield "run: " + py_dumps(result.reason)?
    } else if result.child_status != 0 {
      yield f"runner exited {result.child_status}"
    }
  }
  let coverage = if outside_lane != 0 and result.coverage_complete {
    f"reduced ({outside_lane} tests outside the lane)"
  } else if result.coverage_complete {
    "complete"
  } else {
    let missing = result.coverage_reason ?? Coverage(kind: "", detail: "")
    "incomplete: " + py_dumps(reason_of(missing.kind, missing.detail))?
  }
  let tallies = [f"{outcome}={counts.get(outcome) ?? 0}" for outcome in OUTCOMES if (counts.get(outcome) ?? 0) > 0]
  let lines = [
    f"Selected scope: {verdict} ({result.selected.len()} cases; {result.runner})",
    "Results: " + (if tallies.is_empty() { "none reconciled" } else { tallies.join(", ") }),
    f"Child status: {result.child_status}",
    "Coverage: " + coverage,
    "Unresolved: " + (if unresolved.is_empty() { "none" } else { unresolved.join("; ") }),
    "Full: not run",
  ]
  Ok(lines.join("\n") + "\n")
}

# Files.

# `file` opened for reading without waiting for a writer, and its kind. A
# directory fails as Python's `os.fdopen` failed on it, naming the
# descriptor.
proc open_read(file: Path, nofollow: Bool) [fs, process, net, error] -> Result[Opened, Error] {
  let flags = if nofollow { ["nofollow"] } else { [] }
  let fd = unix.open_fd(file, nonblock: true, flags:) ?? { |cause| return Err(os_failure(cause, file.display())) }
  match unix.fd_stat(fd) {
    Ok(info) => {
      return Ok(Opened(fd:, kind: info.kind)) unless info.kind == "dir"
      let _ = unix.close_fd(fd)
      Err(ResultError.Os(f"[Errno 21] Is a directory: {fd}"))
    }
    Err(cause) => {
      let _ = unix.close_fd(fd)
      Err(os_failure(cause, null))
    }
  }
}

# At most `count` bytes from the descriptor `fd`.
proc read_count(fd: Int, count: Int) [process, net, error] -> Result[Bytes, Error] {
  var total = 0
  let chunks: List[Bytes] = collect {
    while total < count {
      let chunk = unix.read_fd(fd, count - total) ?? { |cause| return Err(os_failure(cause, null)) }
      break when chunk.is_empty()
      yield chunk
      total += chunk.len()
    }
  }
  Ok(bytes.concat(chunks))
}

# The first `limit + 1` bytes of the regular file `file`, which may not be a
# symbolic link; Python's `_regular_prefix`.
proc regular_prefix(file: Path, limit: Int, label: Str) [fs, process, net, error] -> Result[Bytes, Error] {
  let opened = open_read(file, true)?
  defer { let _ = unix.close_fd(opened.fd) }
  return Err(ResultError.Invalid(f"{label} must be a regular file")) unless opened.kind == "file"
  read_count(opened.fd, limit + 1)
}

## The selected case IDs in the JSON array at `file`, unchecked; Python's
## `_case_file`. The file must be a regular file of at most 16 MiB.
export proc case_file(file: Path) [fs, process, net, error] -> Result[List[Any], Error] {
  let opened = open_read(file, false)?
  defer { let _ = unix.close_fd(opened.fd) }
  ensure(opened.kind == "file", "selected case file must be a regular file")
  let data = read_count(opened.fd, EVENT_LIMIT + 1)?
  ensure(data.len() <= EVENT_LIMIT, "selected case file exceeds 16 MiB")
  let value = decode_json(utf8_text(data)?, true)?
  guard let values = value.require(List[Any]) else { return Err(ResultError.Invalid("selected case file must be a JSON array")) }
  Ok(values)
}

## The text of the event file `file`, a regular file of at most 16 MiB that
## is not a symbolic link; Python's `_event_file`.
export proc event_file(file: Path) [fs, process, net, error] -> Result[Str, Error] {
  let data = regular_prefix(file, EVENT_LIMIT, "event file")?
  ensure(data.len() <= EVENT_LIMIT, "event file exceeds 16 MiB")
  utf8_text(data)
}

# The fingerprint of a stat record.
type Stat = {atime_ns: Int, birth_ns: Int?, blksize: Int, blocks_512: Int, ctime_ns: Int, dev: Int, gid: Int, ino: Int, kind: Str, mode: Int, mtime_ns: Int, nlink: Int, rdev: Int, size: Int, uid: Int}

pure fingerprint_of(info: Stat) -> Fingerprint {
  Fingerprint(dev: info.dev, ino: info.ino, mode: info.mode, size: info.size, mtime_ns: info.mtime_ns, ctime_ns: info.ctime_ns)
}

## Opens the trace file `file` for `trace_read`: a regular file of at most
## 128 MiB that is not a symbolic link. Pass the result to `trace_read`,
## which closes it.
export proc trace_open(file: Path) [fs, process, net, error] -> Result[TraceFile, Error] {
  let opened = open_read(file, true)?
  let checked = try {
    let info = unix.fd_stat(opened.fd) ?? { |cause| return Err(os_failure(cause, null)) }
    ensure(opened.kind == "file", "trace file must be a regular file")
    ensure(info.size <= TRACE_LIMIT, "trace file exceeds 128 MiB")
    fingerprint_of(info)
  }
  match checked {
    Ok(before) => Ok(TraceFile(fd: opened.fd, file:, before:))
    Err(failure) => {
      let _ = unix.close_fd(opened.fd)
      Err(failure)
    }
  }
}

# The row of one trace record, checked against the records before it.
type TraceState = {last_event_id: Int, root_closed: Bool, summary_seen: Bool}

# Checks one trace row and returns the state after it.
pure trace_step(row: Map[Any], state: TraceState) -> Result[TraceState, Error] {
  if str_of(field(row, "type")) == "syscall.summary" {
    ensure(state.root_closed and ! state.summary_seen, "trace summary is out of order")
    ensure(! (["kind", "event_id", "parent_event_id", "payload", "depth"] |> any { |key| key in row }), "trace summary cannot also be an event")
    return Ok({...state, summary_seen: true})
  }
  ensure(! state.root_closed and ! state.summary_seen, "trace event follows its root exit")
  let identity = int_of(field(row, "event_id"))
  let kind = str_of(field(row, "kind"))
  let parent_value = field(row, "parent_event_id")
  let parent = int_of(parent_value)
  ensure(identity != null and identity == state.last_event_id + 1 and kind != null, "trace event IDs must be contiguous")
  let event_id = identity ?? 0
  let none_payload = payload_is_none(field(row, "payload"))
  var root_closed = state.root_closed
  if event_id == 1 {
    ensure(kind == "script.enter" and parent_value == null and int_of(field(row, "depth")) == 0 and none_payload, "trace root entry is unavailable")
  } else {
    let parent_known = parent != null and parent > 0 and parent < event_id
    ensure(parent_value == null or parent_known, "trace event parent is unavailable")
    if (kind ?? "") in PROCESS_KINDS {
      ensure(parent_known, "process trace parent is unavailable")
    }
    if kind == "script.exit" and parent == 1 {
      ensure(int_of(field(row, "depth")) == 0 and none_payload, "trace root exit is malformed")
      root_closed = true
    }
  }
  Ok(TraceState(last_event_id: event_id, root_closed:, summary_seen: state.summary_seen))
}

# Whether `value` is the object `{"type": "none"}`.
pure payload_is_none(value: Any) -> Bool {
  guard let object = object_of(value) else { return false }
  object.len() == 1 and str_of(field(object, "type")) == "none"
}

# The rows of an open trace file, after checking that its events are
# contiguous under one root entry and exit followed by one syscall summary.
proc trace_scan(trace: TraceFile) [fs, process, net, error] -> Result[List[Map[Any]], Error] {
  var state = TraceState(last_event_id: 0, root_closed: false, summary_seen: false)
  var buffer = b""
  var at_end = false
  var size = 0
  let rows: List[Map[Any]] = collect {
    while true {
      var newline = buffer.find(b"\n")
      while newline == null and buffer.len() <= TRACE_LINE_LIMIT and ! at_end {
        let chunk = unix.read_fd(trace.fd, TRACE_LINE_LIMIT) ?? { |cause| return Err(os_failure(cause, null)) }
        if chunk.is_empty() {
          at_end = true
        } else {
          newline = chunk.find(b"\n")
          newline = buffer.len() + newline when newline != null
          buffer = bytes.concat([buffer, chunk])
        }
      }
      break when buffer.is_empty() and at_end
      let take = if let position = newline { position + 1 } else { buffer.len() }
      let length = if take > TRACE_LINE_LIMIT + 1 { TRACE_LINE_LIMIT + 1 } else { take }
      let line = buffer[..length]
      buffer = buffer[length..]
      size += line.len()
      ensure(size <= TRACE_LIMIT, "trace file exceeds 128 MiB")
      ensure(line.len() <= TRACE_LINE_LIMIT, "trace record exceeds 1 MiB")
      ensure(line.ends_with(b"\n"), "truncated trace record")
      let text = utf8_text(line) ?? { |failure| return Err(ResultError.Invalid(f"malformed trace record: {failure.message}")) }
      let value = match decode_json(text, true) {
        Ok(value) => value
        Err(ResultError.Json {message}) => { return Err(ResultError.Invalid(f"malformed trace record: {message}")) }
        Err(failure) => { return Err(failure) }
      }
      guard let row = object_of(value) else { return Err(ResultError.Invalid("trace records must be objects")) }
      state = trace_step(row, state)?
      yield row
    }
  }
  ensure(size > 0, "empty trace file")
  ensure(state.summary_seen, "trace root exit or syscall summary is unavailable")
  Ok(rows)
}

## The rows of an open trace file, after checking that its events are
## contiguous under one root entry and exit followed by one syscall summary,
## and that the file did not change while it was read; Python's
## `trace_records`, which streamed them. A file that changed reports the
## change in place of what its new content broke. Closes the file.
export proc trace_read(trace: TraceFile) [fs, process, net, error] -> Result[List[Map[Any]], Error] {
  defer { let _ = unix.close_fd(trace.fd) }
  let scanned = trace_scan(trace)
  if let Err(ResultError.Os {..}) = scanned {
    return scanned
  }
  let after = unix.fd_stat(trace.fd) ?? { |cause| return Err(os_failure(cause, null)) }
  let current = fs.stat(trace.file, follow_symlinks: false) ?? { |cause| return Err(os_failure(cause, trace.file.display())) }
  ensure(fingerprint_of(after) == trace.before and fingerprint_of(current) == trace.before, "trace file changed during inspection")
  scanned
}

## The checked rows of the trace file `file`: `trace_open`, then
## `trace_read`.
export proc trace_records(file: Path) [fs, process, net, error] -> Result[List[Map[Any]], Error] {
  trace_read(trace_open(file)?)
}

## What Python's `cargo_diagnostics` printed for the Cargo JSON output at
## `file`: the rendered compiler messages, each cut to 4096 characters, at
## most 16, from at most the first 2 MiB of complete lines.
export proc cargo_diagnostics(file: Path) [fs, process, net, error] -> Result[Str, Error] {
  let read = regular_prefix(file, DIAGNOSTIC_LIMIT, "Cargo diagnostic file")?
  var truncated = read.len() > DIAGNOSTIC_LIMIT
  let data = read[..DIAGNOSTIC_LIMIT]
  var lines = data.split(b"\n")
  if lines.is_empty() {
    lines = [b""]
  }
  if ! lines[-1].is_empty() {
    lines = lines[..lines.len() - 1]
    truncated = true
  }
  var output = ""
  var count = 0
  for line in lines {
    continue unless line.starts_with(b"{")
    continue when (line.byte_at(1) ?? 1) == 0
    guard let text = line.utf8() else { continue }
    guard let value = decode_json(text, false, floats: false) else { continue }
    guard let record = object_of(value) else { continue }
    continue unless str_of(field(record, "reason")) == "compiler-message"
    let message = object_of(field(record, "message"))
    guard let rendered = str_of(field(message ?? {}, "rendered")) else { continue }
    output += rendered[..4096] + "\n"
    count += 1
    return Ok(output + "Cargo diagnostics limited to 16 messages\n") when count == 16
  }
  output += "Cargo diagnostic input limited to 2 MiB\n" when truncated
  Ok(output)
}

# The command line.

## One option of an `argparse` command line: its option strings, and its
## kind: `help`, `flag`, `text`, `int` or `choice`, with its `choices`.
export type ArgSpec = {strings: List[Str], kind: Str, choices: List[Str], required: Bool}

## What an `argparse` command line read: option values by their last option
## string, the flags given, the positional values, and whether help was
## asked for.
export type ArgValues = {values: Map[Str], flags: List[Str], positionals: List[Str], help: Bool}

## A command line that `argparse` refused; the message is its error.
export error UsageError = Refused

# How `argparse` classified one argument: `O` an option, `A` a value, `-`
# the `--` separator; for an option, its spec and explicit value.
type Classified = {pattern: Str, spec: Int, explicit: Str?, short: Bool}

# The option string of every spec, in declaration order, with its spec.
type OptionString = {text: Str, spec: Int}

# How `argparse`'s `_parse_optional` classifies `arg`.
pure classify(arg: Str, strings: List[OptionString]) -> Result[Classified, Error] {
  let value = Classified(pattern: "A", spec: -1, explicit: null, short: false)
  return Ok(value) unless arg.starts_with("-")
  for known in strings {
    return Ok(Classified(pattern: "O", spec: known.spec, explicit: null, short: false)) when known.text == arg
  }
  return Ok(value) when arg == "-"
  if "=" in arg {
    let parts = arg.split("=", maxsplit: 1)
    for known in strings {
      return Ok(Classified(pattern: "O", spec: known.spec, explicit: parts[1], short: false)) when known.text == parts[0]
    }
  }
  var found: List[Classified] = []
  var names = []
  if arg.starts_with("--") {
    let parts = arg.split("=", maxsplit: 1)
    let explicit: Str? = if parts.len() == 2 { parts[1] } else { null }
    for known in strings {
      if known.text.starts_with(parts[0]) {
        found += [Classified(pattern: "O", spec: known.spec, explicit:, short: false)]
        names += [known.text]
      }
    }
  } else {
    let short = arg.byte_slice(0, length: 2)
    for known in strings {
      if known.text == short {
        found += [Classified(pattern: "O", spec: known.spec, explicit: arg.byte_slice(2), short: true)]
        names += [known.text]
      } else if known.text.starts_with(arg) {
        found += [Classified(pattern: "O", spec: known.spec, explicit: null, short: false)]
        names += [known.text]
      }
    }
  }
  return Err(UsageError.Refused(f"ambiguous option: {arg} could match {names.join(", ")}")) when found.len() > 1
  return Ok(found[0]) when found.len() == 1
  return Ok(value) when rx"^-[0-9]+$|^-[0-9]*\.[0-9]+$".matches(arg) or " " in arg
  Ok(Classified(pattern: "O", spec: -1, explicit: null, short: false))
}

## `argv` read as Python's `argparse` reads it for the options `specs` and,
## when `positional` names one, a positional argument with `nargs="+"`.
## Long options may be abbreviated to a unique prefix. The failure is the
## error `argparse` reports.
export pure parse_argv(argv: List[Str], specs: List[ArgSpec], positional = "") -> Result[ArgValues, Error] {
  var strings: List[OptionString] = [
    OptionString(text:, spec: index)
    for index in range(specs.len())
    for text in specs[index].strings
  ]
  var separated = false
  let classes: List[Classified] = collect {
    for arg in argv {
      if separated {
        yield Classified(pattern: "A", spec: -1, explicit: null, short: false)
      } else if arg == "--" {
        yield Classified(pattern: "-", spec: -1, explicit: null, short: false)
        separated = true
      } else {
        yield classify(arg, strings)?
      }
    }
  }
  var values: Map[Str] = {}
  var flags = []
  var positionals = []
  var consumed = false
  var extras = []
  var seen = []
  var index = 0
  let count = argv.len()
  while index < count {
    let item = classes[index]
    if item.pattern != "O" {
      var end = index
      while end < count and classes[end].pattern != "O" {
        end += 1
      }
      let pieces = argv[index..end]
      let has_value = classes[index..end] |> any { .pattern == "A" }
      if positional != "" and ! consumed and has_value {
        var dropped = false
        for position in range(index, end) {
          if classes[position].pattern == "-" and ! dropped {
            dropped = true
            continue
          }
          positionals += [argv[position]]
        }
        consumed = true
      } else {
        extras += pieces
      }
      index = end
      continue
    }
    if item.spec < 0 {
      extras += [argv[index]]
      index += 1
      continue
    }
    let spec = specs[item.spec]
    let name = spec.strings.join("/")
    let key = spec.strings[-1]
    seen += [item.spec]
    if spec.kind == "help" or spec.kind == "flag" {
      if let extra = item.explicit {
        let chained = item.short and extra != "" and ! extra.starts_with("-")
        return Err(UsageError.Refused(f"argument {name}: ignored explicit argument {py_repr(extra)}")) unless chained
      }
      return Ok(ArgValues(values:, flags:, positionals:, help: true)) when spec.kind == "help"
      flags += [key] when ! (key in flags)
      index += 1
      continue
    }
    var value = ""
    if let extra = item.explicit {
      value = extra
      index += 1
    } else if index + 1 < count and classes[index + 1].pattern == "A" {
      value = argv[index + 1]
      index += 2
    } else if index + 2 < count and classes[index + 1].pattern == "-" and classes[index + 2].pattern == "A" {
      value = argv[index + 2]
      index += 3
    } else {
      return Err(UsageError.Refused(f"argument {name}: expected one argument"))
    }
    if spec.kind == "int" and py_int(value) == null {
      return Err(UsageError.Refused(f"argument {name}: invalid int value: {py_repr(value)}"))
    }
    if spec.kind == "choice" and ! (value in spec.choices) {
      let choices = [py_repr(choice) for choice in spec.choices].join(", ")
      return Err(UsageError.Refused(f"argument {name}: invalid choice: {py_repr(value)} (choose from {choices})"))
    }
    values[key] = value
  }
  let missing: List[Str] = collect {
    yield positional when positional != "" and ! consumed
    for spec_index in range(specs.len()) {
      let spec = specs[spec_index]
      yield spec.strings.join("/") when spec.required and ! (spec_index in seen)
    }
  }
  return Err(UsageError.Refused(f"the following arguments are required: {missing.join(", ")}")) unless missing.is_empty()
  return Err(UsageError.Refused(f"unrecognized arguments: {extras.join(" ")}")) unless extras.is_empty()
  Ok(ArgValues(values:, flags:, positionals:, help: false))
}

const SPECS = [
  ArgSpec(strings: ["-h", "--help"], kind: "help", choices: [], required: false),
  ArgSpec(strings: ["--runner"], kind: "choice", choices: ["xsht", "cargo"], required: true),
  ArgSpec(strings: ["--events"], kind: "text", choices: [], required: true),
  ArgSpec(strings: ["--cases-json"], kind: "text", choices: [], required: false),
  ArgSpec(strings: ["--outside-lane"], kind: "int", choices: [], required: false),
  ArgSpec(strings: ["--child-status"], kind: "int", choices: [], required: false),
  ArgSpec(strings: ["--discover-cargo"], kind: "flag", choices: [], required: false),
  ArgSpec(strings: ["--cargo-diagnostics"], kind: "flag", choices: [], required: false),
]

## The options of a command line, or the `argparse` error that refused it.
export pure parse_args(argv: List[Str]) -> Result[Options?, Error] {
  let read = parse_argv(argv, SPECS)?
  return Ok(null) when read.help
  let child_status: Int? = if let Ok(text) = read.values.get("--child-status") { py_int(text) } else { null }
  let cases_json: Str? = if let Ok(text) = read.values.get("--cases-json") { text } else { null }
  Ok(Options(
    runner: read.values.get("--runner") ?? "",
    events: read.values.get("--events") ?? "",
    cases_json:,
    outside_lane: py_int(read.values.get("--outside-lane") ?? "0") ?? 0,
    child_status:,
    discover_cargo: "--discover-cargo" in read.flags,
    cargo_diagnostics: "--cargo-diagnostics" in read.flags,
  ))
}

# The command line's work after its options were read.
proc run_options(options: Options) [fs, process, net, error] -> Result[CliOutcome, Error] {
  let events = fp"{py_path(options.events)}"
  if options.cargo_diagnostics {
    ensure(options.runner == "cargo" and options.cases_json == null and options.child_status == null and ! options.discover_cargo,
      "Cargo diagnostics cannot include execution results")
    return Ok(CliOutcome(stdout: cargo_diagnostics(events)?, stderr: "", status: 0))
  }
  if options.discover_cargo {
    ensure(options.runner == "cargo" and options.cases_json == null and options.child_status == null,
      "Cargo discovery cannot include execution results")
    let names = event_file(events)? |> discover_cargo(_)?
    return Ok(CliOutcome(stdout: names.join("\n") + "\n", stderr: "", status: 0))
  }
  ensure(options.cases_json != null and options.child_status != null, "result reconciliation requires a case file and child status")
  let status = options.child_status ?? 0
  let child_failed = status != 0 and status != 130 and (options.runner == "cargo" or status != 2)
  let chosen = try {
    let listed = case_file(fp"{py_path(options.cases_json ?? "")}")?
    ids_of(listed)?
  }
  let selected = chosen ?? { |failure|
    return Err(failure) unless status == 130 or child_failed
    let label = if status == 130 { "cancelled" } else { "failed" }
    return Ok(CliOutcome(stdout: "", stderr: f"Selected scope: {label}\nReason: {py_quote(failure.message)}\nCoverage: incomplete\nFull: not run\n",
      status: if status == 130 { 130 } else { 1 }))
  }
  var read_error: Coverage? = null
  let text = event_file(events) ?? { |failure|
    return Err(failure) unless status == 130 or child_failed
    read_error = Coverage(kind: "events_unavailable", detail: failure.message)
    ""
  }
  var result = if options.runner == "xsht" { reconcile_xsht(text, selected, status)? } else { reconcile_cargo(text, selected, status)? }
  if let missing = read_error {
    result = {...result, coverage_reason: missing}
  }
  ensure(options.outside_lane >= 0, "outside-lane count cannot be negative")
  Ok(CliOutcome(stdout: render_report(result, outside_lane: options.outside_lane)?, stderr: "", status: result.status))
}

## What Python's `main` wrote for the command line `argv`, and its exit
## status.
export proc cli_main(argv: List[Str]) [fs, process, net, error] -> CliOutcome {
  let parsed = parse_args(argv) ?? { |failure| return CliOutcome(stdout: "", stderr: f"{USAGE}results.xsh: error: {failure.message}\n", status: 2) }
  guard let options = parsed else { return CliOutcome(stdout: HELP, stderr: "", status: 0) }
  match run_options(options) {
    Ok(outcome) => outcome
    Err(failure) => CliOutcome(stdout: "", stderr: f"Selected scope: incomplete\nReason: {py_quote(failure.message)}\nFull: not run\n", status: 2)
  }
}
