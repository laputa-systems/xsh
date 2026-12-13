##! The Python str and bytes operations the judge's text follows: str.strip, str.rstrip and
##! str.splitlines with Python's whitespace and line boundaries, code point offsets for str.find, and
##! bytes.decode(errors="replace").

const LEADING = rx"^[\t\n\x0b\x0c\r\x1c-\x1f \x{85}\x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}]+"
const TRAILING = rx"[\t\n\x0b\x0c\r\x1c-\x1f \x{85}\x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}]+$"
const BOUNDARY = rx"\r\n|[\n\r\x0b\x0c\x1c\x1d\x1e\x{85}\x{2028}\x{2029}]"
const REPLACEMENT = "\u{fffd}"
const HEX = "0123456789abcdef"

## str.strip().
export pure strip(text: Str) -> Str {
  TRAILING.replace(LEADING.replace(text, with: ""), with: "")
}

## str.rstrip().
export pure rstrip(text: Str) -> Str {
  TRAILING.replace(text, with: "")
}

## str.splitlines().
export pure splitlines(text: Str) -> List[Str] {
  let lines = BOUNDARY.replace(text, with: "\n").split("\n")
  if lines[-1].is_empty() { lines[..-1] } else { lines }
}

## str.find(needle) as a code point offset, -1 when absent.
export pure find(text: Str, needle: Str) -> Int {
  if let offset = text.find(needle) {
    text.byte_slice(0, length: offset).count_chars()
  } else {
    -1
  }
}

pure continuation(data: Bytes, at: Int, low: Int, high: Int) -> Bool {
  guard let value = data.byte_at(at) else {
    return false
  }
  value >= low and value <= high
}

pure sequence_length(data: Bytes, at: Int) -> Int {
  let lead = data.byte_at(at) ?? 0
  return 1 when lead < 128
  if lead >= 194 and lead <= 223 {
    return if continuation(data, at + 1, 128, 191) { 2 } else { 0 }
  }
  if lead >= 224 and lead <= 239 {
    let low = if lead == 224 { 160 } else { 128 }
    let high = if lead == 237 { 159 } else { 191 }
    guard continuation(data, at + 1, low, high) else {
      return 0
    }
    return if continuation(data, at + 2, 128, 191) { 3 } else { -2 }
  }
  if lead >= 240 and lead <= 244 {
    let low = if lead == 240 { 144 } else { 128 }
    let high = if lead == 244 { 143 } else { 191 }
    guard continuation(data, at + 1, low, high) else {
      return 0
    }
    guard continuation(data, at + 2, 128, 191) else {
      return -2
    }
    return if continuation(data, at + 3, 128, 191) { 4 } else { -3 }
  }
  0
}

## repr(str) for text whose only unprintable characters are ASCII controls, which it escapes as Python does.
export pure repr(text: Str) -> Result[Str, Error] {
  let quote = if "'" in text and !("\"" in text) { "\"" } else { "'" }
  var body = text.replace("\\", with: "\\\\").replace(quote, with: "\\" + quote)
  body = body.replace("\t", with: "\\t").replace("\n", with: "\\n").replace("\r", with: "\\r")
  for code in [@[index for index in range(32)], 127] {
    continue when code == 9 or code == 10 or code == 13
    let control = bytes.from_ints([code])? as Str
    body = body.replace(control, with: "\\x" + HEX.byte_slice(code / 16, length: 1) + HEX.byte_slice(code % 16, length: 1))
  }
  Ok(quote + body + quote)
}

## bytes.decode("utf-8", errors="replace"): each maximal invalid subpart becomes one U+FFFD.
export pure decode_replace(data: Bytes) -> Result[Str, Error] {
  if let Ok(text) = data.utf8() {
    return Ok(text)
  }
  var text = ""
  var start = 0
  var at = 0
  while at < data.len() {
    let length = sequence_length(data, at)
    if length > 0 {
      at += length
      continue
    }
    text += data.slice(start, length: at - start) as Str + REPLACEMENT
    at += if length == 0 { 1 } else { -length }
    start = at
  }
  Ok(text + data.slice(start, length: at - start) as Str)
}
