##! Python behaviour that the corpus tools keep, and what they share: the `argparse` command line, the
##! `repr` of a string, the tolerant `Path.resolve`, and `csv.DictReader` over
##! tab-separated text. `apply_spans.xsh`, `append_probes.xsh` and `erase_sites.xsh`
##! import it from their own directory, so they run without `XSH_MODULE_PATH`.

use performance.cli_options as reader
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

## Quote a string as the corpus tools do in their diagnostics.
export pure repr(text: Str) -> Str {
  reader.repr(text)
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
    if let Ok(found) = head.resolve() {
      let tail = rest.join("/")
      return Ok(if rest.is_empty() { found } else if found == p"/" { fp"/{tail}" } else { fp"{found}/{tail}" })
    }

    let parent = head.parent()
    if let Ok(pointed) = head.readlink() {
      # A dangling symlink resolves to its target.
      links += 1
      fail f"too many levels of symbolic links: {target}" when links > 40
      let anchored = if pointed.starts_with(p"/") { pointed } else { fp"{parent}/{pointed}" }
      head = path.absolute(anchored)?.normalize()
    } else {
      return Ok(head) when parent == head
      rest = [head.name(), @rest]
      head = parent
    }
  }

  Ok(head)
}

## Whether `location` resolves to a path below `.work/tmp` of the checkout `root`.
export proc under_work_tmp(root: Path, location: Path) [fs, error] -> Result[Bool, Error] {
  let base = resolve(fp"{root}/.work/tmp")?
  Ok(resolve(location)?.starts_with(base))
}

## Interpret the shared reader's result using the corpus tool's own usage,
## help text and separate maps for single and repeated options.
export pure parse(command: CommandLine, argv: List[Str]) -> Result[Arguments, ArgumentExit] {
  let options = [
    reader.Option(name: flag.name, kind: if flag.repeat { .Repeated } else { .Single },
      choices: [], integer: flag.number, required: false)
    for flag in command.flags
  ]
  match reader.read(options, argv, .Spans, command.positionals, [], command.required) {
    Err(reader.Refusal.Help) => Err(.Help(command.help))
    Err(failure) => Err(.Usage(f"{command.usage}\n{command.program}: error: {failure.message}\n"))
    Ok(parsed) => {
      var single: Map[Str] = {}
      var repeated: Map[List[Str]] = {}
      for flag in command.flags {
        if let Ok(given) = parsed.values.get(flag.name) {
          if flag.repeat {
            repeated[flag.name] = given
          } else {
            single[flag.name] = given[0]
          }
        }
      }
      Ok(Arguments(positionals: parsed.operands, single:, repeated:))
    }
  }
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
