const assignment = rx"^([A-Za-z_][A-Za-z0-9_]*)=(.*)$"
const double_quoted = rx"""^"(?:[^"\\]|\\["\\])*"$"""
const single_quoted = rx"^'[^']*'$"
const escape = rx"""\\(["\\])"""

pure unquote(raw: Str) -> Str? {
  let text = raw.trim()
  if text.starts_with("\"") {
    if ! double_quoted.matches(text) {
      return null
    }

    return escape.replace(text.byte_slice(1, text.byte_len() - 2), with: "$1")
  }

  if text.starts_with("'") {
    if ! single_quoted.matches(text) {
      return null
    }

    return text.byte_slice(1, text.byte_len() - 2)
  }

  text
}

var environment: Map[Str] = {PATH: e"PATH" ?? ""}
var malformed: List[Int] = []
var number = 0
for line in p"/work/app.env".read_text()?.lines() {
  number += 1
  let text = line.trim()
  if text.is_empty() or text.starts_with("#") {
    continue
  }

  let parts = assignment.captures(line)
  let value = if parts.len() == 3 { unquote(parts[2]) } else { null }
  if value == null {
    eprint f"app.env:{number}: malformed line"
    exit 2
  } else {
    environment = environment.set(parts[1], value)
  }
}

if ! malformed.is_empty() {
  for bad in malformed {
    eprint f"app.env:{bad}: malformed line"
  }

  exit 2
}

match unix.exec_env(process.command_argv(args[0], args), environment) {
  Ok(_) => {}
  Err(error) => {
    eprint f"cannot start {args[0]}: {error.message}"
    exit 127
  }
}
