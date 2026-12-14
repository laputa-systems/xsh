##! Python behaviour that the corpus tools keep, and what they share: the `argparse` command line, the
##! `repr` of a string, the tolerant `Path.resolve`, and `csv.DictReader` over
##! tab-separated text. `apply_spans.xsh`, `append_probes.xsh` and `erase_sites.xsh`
##! import it from their own directory, so they run without `XSH_MODULE_PATH`.

use tsv

## How a command line ends before the tool runs. `Help` holds the help text for
## standard output and exit status 0; `Usage` holds the usage error for standard
## error and exit status 2.
export error ArgumentExit = Help(message: Str) | Usage(message: Str)

## A long option that takes one value. `number` checks the value is an integer;
## `repeat` collects every occurrence instead of keeping the last.
export type Flag = {name: Str, number: Bool, repeat: Bool}

## The shape of a command line: the program name, the usage and help text to
## print, the positional names in order, the options, and the names of the
## options that must be given.
export type CommandLine = {
  program: Str,
  usage: Str,
  help: Str,
  positionals: List[Str],
  flags: List[Flag],
  required: List[Str],
}

## A parsed command line: the positional values in order, the last value of each
## single option and every value of each repeated option, by option name.
export type Arguments = {positionals: List[Str], single: Map[Str], repeated: Map[List[Str]]}

## A table read as `csv.DictReader` does: the header names and one map of
## column to value for each row. A short row has no entry for a missing column.
export type Table = {fields: List[Str], rows: List[Map[Str]]}

const NEGATIVE_NUMBER = rx"^-[0-9]+$|^-[0-9]*\.[0-9]+$"

# What a word of the command line is.
enum Word { Positional, Unknown, Flagged(Str, Str?) }

## Python's `repr` of a string, for ASCII text: single quotes unless the text
## holds a single quote and no double quote, with the usual escapes.
export pure repr(text: Str) -> Str {
  let quote = if "'" in text and "\"" not in text { "\"" } else { "'" }
  var escaped = ""
  for character in text {
    if character == "\\" {
      escaped += "\\\\"
    } else if character == quote {
      escaped += "\\" + quote
    } else if character == "\n" {
      escaped += "\\n"
    } else if character == "\r" {
      escaped += "\\r"
    } else if character == "\t" {
      escaped += "\\t"
    } else if character < " " or character == "\u{7f}" {
      let code = bytes.from_text(character).byte_at(0) ?? 0
      let digits = "0123456789abcdef"
      escaped += "\\x" + digits[code / 16..code / 16 + 1] + digits[code % 16..code % 16 + 1]
    } else {
      escaped += character
    }
  }

  quote + escaped + quote
}

## Python's `repr` of a list of strings.
export pure repr_list(items: List[Str]) -> Str {
  "[" + [repr(item) for item in items].join(", ") + "]"
}

## `Path.resolve()` as Python's non-strict `Path.resolve`: a relative path is
## anchored at the working directory, `.` and `..` fold lexically, symlinks
## resolve through the part of the path that exists and the missing rest is
## kept as written.
export proc resolve(target: Path) [fs, error] -> Result[Path, Error] {
  var head = path.absolute(target)?.normalize()
  var rest = []
  var links = 0
  while true {
    match head.resolve() {
      Ok(found) => {
        let tail = rest.join("/")
        return Ok(if rest.is_empty() { found } else if found == p"/" { fp"/{tail}" } else { fp"{found}/{tail}" })
      }
      Err(_) => {
        let parent = head.parent()
        match head.readlink() {
          Ok(pointed) => {
            # A dangling symlink resolves to its target.
            links += 1
            fail f"too many levels of symbolic links: {target}" when links > 40
            let anchored = if pointed.starts_with(p"/") { pointed } else { fp"{parent}/{pointed}" }
            head = path.absolute(anchored)?.normalize()
          }
          Err(_) => {
            return Ok(head) when parent == head
            rest = [head.name(), @rest]
            head = parent
          }
        }
      }
    }
  }

  Ok(head)
}

## Whether `location` resolves to a path below `.work/tmp` of the checkout `root`.
export proc under_work_tmp(root: Path, location: Path) [fs, error] -> Result[Bool, Error] {
  let base = resolve(fp"{root}/.work/tmp")?
  Ok(resolve(location)?.starts_with(base))
}

# The usage error that `message` makes for `command`.
pure usage_error(command: CommandLine, message: Str) -> ArgumentExit {
  .Usage(f"{command.usage}\n{command.program}: error: {message}\n")
}

# The option names of `command`, help included.
pure option_names(command: CommandLine) -> List[Str] {
  ["-h", "--help", @[flag.name for flag in command.flags]]
}

# What `word` is, as argparse reads it: an exact option, an option with an
# inline value, a unique option prefix, a negative number or a word with a
# space (a positional), or an unknown option.
pure classify(command: CommandLine, word: Str) -> Result[Word, ArgumentExit] {
  let names = option_names(command)
  return Ok(Positional) when ! word.starts_with("-") or word == "-"
  return Ok(Flagged(word, null)) when word in names
  let at = word.find("=")
  if let split = at {
    let head = word.byte_slice(0, split)
    return Ok(Flagged(head, word.byte_slice(split + 1))) when head in names
  }

  var matches: List[Word] = []
  var named = []
  if word.starts_with("--") {
    let prefix = if let split = at { word.byte_slice(0, split) } else { word }
    let inline = if let split = at { word.byte_slice(split + 1) } else { null }
    for name in names {
      if name.starts_with(prefix) {
        named += [name]
        matches += [Flagged(name, inline)]
      }
    }
  } else {
    for name in names {
      if name == word[..2] {
        named += [name]
        matches += [Flagged(name, word[2..])]
      } else if name.starts_with(word) {
        named += [name]
        matches += [Flagged(name, null)]
      }
    }
  }

  if matches.len() > 1 {
    return Err(usage_error(command, f"ambiguous option: {word} could match {named.join(", ")}"))
  }

  return Ok(matches[0]) when matches.len() == 1
  return Ok(Positional) when NEGATIVE_NUMBER.matches(word) or " " in word
  Ok(Unknown)
}

## Parses `argv` as the `argparse` parser of `command` did: options and
## positionals in any order, option prefixes, `--option=value`, `--` to end
## the options, help at the first `-h`, and the same usage errors in the same
## order.
export pure parse(command: CommandLine, argv: List[Str]) -> Result[Arguments, ArgumentExit] {
  var literal = false
  let kinds: List[Word] = collect {
    for word in argv {
      if literal {
        yield Positional
      } else if word == "--" {
        literal = true
        yield Unknown
      } else {
        yield classify(command, word)?
      }
    }
  }

  var positionals = []
  var extras = []
  var single: Map[Str] = {}
  var repeated: Map[List[Str]] = {}
  var dashes = false
  var after_positional = false
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    let kind = kinds[index]
    index += 1
    if word == "--" and ! dashes and kind is Unknown {
      dashes = true
      # argparse folds the first `--` into the positional that precedes it or
      # the one that the next word fills; otherwise it stays an extra.
      let filling = positionals.len() < command.positionals.len() and index < argv.len()
      extras += [word] unless after_positional or filling
      after_positional = false
      continue
    }

    after_positional = false
    match kind {
      Positional => {
        if positionals.len() < command.positionals.len() {
          positionals += [word]
          after_positional = true
        } else {
          extras += [word]
        }
      }
      Unknown => extras += [word]
      Flagged(name, inline) => {
        let help = name in ["-h", "--help"]
        if help {
          if let given = inline {
            # A short cluster such as `-hx` runs help first; `-h=x` and `--help=x` refuse the value.
            let cluster = ! word.starts_with("--") and word[2..3] != "="
            if ! cluster {
              return Err(usage_error(command, f"argument -h/--help: ignored explicit argument {repr(given)}"))
            }
          }

          fail .Help(command.help)
        }

        var value = ""
        if let given = inline {
          value = given
        } else if index < argv.len() and kinds[index] is Positional {
          value = argv[index]
          index += 1
        } else {
          return Err(usage_error(command, f"argument {name}: expected one argument"))
        }

        for flag in command.flags {
          if flag.name == name {
            if flag.number and value.trim().parse_int() is Err(_) {
              return Err(usage_error(command, f"argument {name}: invalid int value: {repr(value)}"))
            }

            if flag.repeat {
              repeated[name] = [@repeated.get(name) ?? [], value]
            } else {
              single[name] = value
            }
          }
        }
      }
    }
  }

  var missing = command.positionals[positionals.len()..]
  for name in command.required {
    if name not in single.keys() and name not in repeated.keys() {
      missing += [name]
    }
  }

  if ! missing.is_empty() {
    return Err(usage_error(command, f"the following arguments are required: {missing.join(", ")}"))
  }

  if ! extras.is_empty() {
    return Err(usage_error(command, f"unrecognized arguments: {extras.join(" ")}"))
  }

  Ok(Arguments(positionals:, single:, repeated:))
}

## Reads the tab-separated file at `location` as `csv.DictReader` does over
## `tsv.rows`, with
## strict UTF-8 and the first row, even a blank one, as the header; later blank
## rows are skipped. A file without rows has no fields.
export proc read_table(location: Path) [fs, error] -> Result[Table, Error] {
  let records = tsv.rows(location.read_text()?)?
  guard ! records.is_empty() else { return Ok(Table(fields: [], rows: [])) }
  let fields = records[0]
  let rows: List[Map[Str]] = collect {
    for record in records[1..] {
      continue when record.is_empty()
      var row = {[fields[column]]: record[column] for column in range(fields.len()) if column < record.len()}
      yield row
    }
  }

  Ok(Table(fields:, rows:))
}

## Reports how a tool ended and returns its exit status: 0 after help or
## success, 2 after a usage error, whose text goes to standard error, and 1
## after any other failure, whose message goes to standard error.
export proc finish(outcome: Result[Unit, Error]) [error, io] -> Int {
  match outcome {
    Ok(_) => 0
    Err(ArgumentExit.Help {message}) => {
      io.write_stdout(message + "\n")
      0
    }
    Err(ArgumentExit.Usage {message}) => {
      io.write_stderr(message)
      2
    }
    Err(failure) => {
      io.write_stderr(failure.message + "\n")
      1
    }
  }
}
