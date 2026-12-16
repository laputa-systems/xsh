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

type Positions = {low: Int, high: Int}

pure split_advice(source: Str, statement: Statement, largest: Int) -> Advice? {
  guard let split = statement.split else { return null }
  return null when split.separator.len() != 1
  guard let delimiter = plain_literal(source, split.separator[0]) else { return null }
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

# Each indexed sighting contributes to the current block's suffix only.
pure split_positions(source: Str, statements: List[Statement]) -> Map[Int] {
  var first = statements.len()
  var names: Map[Bool] = {}
  for i in range(statements.len()) {
    guard let split = statements[i].split else { continue }
    guard split.separator.len() == 1 and plain_literal(source, split.separator[0]) != null else { continue }
    first = i when i < first
    names[split.name] = true
  }
  var suffix: Map[Positions] = {}
  var matches: Map[Int] = {}
  for reverse in range(statements.len() - first) {
    let at = statements.len() - 1 - reverse
    let statement = statements[at]
    # Query before inserting this statement: only later statements count.
    if let split = statement.split {
      if let Ok(found) = suffix.get(split.name) {
        matches[f"{at}"] = found.high when found.low != found.high
      }
    }
    break when at == first
    let tokens = statement.tokens
    for i in range(if tokens.len() >= 4 { tokens.len() - 3 } else { 0 }) {
      if tokens[i].tag != "Ident" or tokens[i + 1].tag != "LBracket" or tokens[i + 2].tag != "Int" or tokens[i + 3].tag != "RBracket" { continue }
      let name = spelling(source, tokens[i])
      guard names.get(name) == Ok(true) else { continue }
      if let Ok(position) = decimal(spelling(source, tokens[i + 2])) {
        guard position >= 0 else { continue }
        let old = suffix.get(name) ?? {low: position, high: position}
        suffix[name] = {low: if position < old.low { position } else { old.low }, high: if position > old.high { position } else { old.high }}
      }
    }
  }
  matches
}

## Return ordered note advice; no edits are proposed.
export pure positional_text(source: Str, statements: List[Statement]) -> List[Advice] {
  let positions = split_positions(source, statements)
  collect {
    for at in range(statements.len()) {
      let statement = statements[at]
      if statement.split != null {
        if let Ok(largest) = positions.get(f"{at}") {
          if let advice = split_advice(source, statement, largest) { yield advice }
        }
      }
      for advice in prefix_advice(source, statement.tokens) { yield advice }
    }
  }
}

## Diagnostic control: consume both inputs but never walk token windows.
export pure attribution_stub(source: Str, statements: List[Statement]) -> List[Advice] {
  return [] when source.is_empty() and statements.is_empty()
  []
}
