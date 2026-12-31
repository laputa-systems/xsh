##! Bounded record search over byte streams.

## One half-open byte range in a record.
export type Span = {start: Int, end: Int}
## A matching record with its original terminator. first_nul is the absolute
## offset of the first NUL in the chunks read so far, including the current chunk.
export type Match = {line: Bytes, line_number: Int, absolute_offset: Int, spans: List[Span], first_nul: Int?}
## A compiled search with either literal byte patterns or a Unicode regular expression.
export enum Matcher { Fixed(List[Bytes]), Regular(Regex) }
## An input is unsupported or exceeds the record bound.
export error SearchError = Unsupported | Limit

const MAX_LINE = 8388608

pure escape_literal(pattern: Str) -> Str {
  var result = ""
  for char in pattern {
    if char in "\\.^$|?*+()[]{}" { result += "\\" }
    result += char
  }
  result
}

## Compile ordered patterns once. Case-sensitive fixed matching accepts arbitrary bytes;
## regular expressions and fixed matching with modifiers require UTF-8 input.
export proc compile(patterns: List[Str], fixed = false, insensitive = false, word = false, whole = false) -> Result[Matcher, Error] {
  if patterns.is_empty() { return Err(SearchError.Unsupported("at least one pattern is required")) }
  for pattern in patterns {
    if "\n" in pattern { return Err(SearchError.Unsupported("multiline patterns are unsupported")) }
    if !fixed and [part for part in ["(?=", "(?!", "(?<=", "(?<!"] if part in pattern].len() > 0 {
      return Err(SearchError.Unsupported("look-around is unsupported"))
    }
  }
  if fixed and !insensitive and !word and !whole { return Ok(Fixed([bytes.from_text(p) for p in patterns])) }
  let alternatives = [if fixed { escape_literal(p) } else { p } for p in patterns]
  let base = f"(?:{alternatives.join(separator: "|")})"
  let with_word = if word { f"\\b{base}\\b" } else { base }
  let with_line = if whole { f"^{with_word}$" } else { with_word }
  let expression = if insensitive { f"(?i:{with_line})" } else { with_line }
  Ok(Regular(regex.compile(expression)?))
}

pure fixed_spans(line: Bytes, patterns: List[Bytes], first_only: Bool) -> List[Span] {
  var spans: List[Span] = []
  var offset = 0
  while offset <= line.len() {
    var first: Int? = null
    var length = 0
    for pattern in patterns {
      if let at = line.find(pattern, start: offset) {
        if first == null or at < first {
          first = at
          length = pattern.len()
        }
      }
    }
    if let start = first {
      spans = spans.push(Span(start: start, end: start + length))
      if first_only { return spans }
      offset = start + (if length == 0 { 1 } else { length })
    } else {
      break
    }
  }
  spans
}

pure spans_for(matcher: Matcher, line: Bytes, first_only: Bool) -> Result[List[Span], Error] {
  match matcher {
    Fixed(patterns) => Ok(fixed_spans(line, patterns, first_only))
    Regular(expression) => {
      let text = line.utf8()?
      let spans = [Span(start: item.start, end: item.end) for item in expression.find(text)]
      Ok(if first_only and !spans.is_empty() { spans[0..1] } else { spans })
    }
  }
}

pure validate(line: Bytes, text: Bool) -> Result[Unit, Error] {
  if line.len() > MAX_LINE { return Err(SearchError.Limit("search line exceeds 8 MiB")) }
  if !text and line.find(b"\0") != null { return Err(SearchError.Unsupported("binary input requires --text")) }
  Ok()
}

## Yield selected lines with half-open line-relative byte spans and absolute byte offsets.
## Lines retain their terminator; a final unterminated line is yielded unchanged.
## NUL is rejected unless text is true; invert selects nonmatching lines with no spans.
## first_only returns one span per matching line. Lines over 8 MiB return SearchError.Limit.
export stream matches(chunks: Stream[Bytes], matcher: Matcher, text = false, invert = false, first_only = false) [error] -> Stream[Match] {
  var pending = b""
  var scanned = 0
  var line_number = 1
  var offset = 0
  var first_nul: Int? = null
  for chunk in chunks {
    if first_nul == null {
      if let index = chunk.find(b"\0") { first_nul = offset + pending.len() + index }
    }
    pending = bytes.concat([pending, chunk])
    var start = 0
    for index in range(scanned, pending.len()) {
      if pending.byte_at(index) == 10 {
        let content = pending[start..index]
        validate(content, text)?
        let spans = spans_for(matcher, content, first_only)?
        let line = pending[start..index + 1]
        if spans.is_empty() == invert { yield Match(line: line, line_number: line_number, absolute_offset: offset, spans: spans, first_nul: first_nul) }
        line_number += 1
        offset += line.len()
        start = index + 1
      }
    }
    pending = pending[start..]
    scanned = pending.len()
    validate(pending, text)?
  }
  if !pending.is_empty() {
    validate(pending, text)?
    let spans = spans_for(matcher, pending, first_only)?
    if spans.is_empty() == invert { yield Match(line: pending, line_number: line_number, absolute_offset: offset, spans: spans, first_nul: first_nul) }
  }
}
