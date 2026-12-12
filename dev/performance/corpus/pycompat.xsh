##! What the corpus scripts keep of the Python scripts they replace: command lines parsed as
##! their `argparse` parsers parsed them, tab-separated tables read as `csv` read them, paths
##! resolved as `Path.resolve()` resolved them, `repr` of text, and the exit status and last
##! line of standard error of a failure.
##!
##! A script describes its options and positional arguments and keeps the help text that
##! `argparse` printed for it. `parse` returns the values, or the text and status to exit with:
##! help on standard output with status 0, or the usage line and `PROG: error: MESSAGE` on
##! standard error with status 2.

# The control characters other than tab, newline and carriage return, and their escapes.
const CONTROLS = [
  "\0",
  "\u{1}",
  "\u{2}",
  "\u{3}",
  "\u{4}",
  "\u{5}",
  "\u{6}",
  "\u{7}",
  "\u{8}",
  "\u{b}",
  "\u{c}",
  "\u{e}",
  "\u{f}",
  "\u{10}",
  "\u{11}",
  "\u{12}",
  "\u{13}",
  "\u{14}",
  "\u{15}",
  "\u{16}",
  "\u{17}",
  "\u{18}",
  "\u{19}",
  "\u{1a}",
  "\u{1b}",
  "\u{1c}",
  "\u{1d}",
  "\u{1e}",
  "\u{1f}",
  "\u{7f}",
]
const CONTROL_ESCAPES = [
  "\\x00",
  "\\x01",
  "\\x02",
  "\\x03",
  "\\x04",
  "\\x05",
  "\\x06",
  "\\x07",
  "\\x08",
  "\\x0b",
  "\\x0c",
  "\\x0e",
  "\\x0f",
  "\\x10",
  "\\x11",
  "\\x12",
  "\\x13",
  "\\x14",
  "\\x15",
  "\\x16",
  "\\x17",
  "\\x18",
  "\\x19",
  "\\x1a",
  "\\x1b",
  "\\x1c",
  "\\x1d",
  "\\x1e",
  "\\x1f",
  "\\x7f",
]

## One option: `flag` is its long form (`--root`), `value` says whether it takes an argument,
## `append` keeps every occurrence instead of the last, and `int` requires a decimal integer.
export type Option = {flag: Str, value: Bool, required: Bool, append: Bool, int: Bool}

## A parser: the program name, its options and positional arguments in declaration order
## (`order` lists both, positionals by name and options by flag, for the required-argument
## message), and the `usage` and `help` text `argparse` printed for it.
export type Parser = {prog: Str, options: List[Option], positionals: List[Str], order: List[Str], usage: Str, help: Str}

## The parsed values: each option's flag and each positional's name maps to its values, in
## command-line order. A flag without a value maps to `["true"]` when it was given.
export type Parsed = {values: Map[List[Str]]}

## A command line `parse` refused or answered itself: the text to print, whether it goes to
## standard output, and the exit status.
export error ArgsExit = Exit(status: Int, stdout: Bool, text: Str)

## An option that takes no value and is optional, such as `--refresh`.
export pure flag(name: Str) -> Option {
  Option(flag: name, value: false, required: false, append: false, int: false)
}

## An option that takes one value; the last occurrence wins.
export pure valued(name: Str, required = false, int = false) -> Option {
  Option(flag: name, value: true, required:, append: false, int:)
}

## An option that takes one value and keeps every occurrence.
export pure appended(name: Str, required = false) -> Option {
  Option(flag: name, value: true, required:, append: true, int: false)
}

pure refused(parser: Parser, message: Str) -> ArgsExit {
  .Exit(status: 2, stdout: false, text: f"{parser.usage}\n{parser.prog}: error: {message}\n")
}

## Whether `text` is one or more ASCII decimal digits, as Python's `str.isdigit` answers for ASCII.
export pure is_decimal(text: Str) -> Bool {
  return false when text.is_empty()

  for index in range(text.byte_len()) {
    let code = text.byte_at(index) ?? 0
    return false when code < 48 or code > 57
  }

  true
}

# `argparse` reads a word that starts with `-` as an option unless it is a negative number.
pure option_like(word: Str) -> Bool {
  return false when ! word.starts_with("-") or word == "-"

  let body = word.byte_slice(1)
  let point = body.find(".")
  let number = if let at = point {
    (at == 0 or is_decimal(body.byte_slice(0, length: at))) and is_decimal(body.byte_slice(at + 1))
  } else {
    is_decimal(body)
  }
  ! number
}

# What Python's `int()` accepts: optional blanks and sign around digits that single
# underscores may separate.
pure is_int(text: Str) -> Bool {
  let trimmed = text.trim()
  let body = if trimmed.starts_with("-") or trimmed.starts_with("+") { trimmed[1..] } else { trimmed }
  let groups = body.split("_")
  groups |> all(is_decimal)
}

# The options a word names: its exact flag, or every long flag it is a prefix of.
pure matching(parser: Parser, name: Str) -> List[Str] {
  let flags = ["--help", @[option.flag for option in parser.options]]
  return [name] when name in flags or name == "-h"

  return [] unless name.starts_with("--")

  [candidate for candidate in flags if candidate.starts_with(name)]
}

pure option_named(parser: Parser, name: Str) -> Option? {
  for candidate in parser.options {
    return candidate when candidate.flag == name
  }

  null
}

## Parses `argv` as `parser` describes it.
export pure parse(parser: Parser, argv: List[Str]) -> Result[Parsed, ArgsExit] {
  var values: Map[List[Str]] = {}
  var positional = []
  var extras = []
  var index = 0
  var rest = false
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if rest or ! option_like(word) {
      if positional.len() < parser.positionals.len() { positional += [word] } else { extras += [word] }
      continue
    }

    if word == "--" {
      rest = true
      continue
    }

    let split = word.find("=")
    let name = if word.starts_with("--") and split != null { word.byte_slice(0, length: split) } else { word }
    let inline: Str? = if word.starts_with("--") and split != null { word.byte_slice(split + 1) } else { null }
    let found = matching(parser, name)
    if found.len() > 1 {
      return Err(refused(parser, f"ambiguous option: {name} could match {found.join(", ")}"))
    }

    if found.is_empty() {
      extras += [word]
      continue
    }

    let chosen = found[0]
    if chosen == "-h" or chosen == "--help" {
      fail .Exit(status: 0, stdout: true, text: parser.help + "\n")
    }

    guard let option = option_named(parser, chosen) else {
      extras += [word]
      continue
    }

    if ! option.value {
      if let given = inline {
        return Err(refused(parser, f"argument {chosen}: ignored explicit argument '{given}'"))
      }

      values[chosen] = ["true"]
      continue
    }

    var value = ""
    if let given = inline {
      value = given
    } else {
      guard index < argv.len() and ! option_like(argv[index]) else {
        return Err(refused(parser, f"argument {chosen}: expected one argument"))
      }
      value = argv[index]
      index += 1
    }

    if option.int and ! is_int(value) {
      return Err(refused(parser, f"argument {chosen}: invalid int value: '{value}'"))
    }

    let previous = if option.append { values.get(chosen) ?? [] } else { [] }
    values[chosen] = [@previous, value]
  }

  for position in range(parser.positionals.len()) {
    if position < positional.len() {
      values[parser.positionals[position]] = [positional[position]]
    }
  }

  let missing = collect {
    for name in parser.order {
      let positional_name = name in parser.positionals
      let option_required = option_named(parser, name)?.required ?? false
      yield name when (positional_name or option_required) and name not in values
    }
  }
  if ! missing.is_empty() {
    return Err(refused(parser, f"the following arguments are required: {missing.join(", ")}"))
  }

  if ! extras.is_empty() {
    return Err(refused(parser, f"unrecognized arguments: {extras.join(" ")}"))
  }

  Ok(Parsed(values:))
}

## The last value of `name`, or null when it was not given.
export pure last(parsed: Parsed, name: Str) -> Str? {
  let found = parsed.values.get(name) ?? []
  if found.is_empty() { null } else { found[-1] }
}

## Every value of `name`, in command-line order.
export pure all(parsed: Parsed, name: Str) -> List[Str] {
  parsed.values.get(name) ?? []
}

## The value of a required option or positional argument.
export pure one(parsed: Parsed, name: Str) -> Str {
  last(parsed, name) ?? ""
}

## Writes the text of a refused or answered command line and returns its exit status.
export proc report(exit_text: ArgsExit) [error, io] -> Result[Int, Error] {
  match exit_text {
    ArgsExit.Exit {status, stdout, text} => {
      if stdout { io.write_stdout(text) } else { io.write_stderr(text) }
      Ok(status)
    }
  }
}

## A failure that ends a script with status 1, as an uncaught Python exception did. `Exit` is
## `raise SystemExit(message)`: only the message is printed. `Value`, `Assertion` and `Index`
## print the last line of the Python traceback, such as `ValueError: MESSAGE`.
export error ScriptError = Exit | Value | Assertion | Index

## The bytes of `file`, whose failure names the file as given, like Python, rather than by the
## absolute path that the file system reports for a relative one.
export proc read_as_given(file: Path) [fs, error] -> Result[Bytes, Error] {
  match file.read_bytes() {
    Ok(data) => Ok(data)
    Err(failure) => fail as_given(file, failure.message)
  }
}

## The text of `file`, whose failure names the file as `read_as_given` names it.
export proc read_text_as_given(file: Path) [fs, error] -> Result[Str, Error] {
  match file.read_text() {
    Ok(text) => Ok(text)
    Err(failure) => fail as_given(file, failure.message)
  }
}

# A failure message about `file` with the absolute path of a relative file replaced by the path
# as Python prints it.
proc as_given(file: Path, message: Str) [fs] -> Str {
  let given = file.display()
  return message when given.starts_with("/")

  let here = (fs.cwd() ?? p"/").display()
  let base = if here == "/" { "" } else { here }
  for absolute in [f"{base}/{given}", f"{base}/{pathlib(given)}"] {
    return f"{pathlib(given)}{message.byte_slice(absolute.byte_len())}" when message.starts_with(f"{absolute}: ")
  }

  message
}

## The exit status of a script whose work returned `result`, after writing a failure's last
## line to standard error. A failure outside `ScriptError` is printed as its message.
export proc finish(result: Result[Unit, Error]) [error, io] -> Result[Int, Error] {
  match result {
    Ok(_) => Ok(0)
    Err(ScriptError.Exit {message}) => {
      io.write_stderr(f"{message}\n")
      Ok(1)
    }
    Err(ScriptError.Value {message}) => {
      io.write_stderr(f"ValueError: {message}\n")
      Ok(1)
    }
    Err(ScriptError.Index {message}) => {
      io.write_stderr(f"IndexError: {message}\n")
      Ok(1)
    }
    Err(ScriptError.Assertion {message}) => {
      io.write_stderr(if message.is_empty() { "AssertionError\n" } else { f"AssertionError: {message}\n" })
      Ok(1)
    }
    Err(failure) => {
      io.write_stderr(f"{os_error_line(failure.message)}\n")
      Ok(1)
    }
  }
}

## The last traceback line Python printed for an operating-system error that XSH words as
## `PATH: TEXT (os error N)`, such as `FileNotFoundError: [Errno 2] TEXT: 'PATH'`; any other
## message is returned unchanged.
export pure os_error_line(message: Str) -> Str {
  guard let compiled = regex.compile(r"^(.*): ([^:]*) \(os error ([0-9]+)\)$") else { return message }
  let groups = compiled.captures(message)
  return message when groups.len() != 4

  let name = match groups[3] {
    "2" => "FileNotFoundError",
    "13" => "PermissionError",
    "17" => "FileExistsError",
    "20" => "NotADirectoryError",
    "21" => "IsADirectoryError",
    else => "OSError",
  }
  f"{name}: [Errno {groups[3]}] {groups[2]}: {repr(groups[1])}"
}

## The rows of a tab-separated table as Python's `csv.reader(stream, delimiter="\t")` read
## them: one list of fields per record, an empty list for an empty line. A field that starts
## with a double quote is quoted: `""` inside it is one quote, and it may hold tabs and
## newlines; one that the text ends inside keeps what it read, as the non-strict reader did.
export pure tsv_rows(text: Str) -> Result[List[List[Str]], Error] {
  let lines = text.split("\n")
  let count = if text.ends_with("\n") { lines.len() - 1 } else { lines.len() }
  var index = 0
  let rows: List[List[Str]] = collect {
    while index < count {
      let line = without_cr(lines[index])
      if line.is_empty() {
        yield []
        index += 1
      } else if "\"" not in line {
        yield line.split("\t")
        index += 1
      } else {
        let record = quoted_record(lines, index, count, text.ends_with("\n"))?
        yield record.fields
        index = record.next
      }
    }
  }

  Ok(rows)
}

type QuotedRecord = {fields: List[Str], next: Int}

pure without_cr(line: Str) -> Str {
  if line.ends_with("\r") { line.byte_slice(0, length: line.byte_len() - 1) } else { line }
}

# The fields of the record that starts on line `first`, read with the states of the `csv`
# reader: at a field's start (0), in an unquoted field (1), in a quoted field (2), and just
# after a quote in a quoted field (3). Quotes and tabs are ASCII, so the bytes between them
# are whole characters.
pure quoted_record(lines: List[Str], first: Int, count: Int, final_newline: Bool) -> Result[QuotedRecord, Error] {
  var fields = []
  var value = ""
  var state = 0
  var index = first
  while index < count {
    let line = without_cr(lines[index])
    index += 1
    let size = line.byte_len()
    var start = 0
    for at in range(size) {
      let byte = line.byte_at(at) ?? 0
      if state == 2 {
        if byte == 34 {
          value += line.byte_slice(start, length: at - start)
          state = 3
        }
      } else if state == 3 {
        if byte == 34 {
          value += "\""
          state = 2
          start = at + 1
        } else if byte == 9 {
          fields += [value]
          value = ""
          state = 0
        } else {
          state = 1
          start = at
        }
      } else if state == 0 {
        if byte == 34 {
          state = 2
          start = at + 1
        } else if byte == 9 {
          fields += [""]
        } else {
          state = 1
          start = at
        }
      } else if byte == 9 {
        fields += [value + line.byte_slice(start, length: at - start)]
        value = ""
        state = 0
      }
    }

    if state == 2 {
      value += line.byte_slice(start, length: size - start)
      value += "\n" when index < count or final_newline
      continue
    }

    if state == 1 {
      value += line.byte_slice(start, length: size - start)
    }

    fields += [value]
    return Ok(QuotedRecord(fields:, next: index))
  }

  Ok(QuotedRecord([@fields, value], index))
}

## The rows of a tab-separated table with a header line as `csv.DictReader` read them: each
## nonempty line maps the header's names to its fields. A missing trailing field is absent.
export pure tsv_records(text: Str) -> Result[List[Map[Str]], Error] {
  let rows = tsv_rows(text)?
  return Ok([]) when rows.is_empty()

  let header = rows[0]
  let records: List[Map[Str]] = collect {
    for row in rows[1..] {
      continue when row.is_empty()

      var record = {[header[column]]: row[column] for column in range(header.len()) if column < row.len()}
      yield record
    }
  }

  Ok(records)
}

## A field of a table row, or an empty string when the row lacks it.
export pure field(record: Map[Str], name: Str) -> Str {
  record.get(name) ?? ""
}

## `text` as Python's `repr` writes a string: in single quotes unless it holds a single quote
## and no double quote, with backslashes, the quote and control characters escaped.
export pure repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var escaped = text.replace("\\", with: "\\\\").replace(quote, with: f"\\{quote}")
  escaped = escaped.replace("\n", with: "\\n").replace("\r", with: "\\r").replace("\t", with: "\\t")
  for index in range(CONTROLS.len()) {
    if CONTROLS[index] in escaped {
      escaped = escaped.replace(CONTROLS[index], with: CONTROL_ESCAPES[index])
    }
  }

  f"{quote}{escaped}{quote}"
}

## `path` made absolute with every existing symbolic link resolved, as Python's
## `Path.resolve()` (and `realpath -m`) resolve it: a component that does not exist is kept,
## and a `..` after it removes it.
export proc resolve(given: Path) [fs, error] -> Result[Path, Error] {
  resolve_within(given, 0)
}

proc resolve_within(given: Path, depth: Int) [fs, error] -> Result[Path, Error] {
  fail f"{given}: too many levels of symbolic links" when depth > 40
  let absolute = path.absolute(given)?
  var current = p"/"
  for component in absolute.components() {
    let name = component.display()
    continue when name == "/" or name == "."

    if name == ".." {
      current = current.parent()
      continue
    }

    let candidate = if current == "/" { fp"/{name}" } else { fp"{current}/{name}" }
    let kind = if let Ok(found) = fs.stat(candidate, follow_symlinks: false) {
      found.kind
    } else {
      ""
    }
    if kind == "symlink" {
      let target = candidate.readlink()?
      let joined = if target.starts_with(p"/") { target } else { fp"{current}/{target}" }
      current = resolve_within(joined, depth + 1)?
    } else {
      current = candidate
    }
  }

  Ok(current)
}

## Whether `path` lies at or under `root`, compared by components as `Path.relative_to` and
## `Path.is_relative_to` compared them.
export pure is_under(inner_path: Path, root: Path) -> Bool {
  let inner = inner_path.components()
  let outer = root.components()
  return false when outer.len() > inner.len()

  for index in range(outer.len()) {
    guard inner[index].display() == outer[index].display() else {
      return false
    }
  }

  true
}

## The integer that Python's `int()` reads from `text`, which `parse` accepted for an `int`
## option.
export pure int_value(text: Str) -> Result[Int, Error] {
  let trimmed = text.trim().replace("_", with: "")
  let unsigned = if trimmed.starts_with("+") { trimmed.byte_slice(1) } else { trimmed }
  Ok(unsigned as Int)
}

## `text` without trailing whitespace, as Python's `str.rstrip()` leaves it.
export pure rstrip(text: Str) -> Str {
  var end = text.byte_len()
  while end > 0 {
    let code = text.byte_at(end - 1) ?? 0
    break when code != 32 and (code < 9 or code > 13)

    end -= 1
  }

  text.byte_slice(0, length: end)
}

## A new directory under `parent` named `prefix` and eight random characters, readable only by
## its owner, as `tempfile.mkdtemp(prefix=prefix, dir=parent)` makes one.
export proc make_temp_dir(parent: Path, prefix: Str) [fs, env, error] -> Result[Path, Error] {
  let alphabet = "abcdefghijklmnopqrstuvwxyz0123456789_"
  for _ in range(100) {
    let noise = random.bytes(8)?
    let suffix = [alphabet[(noise.byte_at(index) ?? 0) % 37..(noise.byte_at(index) ?? 0) % 37 + 1] for index in range(8)].join(
      "",
    )
    let candidate = fp"{parent}/{prefix}{suffix}"
    if candidate.mkdir() is Ok(_) {
      candidate.chmod(0o700)
      return Ok(candidate)
    }

    fail f"cannot create a temporary directory under {parent}" unless candidate.exists() ?? false
  }

  fail f"no usable temporary directory name under {parent}"
}

## The integer Python's `int()` reads from `text`, or the `ValueError` it raised.
export pure py_int(text: Str) -> Result[Int, Error] {
  guard is_int(text) else {
    return Err(ScriptError.Value(f"invalid literal for int() with base 10: {repr(text)}"))
  }

  int_value(text)
}

## `values` as Python prints a list of integers: `[1, 2]`.
export pure int_list(values: List[Int]) -> Str {
  "[" + [f"{value}" for value in values].join(", ") + "]"
}

## The repository root of the running entry script, `levels` directories above it, as
## `Path(__file__).resolve().parents[levels - 1]` found it.
export proc script_root(levels: Int) [fs, process, error] -> Result[Path, Error] {
  var found = resolve(process.script_path()?)?
  for _ in range(levels) {
    found = found.parent()
  }

  Ok(found)
}

## `text` as `pathlib` prints a path built from it: repeated separators and `.` components
## dropped, a leading `/` kept, and `.` for nothing.
export pure pathlib(text: Str) -> Str {
  let parts = [part for part in text.split("/") if part != "" and part != "."]
  let joined = parts.join("/")
  if text.starts_with("/") {
    "/" + joined
  } else if joined.is_empty() {
    "."
  } else {
    joined
  }
}

## One row of a tab-separated table as Python's `csv.writer(delimiter="\t",
## lineterminator="\n")` writes it: a field holding a tab, a double quote or a line break is
## quoted, with its double quotes doubled.
export pure tsv_line(fields: List[Str]) -> Str {
  let written = collect {
    for value in fields {
      let special = "\t" in value or "\"" in value or "\n" in value or "\r" in value
      yield if special { "\"" + value.replace("\"", with: "\"\"") + "\"" } else { value }
    }
  }
  return "\"\"\n" when fields.len() == 1 and fields[0].is_empty()

  written.join("\t") + "\n"
}
