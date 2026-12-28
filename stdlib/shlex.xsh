##! Shell-style argument splitting.
error SplitError = Rejected(kind: Str, message: Str)
enum Quote { Unquoted, Single, Double }

## Split shell-style words without expansion or command execution.
export pure split(text: Str) -> Result[List[Str], Error] {
  var words: List[Str] = []
  var pieces: List[Str] = []
  var quote = Unquoted
  var active = false
  var escaped = false
  let tokens = rx"""[^\t\r\n '"\\]+|[\t\r\n '"\\]""".find(text)
  for token in tokens {
    let part = token.text
    if escaped {
      if quote == Double and part != "\"" and part != "\\" {
        pieces += ["\\"]
      }
      pieces += [part]
      escaped = false
      active = true
    } else if (quote == Single and part == "'") or (quote == Double and part == "\"") {
      quote = Unquoted
    } else if quote != Single and part == "\\" {
      escaped = true
    } else if quote == Unquoted and (part == "'" or part == "\"") {
      quote = if part == "'" { Single } else { Double }
      active = true
    } else if quote == Unquoted and (part == " " or part == "\t" or part == "\n" or part == "\r") {
      if active {
        words += [pieces.join("")]
        pieces = []
        active = false
      }
    } else {
      pieces += [part]
      active = true
    }
  }
  if escaped {
    return Err(SplitError.Rejected(kind: "shlex-split", message: "trailing escape"))
  }
  if quote != Unquoted {
    return Err(SplitError.Rejected(kind: "shlex-split", message: "unterminated quote"))
  }
  if active { words += [pieces.join("")] }
  return Ok(words)
}
