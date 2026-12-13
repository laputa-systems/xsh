##! Python's json.dumps(value, indent=2) for JSON assembled in insertion order: json.encode sorts record
##! keys, so ordered objects are joined from encoded members, then laid out as Python lays them out,
##! with non-ASCII text escaped as ensure_ascii does.

const HEX = "0123456789abcdef"
const QUOTE = 34
const BACKSLASH = 92

## One object member whose value is already JSON text.
export type Member = {key: Str, value: Str}

## A compact JSON object holding the members in their given order.
export pure object(members: List[Member]) -> Result[Str, Error] {
  Ok("{" + [f"{json.encode(member.key)?}: {member.value}" for member in members].join(", ") + "}")
}

## A compact JSON array of items that are already JSON text.
export pure array(items: List[Str]) -> Str {
  "[" + items.join(", ") + "]"
}

pure pad(depth: Int) -> Str {
  ["  " for _ in range(depth)].join("")
}

pure hex4(value: Int) -> Str {
  let digits = [HEX.byte_slice(value / 4096 % 16, length: 1), HEX.byte_slice(value / 256 % 16, length: 1), HEX.byte_slice(value / 16 % 16, length: 1), HEX.byte_slice(value % 16, length: 1)]
  "\\u" + digits.join("")
}

pure escaped(point: Int) -> Str {
  return hex4(point) when point < 65536
  let offset = point - 65536
  hex4(55296 + offset / 1024) + hex4(56320 + offset % 1024)
}

## A JSON string token with every non-ASCII code point written as a \\uXXXX escape.
export pure ascii(token: Str) -> Str {
  return token when token.byte_len() == token.count_chars()
  var start = 0
  var at = 0
  let size = token.byte_len()
  let parts: List[Str] = collect {
    while at < size {
      let lead = token.byte_at(at) ?? 0
      if lead < 128 {
        at += 1
        continue
      }
      yield token.byte_slice(start, length: at - start)
      let length = if lead >= 240 { 4 } else if lead >= 224 { 3 } else { 2 }
      var point = if length == 4 { lead % 8 } else if length == 3 { lead % 16 } else { lead % 32 }
      for offset in range(length - 1) {
        point = point * 64 + (token.byte_at(at + 1 + offset) ?? 0) % 64
      }
      yield escaped(point)
      at += length
      start = at
    }
    yield token.byte_slice(start, length: size - start)
  }
  parts.join("")
}

pure string_end(text: Str, open: Int) -> Result[Int, Error] {
  var from = open + 1
  while true {
    guard let quote = text.find("\"", start: from) else {
      fail "unterminated JSON string"
    }
    var slashes = 0
    while quote - slashes - 1 > open and text.byte_at(quote - slashes - 1) == BACKSLASH {
      slashes += 1
    }
    return Ok(quote + 1) when slashes % 2 == 0
    from = quote + 1
  }
  fail "unterminated JSON string"
}

pure blank(byte: Int) -> Bool {
  byte == 32 or byte == 9 or byte == 10 or byte == 13
}

pure next_solid(text: Str, from: Int) -> Int {
  var at = from
  while at < text.byte_len() and blank(text.byte_at(at) ?? 0) {
    at += 1
  }
  at
}

## JSON text laid out as Python's json.dumps(..., indent=2) writes it, keys in the order the text holds them.
export pure indented(text: Str) -> Result[Str, Error] {
  var depth = 0
  var at = 0
  let size = text.byte_len()
  let parts: List[Str] = collect {
    while at < size {
      let byte = text.byte_at(at) ?? 0
      let mark = text.byte_slice(at, length: 1)
      if byte == QUOTE {
        let end = string_end(text, at)?
        yield ascii(text.byte_slice(at, length: end - at))
        at = end
      } else if mark == "{" or mark == "[" {
        let after = next_solid(text, at + 1)
        let close = if mark == "{" { "}" } else { "]" }
        if after < size and text.byte_slice(after, length: 1) == close {
          yield mark + close
          at = after + 1
        } else {
          depth += 1
          yield mark + "\n" + pad(depth)
          at += 1
        }
      } else if mark == "}" or mark == "]" {
        depth -= 1
        yield "\n" + pad(depth) + mark
        at += 1
      } else if mark == "," {
        yield ",\n" + pad(depth)
        at = next_solid(text, at + 1)
      } else if mark == ":" {
        yield ": "
        at = next_solid(text, at + 1)
      } else if blank(byte) {
        at += 1
      } else {
        var end = at
        while end < size and ! blank(text.byte_at(end) ?? 0) and text.byte_slice(end, length: 1) not in [
          ",",
          "}",
          "]",
          ":",
        ] {
          end += 1
        }

        yield text.byte_slice(at, length: end - at)
        at = end
      }
    }
  }
  Ok(parts.join(""))
}
