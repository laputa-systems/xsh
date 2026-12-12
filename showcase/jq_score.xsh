##! jq_score: test-file parsing and value comparison for showcase/jq-score.xsh.
##!
##! The scoreboard runs showcase/jq.xsh against jq's upstream tests/jq.test the
##! way jq's own `--run-tests` (src/jq_test.c) does: outputs are compared by value
##! (`jv_equal`), so `19.0` equals `19` and object key order is ignored. This
##! module holds the pure parts so native tests can call them. It reproduces the
##! Python scoreboard it replaced (showcase/tests/jq-score.py), including Python's
##! `str.splitlines`, `str.strip`, `json.loads` (NaN, Infinity and integers past
##! 64 bits are values, a repeated key keeps its last value) and `repr` of a list
##! of strings, because those decide which cases pass and what the report prints.

## One case of a jq.test file. `line` is the 1-based line of the program;
## `fail_mode` is null, "msg" (`%%FAIL`) or "ignore" (`%%FAIL IGNORE MSG`).
export type Case = {line: Int, fail_mode: Str?, program: Str, input: Str, expected: List[Str]}

type Parsed = {value: Any, next: Int}

error ScoreJson = Syntax

pure syntax(message: Str) -> ScoreJson {
  .Syntax(message)
}

## Python's `str.splitlines()`: every line boundary Python knows ends a line,
## CRLF counts once, and a final boundary adds no empty line.
export pure split_lines(text: Str) -> List[Str] {
  var flat = text.replace("\r\n", with: "\n")

  for separator in ["\r", "\u{b}", "\u{c}", "\u{1c}", "\u{1d}", "\u{1e}", "\u{85}", "\u{2028}", "\u{2029}"] {
    flat = flat.replace(separator, with: "\n")
  }

  let pieces = flat.split("\n")

  return pieces[..pieces.len() - 1] when pieces[-1] == ""

  pieces
}

## Python's `str.strip()`. `Str.trim` removes Unicode White_Space; Python's
## `isspace` also counts the separators U+001C to U+001F.
export pure strip(text: Str) -> Str {
  var rest = text.trim()

  while true {
    let first = rest.byte_at(0) ?? -1
    let last = rest.byte_at(rest.byte_len() - 1) ?? -1

    if first >= 28 and first <= 31 {
      rest = rest.byte_slice(1).trim()
    } else if last >= 28 and last <= 31 {
      rest = rest.byte_slice(0, length: rest.byte_len() - 1).trim()
    } else {
      return rest
    }
  }

  rest
}

pure skipped(line: Str) -> Bool {
  let bare = strip(line)
  bare == "" or bare.starts_with("#")
}

## Parse a jq.test file: blank and `#` lines separate cases; a case is an optional
## `%%FAIL` or `%%FAIL IGNORE MSG` line, the program, the input (for a failure
## case, the expected message), then expected output lines up to the next blank
## or comment line. A program on the last line, with no input line, is dropped.
export pure parse_tests(text: Str) -> List[Case] {
  let lines = split_lines(text)
  let n = lines.len()
  var i = 0

  let cases: List[Case] = collect {
    while i < n {
      let line = lines[i]

      if skipped(line) {
        i += 1
        continue
      }

      var fail_mode: Str? = null
      let marker = strip(line)

      if marker == "%%FAIL" or marker == "%%FAIL IGNORE MSG" {
        fail_mode = if "IGNORE" in line { "ignore" } else { "msg" }
        i += 1
      }

      break when i >= n

      let program_line = i + 1
      let program = lines[i]
      i += 1

      break when i >= n

      let input = lines[i]
      i += 1
      var expected = []

      while i < n and strip(lines[i]) != "" and ! strip(lines[i]).starts_with("#") {
        expected += [lines[i]]
        i += 1
      }

      yield Case(line: program_line, fail_mode:, program:, input:, expected:)
    }
  }

  cases
}

# ---------------------------------------------------------------------------
# Python's json.loads, as far as the comparison can tell: whitespace is
# space, tab, LF and CR; NaN, Infinity and -Infinity are numbers; every number
# becomes a Float, because jv_equal compares numbers as floats anyway; a
# repeated object key keeps its last value. String tokens go to native
# json.decode, which rejects what Python rejects except a lone surrogate escape
# (which Python accepts; such a line is compared as text).
# ---------------------------------------------------------------------------
pure skip_space(s: Str, pos: Int) -> Int {
  var p = pos

  while true {
    let b = s.byte_at(p) ?? -1

    if b == 32 or b == 9 or b == 10 or b == 13 {
      p += 1
    } else {
      return p
    }
  }

  p
}

pure is_digit(b: Int) -> Bool {
  b >= 48 and b <= 57
}

pure digits_end(s: Str, pos: Int) -> Int {
  var p = pos

  while is_digit(s.byte_at(p) ?? -1) {
    p += 1
  }

  p
}

# `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?` at `pos`, as Python's scanner
# reads it: an incomplete fraction or exponent is left for the caller to reject.
pure parse_number(s: Str, pos: Int) -> Result[Parsed] {
  var p = pos

  p += 1 when (s.byte_at(p) ?? -1) == 45

  let lead = s.byte_at(p) ?? -1

  return Err(syntax("Expecting value")) unless is_digit(lead)

  p = if lead == 48 { p + 1 } else { digits_end(s, p) }

  if (s.byte_at(p) ?? -1) == 46 and is_digit(s.byte_at(p + 1) ?? -1) {
    p = digits_end(s, p + 1)
  }

  let e = s.byte_at(p) ?? -1

  if e == 101 or e == 69 {
    var q = p + 1
    let sign = s.byte_at(q) ?? -1

    q += 1 when sign == 43 or sign == 45

    if is_digit(s.byte_at(q) ?? -1) {
      p = digits_end(s, q)
    }
  }

  let value: Any = s.byte_slice(pos, length: p - pos) as Float
  Ok(Parsed(value:, next: p))
}

pure string_end(s: Str, pos: Int) -> Result[Int] {
  var p = pos + 1

  while true {
    let b = s.byte_at(p) ?? -1

    return Err(syntax("Unterminated string")) when b == -1

    if b == 92 {
      p += 2
    } else if b == 34 {
      return Ok(p + 1)
    } else {
      p += 1
    }
  }

  Err(syntax("Unterminated string"))
}

pure parse_string(s: Str, pos: Int) -> Result[Str] {
  let end = string_end(s, pos)?
  json.decode(s.byte_slice(pos, length: end - pos))?.require()
}

pure literal(s: Str, pos: Int, word: Str, value: Any) -> Result[Parsed] {
  return Err(syntax("Expecting value")) unless s.byte_slice(pos).starts_with(word)

  Ok(Parsed(value:, next: pos + word.byte_len()))
}

pure parse_value(s: Str, pos: Int) -> Result[Parsed] {
  let b = s.byte_at(pos) ?? -1

  return parse_object(s, pos) when b == 123

  return parse_array(s, pos) when b == 91

  if b == 34 {
    let text: Any = parse_string(s, pos)?
    return Ok(Parsed(value: text, next: string_end(s, pos)?))
  }

  return literal(s, pos, "null", null) when b == 110

  return literal(s, pos, "true", true) when b == 116

  return literal(s, pos, "false", false) when b == 102

  return literal(s, pos, "NaN", "NaN" as Float) when b == 78

  return literal(s, pos, "Infinity", "Infinity" as Float) when b == 73

  if b == 45 and (s.byte_at(pos + 1) ?? -1) == 73 {
    return literal(s, pos, "-Infinity", "-Infinity" as Float)
  }

  parse_number(s, pos)
}

pure parse_array(s: Str, pos: Int) -> Result[Parsed] {
  var p = skip_space(s, pos + 1)
  var items: List[Any] = []

  if (s.byte_at(p) ?? -1) == 93 {
    let empty: Any = items
    return Ok(Parsed(value: empty, next: p + 1))
  }

  while true {
    let item: Parsed = parse_value(s, p)?
    items += [item.value]
    p = skip_space(s, item.next)
    let b = s.byte_at(p) ?? -1

    if b == 44 {
      p = skip_space(s, p + 1)
    } else if b == 93 {
      let list: Any = items
      return Ok(Parsed(value: list, next: p + 1))
    } else {
      return Err(syntax("Expecting ',' delimiter"))
    }
  }

  Err(syntax("Expecting ',' delimiter"))
}

pure parse_object(s: Str, pos: Int) -> Result[Parsed] {
  var p = skip_space(s, pos + 1)
  var fields: Map[Any] = {}

  if (s.byte_at(p) ?? -1) == 125 {
    let empty: Any = fields
    return Ok(Parsed(value: empty, next: p + 1))
  }

  while true {
    return Err(syntax("Expecting property name enclosed in double quotes")) when (s.byte_at(p) ?? -1) != 34

    let key = parse_string(s, p)?
    p = skip_space(s, string_end(s, p)?)

    return Err(syntax("Expecting ':' delimiter")) when (s.byte_at(p) ?? -1) != 58

    let field: Parsed = parse_value(s, skip_space(s, p + 1))?
    fields[key] = field.value
    p = skip_space(s, field.next)
    let b = s.byte_at(p) ?? -1

    if b == 44 {
      p = skip_space(s, p + 1)
    } else if b == 125 {
      let object: Any = fields
      return Ok(Parsed(value: object, next: p + 1))
    } else {
      return Err(syntax("Expecting ',' delimiter"))
    }
  }

  Err(syntax("Expecting ',' delimiter"))
}

## Decode one JSON document as Python's json.loads does.
export pure loads(text: Str) -> Result[Any, Error] {
  let parsed: Parsed = parse_value(text, skip_space(text, 0))?

  return Err(syntax("Extra data")) when skip_space(text, parsed.next) != text.byte_len()

  Ok(parsed.value)
}

pure number(value: Any) -> Float? {
  match value {
    i is Int => i.float()
    f is Float => f
    else => null
  }
}

## jq's jv_equal over decoded values: a boolean equals only the same boolean,
## numbers compare as floats (so 19.0 == 19 and NaN equals nothing), arrays by
## position and objects by key set, ignoring key order.
export pure jv_equal(a: Any, b: Any) -> Bool {
  if a is Bool or b is Bool {
    return if let [x is Bool, y is Bool] = [a, b] { x == y } else { false }
  }

  let x = number(a)
  let y = number(b)

  return x == y when x != null and y != null

  match [a, b] {
    [xs is List[Any], ys is List[Any]] => {
      return false when xs.len() != ys.len()

      for i in range(xs.len()) {
        return false unless jv_equal(xs[i], ys[i])
      }

      true
    }
    [xm is Map[Any], ym is Map[Any]] => {
      return false when xm.keys() != ym.keys()

      for {key, value} in xm {
        return false unless jv_equal(value, ym.get(key) ?? null)
      }

      true
    }
    [xs is Str, ys is Str] => xs == ys
    [_ is Null, _ is Null] => true
    else => false
  }
}

## Compare one actual output line with one expected line: by value when both
## decode, otherwise as text (raw `-r` output or a non-JSON expectation).
export pure line_matches(actual: Str, expected: Str) -> Bool {
  if let [Ok(a), Ok(e)] = [loads(actual), loads(expected)] {
    jv_equal(a, e)
  } else {
    actual == expected
  }
}

## A passing non-failure case has as many output lines as expected lines, each
## matching in order.
export pure outputs_match(actual: List[Str], expected: List[Str]) -> Bool {
  return false when actual.len() != expected.len()

  for i in range(actual.len()) {
    return false unless line_matches(actual[i], expected[i])
  }

  true
}

# ---------------------------------------------------------------------------
# Python's repr() of a list of strings, for the `want` and `got` report lines.
# ---------------------------------------------------------------------------
pure hex(value: Int, width: Int) -> Str {
  let digits = "0123456789abcdef"
  var rest = value
  var text = ""

  while rest > 0 or text.byte_len() < width {
    text = digits.byte_slice(rest % 16, length: 1) + text
    rest = rest / 16
  }

  text
}

# Python's str.isprintable() is false for the categories Cc, Cf, Cs, Co, Cn,
# Zl, Zp and Zs other than the space. This table covers the control, format,
# separator and private-use characters and the noncharacters; other unassigned
# code points print as themselves.
pure printable(cp: Int) -> Bool {
  return cp >= 32 and cp < 127 when cp < 128

  let hidden = [
    [128, 160],
    [173, 173],
    [1536, 1541],
    [1564, 1564],
    [1757, 1757],
    [1807, 1807],
    [2192, 2193],
    [2274, 2274],
    [5760, 5760],
    [6158, 6158],
    [8192, 8207],
    [8232, 8239],
    [8287, 8292],
    [8294, 8303],
    [12288, 12288],
    [57344, 63743],
    [64976, 65007],
    [65279, 65279],
    [65529, 65531],
    [69821, 69821],
    [69837, 69837],
    [78896, 78911],
    [113824, 113827],
    [119155, 119162],
    [917505, 917505],
    [917536, 917631],
    [983040, 1114111],
  ]

  for range_ in hidden {
    return false when cp >= range_[0] and cp <= range_[1]
  }

  cp.bit_and(65535) < 65534
}

type CodePoint = {value: Int, size: Int}

pure code_point_at(s: Str, pos: Int) -> CodePoint {
  let lead = s.byte_at(pos) ?? 0

  return CodePoint(value: lead, size: 1) when lead < 128

  let size = if lead >= 240 { 4 } else if lead >= 224 { 3 } else { 2 }
  var value = lead.bit_and(if size == 4 { 7 } else if size == 3 { 15 } else { 31 })

  for k in range(1, size) {
    value = value * 64 + (s.byte_at(pos + k) ?? 128).bit_and(63)
  }

  CodePoint(value:, size:)
}

## Python's `repr` of a string: single quotes unless only a single quote occurs,
## with `\\`, `\t`, `\n`, `\r` and `\x`, `\u` or `\U` escapes for unprintable characters.
export pure py_repr(s: Str) -> Str {
  let quote = if "'" in s and "\"" not in s { "\"" } else { "'" }
  var out = quote
  var p = 0

  while p < s.byte_len() {
    let cp = code_point_at(s, p)
    let ch = s.byte_slice(p, length: cp.size)

    out += if ch == "\\" or ch == quote {
      "\\" + ch
    } else if ch == "\t" {
      "\\t"
    } else if ch == "\n" {
      "\\n"
    } else if ch == "\r" {
      "\\r"
    } else if printable(cp.value) {
      ch
    } else if cp.value < 256 {
      "\\x" + hex(cp.value, 2)
    } else if cp.value < 65536 {
      "\\u" + hex(cp.value, 4)
    } else {
      "\\U" + hex(cp.value, 8)
    }

    p += cp.size
  }

  out + quote
}

## Python's `repr` of a list of strings, as `print(f"{items}")` writes it.
export pure py_repr_list(items: List[Str]) -> Str {
  "[" + [py_repr(item) for item in items].join(", ") + "]"
}
