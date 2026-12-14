##! Project installed GNU libc locale metadata into byte-preserving runtime data.
##!
##! Usage: `xsh dev/reference/locale_metadata.xsh -- [--image IMAGE] [--check]`,
##! from the repository root. It asks the Docker image (default
##! `xsh-oracle-gnu-9.12`) for `locale -a` and, for every locale and exact
##! alias, the decimal point, thousands separator and abbreviated months, as
##! keyed and as unkeyed output that must agree. It rewrites
##! `src/modules/locale/data.json`, or with `--check` compares it with the
##! projection and fails when they differ.

use context

## Why the projection failed. The command line prints the message and exits 1.
export error LocaleError = Failed(message: Str)

## One locale's bytes: the decimal point, the thousands separator and the twelve
## abbreviated month names.
export type Locale = {decimal_point: List[Int], thousands_separator: List[Int], abbreviated_months: List[List[Int]]}

type Options = {image: Str, check: Bool}

type Link = {alias: Str, name: Str}

type Projection = {text: Str, locales: Int, aliases: Int}

const FIELDS = ["decimal_point", "thousands_sep", "abmon"]

# Runs once in the image for every locale: the keyed query, a NUL, the unkeyed
# query and a NUL.
const FRAMING_SCRIPT = "for name do LC_ALL=\"$name\" locale -k decimal_point thousands_sep abmon; printf \"\\0\"; LC_ALL=\"$name\" locale decimal_point thousands_sep abmon; printf \"\\0\"; done"

# What `sort --version` must print first, which pins the GNU oracle.
const COREUTILS = "sort (GNU coreutils) 9.12"

## The spellings of a locale name that a libc accepts for the same locale.
export pure aliases_for(name: Str) -> List[Str] {
  if name.ends_with(".utf8") {
    let stem = name.byte_slice(0, length: name.byte_len() - 5)
    return [stem + suffix for suffix in [".UTF-8", ".utf-8", ".UTF8"]]
  }

  if name.ends_with(".iso88591") {
    let stem = name.byte_slice(0, length: name.byte_len() - 9)
    return [stem + suffix for suffix in [".ISO-8859-1", ".iso-8859-1", ".ISO8859-1", ".iso8859-1", ".ISO88591"]]
  }

  if name.ends_with(".gb18030") {
    return [name.byte_slice(0, length: name.byte_len() - 8) + ".GB18030"]
  }

  []
}

pure ints(data: Bytes) -> List[Int] {
  [data.byte_at(index) ?? 0 for index in range(data.len())]
}

# The text of bytes for a message, with replacement for anything that is not UTF-8.
pure shown(data: Bytes) -> Str {
  data.utf8() ?? "(not text)"
}

# The value of one keyed line, `field="value"`, which must hold no quote,
# backslash, NUL or line break.
proc field_value(field: Str, line: Bytes) [error] -> Result[Bytes, Error] {
  let prefix = bytes.from_text(f"{field}=\"")
  guard line.starts_with(prefix) and line.ends_with(b"\"") else {
    return Err(LocaleError.Failed(f"unexpected quoted locale field: {shown(line)}"))
  }

  let length = line.len() - prefix.len() - 1
  let value = if length > 0 { line.slice(prefix.len(), length) } else { b"" }
  for position in range(value.len()) {
    guard (value.byte_at(position) ?? 0) not in [34, 92, 0, 10, 13] else {
      return Err(LocaleError.Failed(f"unsupported locale quoting: {shown(line)}"))
    }
  }

  value
}

## The record of one locale from its keyed lines (`decimal_point="."`, ...) and
## its unkeyed output, which must say the same.
export proc query(name: Str, keyed: Bytes, raw: Bytes) [error] -> Result[Locale, Error] {
  let lines = keyed.lines()
  guard lines.len() == FIELDS.len() else {
    return Err(LocaleError.Failed(f"unexpected quoted locale fields for {name}: {shown(keyed)}"))
  }

  let values = collect {
    for index in range(FIELDS.len()) {
      yield field_value(FIELDS[index], lines[index])?
    }
  }

  let expected = collect {
    for value in values {
      yield value
      yield b"\n"
    }
  }

  guard raw == bytes.concat(expected) else {
    return Err(LocaleError.Failed(f"keyed/unkeyed metadata disagree for {name}"))
  }

  let months = values[2].split(b";")
  let blank = [month for month in months if month.is_empty()]
  guard months.len() == 12 and blank.is_empty() and !values[0].is_empty() else {
    return Err(LocaleError.Failed(f"incomplete locale metadata for {name}"))
  }

  Locale(decimal_point: ints(values[0]), thousands_separator: ints(values[1]), abbreviated_months: [ints(month) for month in months])
}

# Runs `command` in the image and returns its standard output, which must be
# the only output.
proc oracle(image: Str, command: List[Str]) [process, error] -> Result[Bytes, Error] {
  let result = run.capture --bytes --timeout=30s docker run --rm $image @command
  guard result.status.ok else {
    let code = result.status.shell_code() ?? -1
    return Err(LocaleError.Failed(f"oracle {command.join(" ")} exited {code}: {shown(result.stderr).trim()}"))
  }

  guard result.stderr.is_empty() else {
    return Err(LocaleError.Failed(f"oracle diagnostic for {command.join(" ")}: {shown(result.stderr).trim()}"))
  }

  result.stdout
}

pure pad(width: Int) -> Str {
  var spaces = ""
  for _ in range(width) {
    spaces += " "
  }

  spaces
}

# A list of integers as `json.dumps(indent=2)` writes it, nested at `level`.
pure int_list(items: List[Int], level: Int) -> Str {
  return "[]" when items.is_empty()

  let inner = pad(level + 2)
  let lines = [f"{inner}{item}" for item in items]
  f"[\n{lines.join(",\n")}\n{pad(level)}]"
}

pure locale_object(locale: Locale, level: Int) -> Str {
  let inner = pad(level + 2)
  let months = [f"{pad(level + 4)}{int_list(month, level + 4)}" for month in locale.abbreviated_months]
  let month_list = if months.is_empty() { "[]" } else { f"[\n{months.join(",\n")}\n{inner}]" }
  f"""{{
{inner}"decimal_point": {int_list(locale.decimal_point, level + 2)},
{inner}"thousands_separator": {int_list(locale.thousands_separator, level + 2)},
{inner}"abbreviated_months": {month_list}
{pad(level)}}}"""
}

## The data file: provenance, the locales in inventory order and the aliases in
## name order, written as `json.dumps(indent=2)` wrote it.
export proc render(provenance: List[Str], names: List[Str], locales: Map[Locale], aliases: Map[Str]) [error] -> Result[Str, Error] {
  let keys = ["image", "glibc", "libc_build_id", "coreutils", "query"]
  let facts = [f"    {json.encode(keys[index])?}: {json.encode(provenance[index])?}" for index in range(keys.len())]
  let records = [f"    {json.encode(name)?}: {locale_object(locales[name], 4)}" for name in names]
  let links = [f"    {json.encode(alias)?}: {json.encode(aliases[alias])?}" for alias in aliases.keys()]
  f"""{{
  "provenance": {{
{facts.join(",\n")}
  }},
  "locales": {{
{records.join(",\n")}
  }},
  "aliases": {{
{links.join(",\n")}
  }}
}}
"""
}

# The first line of `text`, or an empty line.
pure first_line(text: Bytes) -> Str {
  let lines = shown(text).lines()
  if lines.is_empty() { "" } else { lines[0] }
}

# The projection of the image's locales as the text of the data file, and how
# many locales and aliases it holds.
proc project(image: Str) [process, error] -> Result[Projection, Error] {
  let names = shown(oracle(image, ["locale", "-a"])?).lines()
  let ordered = names |> sort()
  guard names == ordered and names.len() == (ordered |> unique-by { . }).len() else {
    return Err(LocaleError.Failed("locale inventory must be unique and sorted"))
  }

  let links = collect {
    for name in names {
      for alias in aliases_for(name) {
        yield Link(alias:, name:) unless alias in names
      }
    }
  }

  let alias_names = links |> map .alias |> unique-by { . }
  let alias_targets = {[link.alias]: link.name for link in links}

  let all_names = [@names, @alias_names]
  let framed = oracle(image, ["sh", "-c", FRAMING_SCRIPT, "sh", @all_names])?.split(b"\0")
  guard framed.len() == 2 * all_names.len() + 1 and framed[-1].is_empty() else {
    return Err(LocaleError.Failed("invalid framed locale projection"))
  }

  let queried = {[all_names[index]]: query(all_names[index], framed[2 * index], framed[2 * index + 1])? for index in range(all_names.len())}
  let locales = {[name]: queried[name] for name in names}

  for alias in alias_names {
    guard queried[alias] == locales[alias_targets[alias]] else {
      return Err(LocaleError.Failed(f"alias {alias} differs from {alias_targets[alias]}"))
    }
  }

  let notes = oracle(image, ["readelf", "-n", "/lib/x86_64-linux-gnu/libc.so.6"])? |> shown(_)
  let found = regex.compile(r"Build ID: ([0-9a-f]+)")?.captures(notes)
  guard !found.is_empty() else { return Err(LocaleError.Failed("libc build ID missing")) }

  let coreutils = oracle(image, ["sort", "--version"])? |> first_line(_)
  guard coreutils == COREUTILS else {
    return Err(LocaleError.Failed(f"unexpected GNU oracle: {coreutils}"))
  }

  let glibc = oracle(image, ["locale", "--version"])? |> first_line(_)
  let query_text = "locale -k decimal_point thousands_sep abmon; independently checked against unkeyed output"
  let text = render([image, glibc, found[1], coreutils, query_text], names, locales, alias_targets)?
  Projection(text:, locales: locales.len(), aliases: alias_targets.len())
}

proc main(...argv: List[Str]) [fs, process, io, env, error] {
  let options: Options = cli.parse(
    argv,
    {
      image: {form: "--image IMAGE", default: "xsh-oracle-gnu-9.12"},
      check: {form: "--check", default: false},
    },
  )?
  let root = context.require_root()?
  let output = fp"{root}/src/modules/locale/data.json"
  let outcome = project(options.image)
  guard let projection = outcome else {
    if let Err(problem) = outcome {
      eprint $problem.message
    }

    exit 1
  }

  if options.check {
    guard output.read_text()? == projection.text else {
      eprint "committed locale metadata differs from oracle projection"
      exit 1
    }
  } else {
    output.write(projection.text)
  }

  print f"Verified {projection.locales} locale records and {projection.aliases} exact aliases"
}
