##! Projects the locale metadata of the pinned GNU libc oracle image into the
##! byte-preserving runtime data `src/modules/locale/data.json`: the decimal
##! point, thousands separator and abbreviated month names of every installed
##! locale, as byte lists, and the exact aliases glibc accepts for the `.utf8`,
##! `.iso88591` and `.gb18030` names. `--check` compares the committed file
##! with the projection instead of writing it. Run it from the repository
##! (any directory inside it); it needs the local `xsh-oracle-gnu-9.12` image.
##!
##!     xsh dev/reference/locale_metadata.xsh -- [--image IMAGE] [--check]

## The oracle image `--image` names by default.
export const DEFAULT_IMAGE = "xsh-oracle-gnu-9.12"
## The generated file, relative to the repository root.
export const OUTPUT = "src/modules/locale/data.json"
## The `sort --version` line the oracle image must print.
export const COREUTILS = "sort (GNU coreutils) 9.12"
## The provenance note on how the metadata was queried.
export const QUERY = "locale -k decimal_point thousands_sep abmon; independently checked against unkeyed output"
const FIELDS = ["decimal_point", "thousands_sep", "abmon"]
## The shell loop that queries each name keyed and unkeyed; a NUL ends each
## of the two answers.
export const SCRIPT = "for name do LC_ALL=\"$name\" locale -k decimal_point thousands_sep abmon; printf \"\\0\"; LC_ALL=\"$name\" locale decimal_point thousands_sep abmon; printf \"\\0\"; done"
const MARKER = "dev/reference/locale_metadata.xsh"
const HEX = "0123456789abcdef"
const SIGNALS = ["SIGHUP", "SIGINT", "SIGQUIT", "SIGILL", "SIGTRAP", "SIGABRT", "SIGBUS", "SIGFPE", "SIGKILL", "SIGUSR1", "SIGSEGV", "SIGUSR2", "SIGPIPE", "SIGALRM", "SIGTERM", "SIGSTKFLT", "SIGCHLD", "SIGCONT", "SIGSTOP", "SIGTSTP", "SIGTTIN", "SIGTTOU", "SIGURG", "SIGXCPU", "SIGXFSZ", "SIGVTALRM", "SIGPROF", "SIGWINCH", "SIGIO", "SIGPWR", "SIGSYS"]

## Oracle output or committed data that the projection cannot accept. The
## message is the one the Python generator raised for the same input.
export error LocaleMetadataError = Invalid

## One locale record of `data.json`, every value as bytes.
export type Locale = {decimal_point: List[Int], thousands_separator: List[Int], abbreviated_months: List[List[Int]]}
## An alias and the installed name it stands for.
export type Alias = {alias: Str, target: Str}
## The provenance record of `data.json`.
export type Provenance = {image: Str, glibc: Str, libc_build_id: Str, coreutils: Str, query: Str}
## The projection in its document order: `names` orders `locales`, and
## `aliases` is sorted by alias.
export type Projection = {provenance: Provenance, names: List[Str], locales: Map[Locale], aliases: List[Alias]}
type Options = {image: Str, check: Bool}
type Document = {provenance: Provenance, locales: Map[Locale], aliases: Map[Str]}

pure invalid(message: Str) -> Error {
  LocaleMetadataError.Invalid(message)
}

pure hex(value: Int, width: Int) -> Str {
  var digits = ""
  var rest = value
  while rest > 0 {
    digits = HEX.byte_slice(rest % 16, length: 1) + digits
    rest = rest / 16
  }

  while digits.byte_len() < width {
    digits = "0" + digits
  }

  digits
}

# The Unicode scalar value of a one-scalar string.
pure code_point(scalar: Str) -> Int {
  let units = [unit for unit in bytes.from_text(scalar)]
  match units.len() {
    1 => units[0]
    2 => units[0] % 32 * 64 + units[1] % 64
    3 => units[0] % 16 * 4096 + units[1] % 64 * 64 + units[2] % 64
    else => units[0] % 8 * 262144 + units[1] % 64 * 4096 + units[2] % 64 * 64 + units[3] % 64
  }
}

## A JSON string as Python's `json.dumps(text, ensure_ascii=True)` writes it.
export pure json_text(text: Str) -> Str {
  var out = "\""
  for scalar in text {
    let point = code_point(scalar)
    out += match point {
      34 => "\\\""
      92 => "\\\\"
      10 => "\\n"
      13 => "\\r"
      9 => "\\t"
      8 => "\\b"
      12 => "\\f"
      else => {
        if point >= 32 and point < 127 {
          scalar
        } else if point < 65536 {
          "\\u" + hex(point, 4)
        } else {
          let offset = point - 65536
          "\\u" + hex(55296 + offset / 1024, 4) + "\\u" + hex(56320 + offset % 1024, 4)
        }
      }
    }
  }

  out + "\""
}

pure indent(level: Int) -> Str {
  var out = ""
  for _ in range(level) {
    out += "  "
  }

  out
}

# Python's indent=2 layout for a list or object whose items are already
# rendered at `level + 1`.
pure block(items: List[Str], level: Int, open: Str, close: Str) -> Str {
  return open + close when items.is_empty()

  let inner = indent(level + 1)
  var out = open + "\n"
  for index in range(items.len()) {
    out += inner + items[index]
    out += if index + 1 < items.len() { ",\n" } else { "\n" }
  }

  out + indent(level) + close
}

pure ints(values: List[Int], level: Int) -> Str {
  block([f"{value}" for value in values], level, "[", "]")
}

pure field(key: Str, rendered: Str) -> Str {
  json_text(key) + ": " + rendered
}

pure locale_value(record: Locale, level: Int) -> Str {
  let months = block([ints(month, level + 2) for month in record.abbreviated_months], level + 1, "[", "]")
  block([
    field("decimal_point", ints(record.decimal_point, level + 1)),
    field("thousands_separator", ints(record.thousands_separator, level + 1)),
    field("abbreviated_months", months),
  ], level, "{", "}")
}

## The document `json.dumps(projection, ensure_ascii=True, indent=2) + "\n"`
## wrote, keys in insertion order.
export pure render(projection: Projection) -> Str {
  let origin = projection.provenance
  let provenance = block([
    field("image", json_text(origin.image)),
    field("glibc", json_text(origin.glibc)),
    field("libc_build_id", json_text(origin.libc_build_id)),
    field("coreutils", json_text(origin.coreutils)),
    field("query", json_text(origin.query)),
  ], 1, "{", "}")
  var locales = []
  for name in projection.names {
    guard let record = projection.locales.get(name) else { continue }
    locales += [field(name, locale_value(record, 2))]
  }

  let aliases = [field(entry.alias, json_text(entry.target)) for entry in projection.aliases]
  let body = block([
    field("provenance", provenance),
    field("locales", block(locales, 1, "{", "}")),
    field("aliases", block(aliases, 1, "{", "}")),
  ], 0, "{", "}")
  body + "\n"
}

## A decoded `data.json` as a projection, in the document's own order.
export proc from_document(value: Any) [error] -> Result[Projection, Error] {
  let document = value.require(Document)?
  let names = document.locales.keys()
  let aliases = [Alias(alias: key, target: document.aliases.get(key) ?? "") for key in document.aliases.keys()]
  Ok(Projection(provenance: document.provenance, names:, locales: document.locales, aliases:))
}

pure quote_for(has_single: Bool, has_double: Bool) -> Str {
  if has_single and ! has_double { "\"" } else { "'" }
}

## Python's `repr` of a bytes value, as the generator's messages show it.
export pure bytes_repr(data: Bytes) -> Str {
  let quote = quote_for(data.find(b"'") != null, data.find(b"\"") != null)
  var out = "b" + quote
  for unit in data {
    out += match unit {
      92 => "\\\\"
      9 => "\\t"
      10 => "\\n"
      13 => "\\r"
      else => {
        if unit < 32 or unit >= 127 {
          "\\x" + hex(unit, 2)
        } else {
          let text = bytes.from_ints([unit]) ?? b""
          let shown = text.utf8() ?? ""
          if shown == quote { "\\" + shown } else { shown }
        }
      }
    }
  }

  out + quote
}

## Python's `repr` of a string. Non-ASCII scalars are kept as they are, which
## matches Python for printable text; locale names and commands are ASCII.
export pure str_repr(text: Str) -> Str {
  let quote = quote_for("'" in text, "\"" in text)
  var out = quote
  for scalar in text {
    let point = code_point(scalar)
    out += match point {
      92 => "\\\\"
      9 => "\\t"
      10 => "\\n"
      13 => "\\r"
      else => {
        if point < 32 or point == 127 or (point >= 128 and point <= 160) or point == 173 {
          "\\x" + hex(point, 2)
        } else if scalar == quote {
          "\\" + scalar
        } else {
          scalar
        }
      }
    }
  }

  out + quote
}

pure joined_reprs(items: List[Str]) -> Str {
  [str_repr(item) for item in items].join(", ")
}

## Python's `repr` of a list of strings.
export pure list_repr(items: List[Str]) -> Str {
  "[" + joined_reprs(items) + "]"
}

## Python's `repr` of a tuple of strings.
export pure tuple_repr(items: List[Str]) -> Str {
  if items.len() == 1 { "(" + str_repr(items[0]) + ",)" } else { "(" + joined_reprs(items) + ")" }
}

## Python's `bytes.splitlines()`: lines end at `\n`, `\r` or `\r\n`.
export pure split_lines_bytes(data: Bytes) -> List[Bytes] {
  var start = 0
  var index = 0
  let lines: List[Bytes] = collect {
    while index < data.len() {
      let unit = data.byte_at(index) ?? 0
      if unit == 10 or unit == 13 {
        yield data[start..index]
        index += if unit == 13 and data.byte_at(index + 1) == 10 { 2 } else { 1 }
        start = index
      } else {
        index += 1
      }
    }

    yield data[start..] when start < data.len()
  }

  lines
}

pure line_break(point: Int) -> Bool {
  point in [10, 11, 12, 13, 28, 29, 30, 133, 8232, 8233]
}

## Python's `str.splitlines()`, with all of its line boundaries.
export pure split_lines_text(text: Str) -> List[Str] {
  var line = ""
  var after_cr = false
  let lines: List[Str] = collect {
    for scalar in text {
      let point = code_point(scalar)
      if after_cr and point == 10 {
        after_cr = false
        continue
      }

      after_cr = point == 13
      if line_break(point) {
        yield line
        line = ""
      } else {
        line += scalar
      }
    }

    yield line when line != ""
  }

  lines
}

## `data.decode("ascii")`, failing with Python's message.
export proc ascii(data: Bytes) [error] -> Result[Str, Error] {
  var position = 0
  for unit in data {
    if unit >= 128 {
      return Err(invalid(f"'ascii' codec can't decode byte 0x{hex(unit, 2)} in position {position}: ordinal not in range(128)"))
    }

    position += 1
  }

  data.utf8()
}

## The locale names of `locale -a`, which must be unique and sorted.
export proc inventory(output: Bytes) [error] -> Result[List[Str], Error] {
  let names = ascii(output)? |> split_lines_text(_)
  var expected = []
  for name in names |> sort() {
    expected += [name] when expected.is_empty() or expected[-1] != name
  }

  return Err(invalid("locale inventory must be unique and sorted")) when names != expected
  Ok(names)
}

## The spellings glibc also accepts for a normalized locale name.
export pure aliases_for(name: Str) -> List[Str] {
  if name.ends_with(".utf8") {
    let stem = name.byte_slice(0, length: name.byte_len() - 5)
    return [stem + ".UTF-8", stem + ".utf-8", stem + ".UTF8"]
  }

  if name.ends_with(".iso88591") {
    let stem = name.byte_slice(0, length: name.byte_len() - 9)
    return [stem + ".ISO-8859-1", stem + ".iso-8859-1", stem + ".ISO8859-1", stem + ".iso8859-1", stem + ".ISO88591"]
  }

  if name.ends_with(".gb18030") {
    return [name.byte_slice(0, length: name.byte_len() - 8) + ".GB18030"]
  }

  []
}

## The aliases that are not installed names, in the order Python's dict
## comprehension first inserted them; a repeated alias keeps its last target.
export pure alias_table(names: List[Str]) -> List[Alias] {
  var targets: Map[Str] = {}
  let order: List[Str] = collect {
    for name in names {
      for alias in aliases_for(name) {
        continue when alias in names
        yield alias when targets.get(alias) is Err(_)
        targets[alias] = name
      }
    }
  }

  [Alias(alias:, target: targets.get(alias) ?? "") for alias in order]
}

## The keyed and unkeyed answers for each name: two NUL-terminated frames per
## name.
export proc frames(output: Bytes, count: Int) [error] -> Result[List[Bytes], Error] {
  let fields = output.split(b"\0")
  if ! fields[-1].is_empty() or fields.len() != 2 * count + 1 {
    return Err(invalid("invalid framed locale projection"))
  }

  Ok(fields)
}

## One locale's record from its keyed (`locale -k`) and unkeyed answers.
export proc query(name: Str, keyed: Bytes, raw: Bytes) [error] -> Result[Locale, Error] {
  let lines = split_lines_bytes(keyed)
  let values: List[Bytes] = collect {
    for index in range(lines.len()) {
      if index == FIELDS.len() {
        return Err(invalid("zip() argument 2 is longer than argument 1"))
      }

      let line = lines[index]
      let prefix = bytes.from_text(FIELDS[index] + "=\"")
      if ! line.starts_with(prefix) or ! line.ends_with(b"\"") {
        return Err(invalid(f"unexpected quoted locale field: {bytes_repr(line)}"))
      }

      let value = if line.len() - 1 > prefix.len() { line[prefix.len()..line.len() - 1] } else { b"" }
      for unit in value {
        if unit in [34, 92, 0, 10, 13] {
          return Err(invalid(f"unsupported locale quoting: {bytes_repr(line)}"))
        }
      }

      yield value
    }
  }

  if lines.len() < FIELDS.len() {
    return Err(invalid("zip() argument 2 is shorter than argument 1"))
  }

  let expected = bytes.concat([values[0], b"\n", values[1], b"\n", values[2], b"\n"])
  return Err(invalid(f"keyed/unkeyed metadata disagree for {name}")) when raw != expected
  let months = values[2].split(b";")
  var empty_month = false
  for month in months {
    empty_month = true when month.is_empty()
  }

  if months.len() != 12 or empty_month or values[0].is_empty() {
    return Err(invalid(f"incomplete locale metadata for {name}"))
  }

  Ok(Locale(
    decimal_point: [unit for unit in values[0]],
    thousands_separator: [unit for unit in values[1]],
    abbreviated_months: [[unit for unit in month] for month in months],
  ))
}

## The libc build ID that `readelf -n` reports.
export proc build_id(notes: Bytes) [error] -> Result[Str, Error] {
  let found = rx"Build ID: ([0-9a-f]+)".captures(ascii(notes)?)
  return Err(invalid("libc build ID missing")) when found.len() < 2
  Ok(found[1])
}

## The first line of a UTF-8 answer, as `output.decode().splitlines()[0]`.
export proc first_line(output: Bytes) [error] -> Result[Str, Error] {
  let lines = split_lines_text(output as Str)
  return Err(invalid("list index out of range")) when lines.is_empty()
  Ok(lines[0])
}

## The `sort --version` line, which must name GNU coreutils 9.12.
export proc coreutils(output: Bytes) [error] -> Result[Str, Error] {
  let line = first_line(output)?
  return Err(invalid(f"unexpected GNU oracle: {line}")) when line != COREUTILS
  Ok(line)
}

pure signal_name(number: Int) -> Str {
  if number >= 1 and number <= SIGNALS.len() { f"<Signals.{SIGNALS[number - 1]}: {number}>" } else { f"signal {number}" }
}

## Runs COMMAND in a throwaway container of IMAGE through the `docker`
## executable and returns its stdout. A failed run, a run that takes more
## than 30 seconds, and any diagnostic on stderr are errors.
export proc oracle(docker: Str, image: Str, command: List[Str], locale: Str? = null) [process, error] -> Result[Bytes, Error] {
  var arguments = ["run", "--rm"]
  if locale != null {
    arguments += ["-e", "LC_ALL=" + locale]
  }

  arguments += [image, @command]
  let shown = list_repr([docker, @arguments])
  let result = match try run.capture --bytes --timeout=30s $docker @arguments {
    Ok(value) => value
    Err(ProcessError.Timeout {..}) => { return Err(invalid(f"Command '{shown}' timed out after 30 seconds")) }
    Err(error) => { return Err(error) }
  }

  if ! result.status.ok {
    if result.status.signaled() {
      let number = result.status.signal_number() ?? 0
      return Err(invalid(f"Command '{shown}' died with {signal_name(number)}."))
    }

    let code = result.status.exit_code() ?? 0
    return Err(invalid(f"Command '{shown}' returned non-zero exit status {code}."))
  }

  if ! result.stderr.is_empty() {
    return Err(invalid(f"oracle diagnostic for {tuple_repr(command)}: {bytes_repr(result.stderr)}"))
  }

  Ok(result.stdout)
}

## Queries the oracle image and validates every answer, in the order the
## Python generator asked.
export proc project(docker: Str, image: Str) [process, error] -> Result[Projection, Error] {
  let names = oracle(docker, image, ["locale", "-a"])? |> inventory(_)?
  let aliases = alias_table(names)
  let all_names = names + [entry.alias for entry in aliases]
  let fields = oracle(docker, image, ["sh", "-c", SCRIPT, "sh", @all_names])? |> frames(_, all_names.len())?
  var queried: Map[Locale] = {}
  for index in range(all_names.len()) {
    let name = all_names[index]
    queried[name] = query(name, fields[2 * index], fields[2 * index + 1])?
  }

  let locales: Map[Locale] = {name: queried.get(name)? for name in names}
  for entry in aliases {
    guard queried.get(entry.alias)? == locales.get(entry.target)? else {
      return Err(invalid(f"alias {entry.alias} differs from {entry.target}"))
    }
  }

  let libc = oracle(docker, image, ["readelf", "-n", "/lib/x86_64-linux-gnu/libc.so.6"])? |> build_id(_)?
  let sort_line = oracle(docker, image, ["sort", "--version"])? |> coreutils(_)?
  let glibc = oracle(docker, image, ["locale", "--version"])? |> first_line(_)?
  let provenance = Provenance(image:, glibc:, libc_build_id: libc, coreutils: sort_line, query: QUERY)
  let sorted_aliases = aliases |> sort-by .alias
  Ok(Projection(provenance:, names:, locales:, aliases: sorted_aliases))
}

## Writes the projection to `ROOT/src/modules/locale/data.json`, or with
## `check` compares it with that file, and returns the summary line.
export proc generate(root: Path, image: Str, check: Bool, docker = "docker") [process, fs, error] -> Result[Str, Error] {
  let projection = project(docker, image)?
  let rendered = render(projection)
  let output = fp"{root}/{OUTPUT}"
  if check {
    # Python's read_text read with universal newlines.
    let committed = output.read_text()?.replace("\r\n", with: "\n").replace("\r", with: "\n")
    return Err(invalid("committed locale metadata differs from oracle projection")) when committed != rendered
  } else {
    output.write(rendered)
  }

  Ok(f"Verified {projection.names.len()} locale records and {projection.aliases.len()} exact aliases")
}

## The repository that holds this script: the nearest directory at or above
## the working directory that contains it.
export proc repository_root() [fs, error] -> Result[Path, Error] {
  var directory = fs.cwd()?
  while true {
    return Ok(directory) when fp"{directory}/{MARKER}".exists() ?? false
    let parent = directory.parent()
    return Err(invalid(f"run from the repository: no {MARKER} at or above the working directory")) when parent == directory
    directory = parent
  }

  Err(invalid("unreachable"))
}

proc main(...argv: List[Str]) [process, fs, error, io] {
  let options: Options = cli.parse(argv, {
    image: {form: "--image IMAGE", default: DEFAULT_IMAGE},
    check: {form: "--check", default: false},
  })?
  let outcome = try {
    repository_root()? |> generate(_, options.image, options.check)?
  }

  match outcome {
    Ok(line) => print $line
    Err(error) => {
      eprint f"error: {error.message}"
      exit 1
    }
  }
}
