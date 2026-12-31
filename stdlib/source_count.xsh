##! Physical line counts for classified source files.

## Counts partition the physical lines of one source or a collection.
export type Lines = {total: Int, code: Int, comment: Int, blank: Int, shebang: Int}

pure blank_line(data: Bytes, start: Int, end: Int) -> Bool {
  for index in range(start, end) {
    return false when (data.byte_at(index) ?? -1) not in [9, 11, 12, 13, 32]
  }
  true
}

## Count a preselected byte-oriented source without comment or shebang syntax,
## such as JSON. Strip a leading UTF-8 BOM and count a final unterminated line.
export pure plain(data: Bytes) -> Lines {
  var start = if data.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 }
  var blank = 0
  var total = 0
  while start < data.len() {
    let end = data.find(b"\n", start:) ?? data.len()
    if blank_line(data, start, end) { blank += 1 }
    total += 1
    start = end + 1
  }
  Lines(total:, code: total - blank, comment: 0, blank:, shebang: 0)
}

enum Quote { Single, Raw, Format, Triple, RawTriple, FormatTriple }
enum LineKind { Code, Comment, Blank, Shebang }
type Hole = {quote: Quote, depth: Int}
type LineState = {quote: Quote?, holes: List[Hole], kind: LineKind}
type Opener = {quote: Quote?, length: Int}

pure whitespace(byte: Int) -> Bool {
  byte in [9, 11, 12, 13, 32]
}

pure is_multiline(quote: Quote) -> Bool {
  quote in [Triple, RawTriple, FormatTriple]
}

pure is_raw(quote: Quote) -> Bool {
  quote in [Raw, RawTriple]
}

pure is_format(quote: Quote) -> Bool {
  quote in [Format, FormatTriple]
}

pure shebang(line: Bytes) -> Bool {
  return false unless line.starts_with(b"#!")
  var text = line[2..]
  if text.starts_with(b" ") { text = text[1..] }
  var length = 0
  if text.starts_with(b"/usr/bin/env -S xsh") { length = b"/usr/bin/env -S xsh".len() } else if text.starts_with(b"/usr/bin/env xsh") { length = b"/usr/bin/env xsh".len() } else if text.starts_with(b"/bin/xsh") { length = b"/bin/xsh".len() } else { return false }
  # loc accepts nonalphabetic suffixes, including interpreter versions.
  let following = text.byte_at(length) ?? 0
  !((following >= 65 and following <= 90) or (following >= 97 and following <= 122))
}

pure opener(text: Bytes) -> Opener {
  return {quote: RawTriple, length: 5} when text.starts_with(b"rx\"\"\"")
  return {quote: RawTriple, length: 4} when text.starts_with(b"r\"\"\"")
  return {quote: FormatTriple, length: 4} when text.starts_with(b"f\"\"\"")
  return {quote: Triple, length: 3} when text.starts_with(b"\"\"\"")
  return {quote: Format, length: 3} when text.starts_with(b"fp\"")
  return {quote: Raw, length: 3} when text.starts_with(b"rx\"")
  return {quote: Format, length: 2} when text.starts_with(b"f\"")
  return {quote: Raw, length: 2} when text.starts_with(b"r\"") or text.starts_with(b"e\"") or text.starts_with(b"g\"")
  return {quote: Single, length: 2} when text.starts_with(b"b\"") or text.starts_with(b"p\"")
  return {quote: Single, length: 1} when text.starts_with(b"\"")
  {quote: null, length: 0}
}

pure classify_xsh(data: Bytes, start: Int, end: Int, first: Bool, initial_quote: Quote?, initial_holes: List[Hole]) -> LineState {
  var left = start
  var right = end
  while left < right and whitespace(data.byte_at(left) ?? -1) { left += 1 }
  while right > left and whitespace(data.byte_at(right - 1) ?? -1) { right -= 1 }
  var quote = initial_quote
  var holes = initial_holes
  if left == right {
    if quote != null and !is_multiline(quote) { quote = null }
    return LineState(quote, holes, .Blank)
  }
  return LineState(quote, holes, .Shebang) when first and shebang(data[left..right])
  var has_code = false
  var position = left
  while position < right {
    let byte = data.byte_at(position) ?? -1
    if quote != null {
      has_code = true
      if is_format(quote) and byte == 123 {
        if data.byte_at(position + 1) == 123 { position += 2; continue }
        holes += [Hole(quote, 0)]
        quote = null
        position += 1
        continue
      }
      if !is_raw(quote) and byte == 92 { position += 2; continue }
      let close_end = if position + 3 < right { position + 3 } else { right }
      if byte == 34 and (!is_multiline(quote) or data[position..close_end] == b"\"\"\"") {
        position += if is_multiline(quote) { 3 } else { 1 }
        if is_multiline(quote) {
          while position < right and data.byte_at(position) == 34 { position += 1 }
        }
        quote = null
      } else { position += 1 }
      continue
    }
    if byte == 35 {
      if !holes.is_empty() and !is_multiline(holes[0].quote) { holes = []; quote = null }
      return LineState(quote, holes, if has_code { .Code } else { .Comment })
    }
    if !holes.is_empty() and byte in [123, 125] {
      let last = holes.len() - 1
      let hole = holes[last]
      if byte == 123 { holes[last] = Hole(hole.quote, hole.depth + 1) } else if hole.depth > 0 { holes[last] = Hole(hole.quote, hole.depth - 1) } else { holes = holes[..last]; quote = hole.quote }
      has_code = true
      position += 1
      continue
    }
    let opener_end = if position + 5 < right { position + 5 } else { right }
    let found = opener(data[position..opener_end])
    if found.quote != null {
      has_code = true
      if position == left or data.byte_at(position - 1) != 92 { quote = found.quote }
      position += found.length
      continue
    }
    if !whitespace(byte) { has_code = true }
    position += 1
  }
  if quote != null and !is_multiline(quote) and (is_raw(quote) or data.byte_at(right - 1) != 92) { quote = null }
  if !holes.is_empty() and !is_multiline(holes[0].quote) { holes = []; quote = null }
  LineState(quote, holes, if has_code { .Code } else { .Comment })
}

## Count preselected XSH source, including its comments, strings, and shebang.
export pure xsh(data: Bytes) -> Lines {
  var start = if data.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 }
  var quote: Quote? = null
  var holes: List[Hole] = []
  var total = 0
  var code = 0
  var comment = 0
  var blank = 0
  var shebangs = 0
  while start < data.len() {
    let end = data.find(b"\n", start:) ?? data.len()
    let state = classify_xsh(data, start, end, total == 0, quote, holes)
    quote = state.quote
    holes = state.holes
    match state.kind {
      Code => { code += 1 }
      Comment => { comment += 1 }
      Blank => { blank += 1 }
      Shebang => { shebangs += 1 }
    }
    total += 1
    start = end + 1
  }
  Lines(total:, code:, comment:, blank:, shebang: shebangs)
}
