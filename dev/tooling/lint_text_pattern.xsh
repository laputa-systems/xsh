##! Match the two positional text idioms over lexer-owned statement tokens.

type Token = {tag: Str, start: Int, end: Int}
type Split = {name: Str, separator: List[Token]}
## One statement and its checked split candidate, if any.
export type Statement = {start: Int, end: Int, tokens: List[Token], split: Split?}
type Advice = {split: Bool, start: Int, end: Int, detail: Str}

pure spelling(source: Str, token: Token) -> Str {
  source.byte_slice(token.start, length: token.end - token.start)
}

pure plain_literal(source: Str, token: Token) -> Str? {
  guard token.tag == "String" else { return null }
  let text = spelling(source, token)
  if text.byte_len() < 3 or !text.starts_with("\"") or !text.ends_with("\"") or "\\" in text {
    return null
  }
  let inner = text.byte_slice(1, length: text.byte_len() - 2)
  if "\"" in inner or "{" in inner or "}" in inner { null } else { inner }
}

pure decimal(text: Str) -> Result[Int, Error] {
  if rx"^[0-9]+$".matches(text) { text.parse_int() } else { Err(error.failure("not decimal")) }
}

pure tags(tokens: List[Token], at: Int, expected: List[Str]) -> Bool {
  return false when at + expected.len() > tokens.len()
  var offset = 0
  for tag in expected {
    guard tokens[at + offset].tag == tag else { return false }
    offset += 1
  }
  true
}

pure split_advice(source: Str, statement: Statement, statements: List[Statement], first_later: Int) -> Advice? {
  guard let split = statement.split else { return null }
  return null when split.separator.len() != 1
  guard let delimiter = plain_literal(source, split.separator[0]) else { return null }
  var largest = -1
  var first = null
  var distinct = false
  for later in range(first_later, statements.len()) {
    let next = statements[later]
    for at in range(if next.tokens.len() >= 4 { next.tokens.len() - 3 } else { 0 }) {
      if !tags(next.tokens, at, ["Ident", "LBracket", "Int", "RBracket"]) or spelling(source, next.tokens[at]) != split.name {
        continue
      }
      if let Ok(position) = decimal(spelling(source, next.tokens[at + 2])) {
        guard position >= 0 else { continue }
        if let initial = first {
          distinct = true when initial != position
        } else {
          first = position
        }
        largest = position when largest < position
      }
    }
  }
  return null unless distinct
  let alphabet = "abcdefghijklmnopqrstuvwxyz"
  let holes = [f"{"{"}{alphabet.byte_slice(pos % 26, length: 1)}{"}"}" for pos in range(largest + 1)]
  {
    split: true,
    start: statement.start,
    end: statement.end,
    detail: f"`{split.name}[N]` is read below; consider `if let f\"{holes.join(delimiter)}\" = ...`",
  }
}

pure prefix_advice(source: Str, tokens: List[Token]) -> List[Advice] {
  collect {
    var depth = 0
    for at in range(if tokens.len() >= 6 { tokens.len() - 5 } else { 0 }) {
      let tag = tokens[at].tag
      if tag == "LBrace" or tag == "DollarLBrace" { depth += 1 }
      if tag == "RBrace" and depth > 0 { depth -= 1 }
      if depth != 0 or !tags(tokens, at, ["Ident", "Dot", "Ident", "LParen", "String", "RParen"]) { continue }
      if spelling(source, tokens[at + 2]) != "starts_with" or (at > 0 and tokens[at - 1].tag == "Dot") { continue }
      guard let prefix = plain_literal(source, tokens[at + 4]) else { continue }
      let subject = spelling(source, tokens[at])
      var found = false
      var next = at + 6
      while next + 4 < tokens.len() {
        if tags(tokens, next, ["Ident", "Dot", "Ident", "LParen", "Int"]) and spelling(source, tokens[next]) == subject and spelling(source, tokens[next + 2]) == "byte_slice" and decimal(spelling(source, tokens[next + 4])) == Ok(prefix.byte_len()) {
          found = true
          break
        }
        next += 1
      }
      yield {
        split: false,
        start: tokens[at].start,
        end: tokens[at + 5].start + 1,
        detail: f"`{subject}.byte_slice({prefix.byte_len()}, ...)` follows; consider `if let f\"{prefix}{"{"}rest{"}"}\" = {subject}`",
      } when found
    }
  }
}

## Return ordered note advice; no edits are proposed.
export pure positional_text(source: Str, statements: List[Statement]) -> List[Advice] {
  collect {
    var at = 0
    for statement in statements {
      at += 1
      if let advice = split_advice(source, statement, statements, at) { yield advice }
      for advice in prefix_advice(source, statement.tokens) { yield advice }
    }
  }
}

// Diagnostic-only: touch the same typed inputs without walking token windows.
export pure attribution_stub(source: Str, statements: List[Statement]) -> List[Advice] {
  return [] when source.byte_len() == 0 and statements.len() == 0
  []
}
