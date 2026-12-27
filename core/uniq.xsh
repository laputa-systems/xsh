#!/bin/xsh
use lib.gnu
use lib.text_a2 as text
use lib.textio_a1 as tio

const USAGE = """Usage: uniq [OPTION]... [INPUT [OUTPUT]]
Filter adjacent matching lines from INPUT (or standard input),
writing to OUTPUT (or standard output).

With no options, matching lines are merged to the first occurrence.

Mandatory arguments to long options are mandatory for short options too.
  -c, --count           prefix lines by the number of occurrences
  -d, --repeated        only print duplicate lines, one for each group
  -D                    print all duplicate lines
      --all-repeated[=METHOD]  like -D, but allow separating groups
                                 with an empty line;
                                 METHOD={none(default),prepend,separate}
  -f, --skip-fields=N   avoid comparing the first N fields
      --group[=METHOD]  show all items, separating groups with an empty line;
                          METHOD={separate(default),prepend,append,both}
  -i, --ignore-case     ignore differences in case when comparing
  -s, --skip-chars=N    avoid comparing the first N characters
  -u, --unique          only print unique lines
  -z, --zero-terminated     line delimiter is NUL, not newline
  -w, --check-chars=N   compare no more than N characters in lines
      --help        display this help and exit
      --version     output version information and exit

A field is a run of blanks (usually spaces and/or TABs), then non-blank
characters.  Fields are skipped before chars.

Note: 'uniq' does not detect repeated lines unless they are adjacent.
You may want to sort the input first, or use 'sort -u' without 'uniq'.
"""

type UniqOptions = {
  count: Bool,
  repeated: Bool,
  all_dups: Bool,
  all_repeated: Str,
  skip_fields: Str?,
  group: Str,
  ignore_case: Bool,
  skip_chars: Str?,
  unique: Bool,
  zero: Bool,
  check_chars: Str?,
  help: Bool,
  version: Bool,
  files: List[Str],
}

# How lines are compared: fields and characters skipped, at most `width`
# characters compared (-1 for the whole rest), case folded or not.
type Key = {fields: Int, skip: Int, width: Int, fold: Bool, utf8: Bool}

type CountState = {line: Bytes, compare: Bytes, count: Int, printed: Int, active: Bool}

# Which groups print (`unique` singletons, `first` whether a repeated group
# prints its last line too, `later` every repeated group line by line), and how
# groups are delimited.
type Selection = {unique: Bool, first: Bool, later: Bool, delimit: Str, group: Bool, counts: Bool}

# The ARGMATCH abbreviation rules: an exact name or a unique prefix.
pure match_method(value: Str, names: List[Str]) -> List[Str] {
  return [value] when value in names

  [name for name in names if name.starts_with(value)]
}

proc method_or_die(option: Str, value: Str, names: List[Str], raw: List[gnu.RawArgument]) [process, env] -> Str {
  let found = match_method(value, names)

  if found.len() != 1 {
    let argument = gnu.argument_bytes(value, raw)
    let raw_bad = argument.utf8() is Err(_)
    let list = [f"  - {if raw_bad { gnu.quote_value(name) } else { gnu.quote(name) }}" for name in names].join("\n")
    let word = if found.is_empty() { "invalid" } else { "ambiguous" }
    let quoted_value = if raw_bad { gnu.quote_value_bytes(argument) } else { gnu.quote(value) }
    let quoted_option = if raw_bad { gnu.quote_value(option) } else { gnu.quote(option) }

    gnu.usage_error(f"{word} argument {quoted_value} for {quoted_option}\nValid arguments are:\n{list}")
  }

  found[0]
}

# A count for -f, -s or -w: digits only; a huge value clamps.
proc size_or_die(text: Str, what: Str, raw: List[gnu.RawArgument]) [process, env, io, error] -> Int {
  let value = gnu.argument_bytes(text, raw)
  if value.utf8() is Err(_) {
    io.write_stderr_bytes(bytes.concat([bytes.from_text(f"{gnu.prog()}: "), value, bytes.from_text(f": {what}\n")]))
    io.flush_stderr()
    exit 1
  }
  let digits = if text.starts_with("+") { text.byte_slice(1) } else { text }

  if digits == "" or ! rx"^[0-9]+$".matches(digits) {
    gnu.error(f"{gnu.quote_value(text)}: {what}")
    exit 1
  }

  return tio.MAX_COUNT when digits.byte_len() > 18

  digits.parse_int() ?? 0
}

# `+N` is the obsolete spelling of `-s N` when POSIX 1992 behavior is selected.
proc modernize(argv: List[Str]) [env] -> List[Str] {
  let version = (env.get_or("_POSIX2_VERSION", "") ?? "").parse_int() ?? 200809

  return argv when version >= 200112

  var options = true
  var value = false

  let out: List[Str] = collect {
    for item in argv {
      if item == "--" {
        options = false
      }

      if options and ! value and rx"^\+[0-9]+$".matches(item) {
        yield @["-s", item.byte_slice(1)]
      } else {
        yield item
      }

      value = options and item in ["-f", "-s", "-w", "--skip-fields", "--skip-chars", "--check-chars"]
    }
  }

  out
}

# Report an unknown flag after the obsolete `-NUM` spelling with GNU's
# invalid-option wording.
pure invalid_obsolete_short(argv: List[Str], raw: List[gnu.RawArgument]) -> Bytes? {
  var options = true
  var value = false

  for item in argv {
    if item == "--" {
      options = false
      continue
    }

    if ! options or value {
      value = false
      continue
    }

    let legacy = rx"^-[0-9]+([^0-9].*)$".captures(item)

    if ! legacy.is_empty() {
      let tail = gnu.argument_bytes(legacy[1], raw)
      for at in range(tail.len()) {
        let option = tail[at..at + 1]
        return option when option not in [b"c", b"d", b"D", b"f", b"i", b"s", b"u", b"w", b"z"]
      }
    }

    value = item in ["-f", "-s", "-w", "--skip-fields", "--skip-chars", "--check-chars"]
  }

  null
}

proc utf8_locale() [env] -> Bool {
  var value = ""

  for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
    let found = env.get_or(name, "") ?? ""

    if found != "" {
      value = found
      break
    }
  }

  let lower = value.lower()
  lower.find("utf-8") != null or lower.find("utf8") != null
}

# Records of `data` separated by `sep`; a final unterminated record counts.
pure split_records(data: Bytes, sep: Int) -> List[Bytes] {
  let parts = data.split(if sep == 0 { b"\0" } else { b"\n" })
  if parts[-1].is_empty() { parts[..parts.len() - 1] } else { parts }
}

# GNU uniq treats embedded LF as a field separator in NUL-delimited records.
pure field_separator_size(line: Bytes, at: Int, utf8: Bool) -> Int {
  let value = line.byte_at(at) ?? 0
  return 1 when value == 32 or value == 9 or value == 10
  return 0 when ! utf8 or value < 128
  text.blank_size(line, at)
}

# On a malformed UTF-8 line, valid sequences still count as one character,
# while undecodable bytes each count as one. Keep their original byte slices.
pure advance_characters(line: Bytes, begin: Int, count: Int) -> Int {
  return line.len() when count >= line.len() - begin
  var at = begin
  var left = count
  while left > 0 and at < line.len() {
    at += text.character(line, at).size
    left -= 1
  }
  at
}

# The part of a line GNU uniq compares: skip FIELDS blank-then-nonblank runs,
# then SKIP characters, then keep at most WIDTH characters.
proc key_of(line: Bytes, key: Key) [error] -> Bytes {
  var rest = line

  if key.fields > 0 {
    let total = line.len()
    var at = 0
    var left = key.fields

    while left > 0 and at < total {
      while at < total {
        let size = field_separator_size(line, at, key.utf8)
        break when size == 0
        at += size
      }

      while at < total and field_separator_size(line, at, key.utf8) == 0 {
        at += 1
      }

      left -= 1
    }

    rest = line[at..]
  }

  if key.skip > 0 or key.width >= 0 {
    var done = false

    if key.utf8 {
      if let Ok(text) = rest.utf8() {
        let tail = if key.skip > 0 { text[key.skip..] } else { text }
        rest = bytes.from_text(if key.width >= 0 { tail[..key.width] } else { tail })
        done = true
      }
    }

    if ! done {
      if key.utf8 {
        let start = advance_characters(rest, 0, key.skip)
        let end = if key.width >= 0 { advance_characters(rest, start, key.width) } else { rest.len() }
        rest = rest[start..end]
      } else {
        let start = if key.skip > rest.len() { rest.len() } else { key.skip }
        let tail = rest[start..]
        rest = if key.width >= 0 and key.width < tail.len() { tail[..key.width] } else { tail }
      }
    }
  }

  # GNU memcasecmp compares byte keys, not Unicode case equivalents.
  # Keep high bytes unchanged under C/POSIX and ordinary UTF-8 comparisons.
  if key.fold { rest.lower() } else { rest }
}

pure number_prefix(count: Int) -> Str {
  let text = f"{count}"
  let pad = if text.byte_len() < 7 { "       ".byte_slice(0, length: 7 - text.byte_len()) } else { "" }

  f"{pad}{text} "
}

proc print_counted_group(line: Bytes, count: Int, select: Selection, mark: Bytes, printed: Int) [process, env, io] -> Int {
  let selected = (count == 1 and select.unique) or (count > 1 and select.first)

  return printed when ! selected

  gnu.write_bytes(bytes.concat([bytes.from_text(number_prefix(count)), line, mark]))
  printed + 1
}

proc count_record(state: CountState, line: Bytes, key: Key, select: Selection, mark: Bytes) [error, process, env, io] -> CountState {
  let compare = key_of(line, key)

  return {...state, count: state.count + 1} when state.active and compare == state.compare

  let printed = if state.active {
    print_counted_group(state.line, state.count, select, mark, state.printed)
  } else {
    state.printed
  }

  {line: line, compare: compare, count: 1, printed: printed, active: true}
}

proc source_for(name: Bytes) -> Result[tio.Source, Error] {
  if let Ok(text) = name.utf8() { return tio.open_source(text) }
  let target = (name as Path).resolve()?
  tio.source_of(target.display(), target)
}

proc name_error(name: Bytes, failure: Error) {
  if let Ok(text) = name.utf8() { gnu.name_error(text, failure) } else { gnu.error(f"{gnu.quote_bytes(name, always: false)}: {gnu.strerror(failure)}") }
}

proc main(...raw_argv: List[Bytes]) [fs, process, env, error, io] {
  let prepared = gnu.prepare_arguments(raw_argv)
  let argv = prepared.text
  if let option = invalid_obsolete_short(argv, prepared.raw) {
    if let Ok(text) = option.utf8() {
      gnu.error(f"invalid option -- '{text}'")
    } else {
      io.write_stderr_bytes(bytes.concat([bytes.from_text(f"{gnu.prog()}: invalid option -- '"), option, b"'\n"]))
      io.flush_stderr()
    }
    gnu.try_help()
    exit 1
  }

  let opts: UniqOptions = cli.applet(
    modernize(argv),
    {
      gnu: {status: 1},
      count: {form: "-c --count", default: false},
      repeated: {form: "-d --repeated", default: false},
      all_dups: {form: "-D", default: false, conflicts: ["all_repeated"]},
      all_repeated: {form: "--all-repeated[=METHOD]", default: "", optional_default: "none", conflicts: ["all_dups"]},
      skip_fields: {form: "-f --skip-fields N", numeric: true},
      group: {form: "--group[=METHOD]", default: "", optional_default: "separate"},
      ignore_case: {form: "-i --ignore-case", default: false},
      skip_chars: {form: "-s --skip-chars N"},
      unique: {form: "-u --unique", default: false},
      zero: {form: "-z --zero-terminated", default: false},
      check_chars: {form: "-w --check-chars N"},
      help: {form: "--help", default: false, stop: true},
      version: {form: "--version", default: false, stop: true},
      files: {form: "...FILE"},
    },
  )?

  if opts.help {
    gnu.help(USAGE)
    return
  }

  if opts.version {
    gnu.version("uniq")
    return
  }

  if opts.files.len() > 2 {
    let extra = gnu.argument_bytes(opts.files[2], prepared.raw)
    if let Ok(text) = extra.utf8() { gnu.extra_operand(text) } else { gnu.usage_error(f"extra operand {gnu.quote_value_bytes(extra)}") }
  }

  let dups = opts.all_dups or opts.all_repeated != ""
  let grouping = opts.group != ""
  let group_method = if grouping {
    method_or_die("--group", opts.group, ["prepend", "append", "separate", "both"], prepared.raw)
  } else {
    ""
  }
  let dup_method = if opts.all_repeated != "" {
    method_or_die("--all-repeated", opts.all_repeated, ["none", "prepend", "separate"], prepared.raw)
  } else {
    "none"
  }

  if grouping and (opts.count or opts.repeated or opts.unique or dups) {
    gnu.usage_error("--group is mutually exclusive with -c/-d/-D/-u")
  }

  if dups and opts.count {
    gnu.usage_error("printing all duplicated lines and repeat counts is meaningless")
  }

  let key: Key = Key(
    fields: if opts.skip_fields == null {
      0
    } else {
      size_or_die(opts.skip_fields, "invalid number of fields to skip", prepared.raw)
    },
    skip: if opts.skip_chars == null {
      0
    } else {
      size_or_die(opts.skip_chars, "invalid number of bytes to skip", prepared.raw)
    },
    width: if opts.check_chars == null {
      -1
    } else {
      size_or_die(opts.check_chars, "invalid number of bytes to compare", prepared.raw)
    },
    fold: opts.ignore_case,
    utf8: utf8_locale(),
  )

  let select: Selection = Selection(
    unique: ! opts.repeated and ! dups,
    first: ! opts.unique,
    later: dups,
    delimit: if grouping {
      group_method
    } else {
      dup_method
    },
    group: grouping,
    counts: opts.count,
  )

  let input_name = gnu.argument_bytes(opts.files.get(0) ?? "-", prepared.raw)
  let output_name = gnu.argument_bytes(opts.files.get(1) ?? "-", prepared.raw)
  let sep = if opts.zero { 0 } else { 10 }
  let mark = bytes.from_ints([sep])?

  if opts.count and output_name == b"-" {
    guard let source = source_for(input_name) else { |failure|
      name_error(input_name, failure)
      exit 1
    }

    var offset = 0
    var pending = b""
    var state: CountState = CountState(line: b"", compare: b"", count: 0, printed: 0, active: false)

    loop {
      guard let chunk = tio.read_chunk(source, offset) else { |failure|
        name_error(input_name, failure)
        exit 1
      }

      break when chunk.is_empty()
      offset += chunk.len()

      var data = bytes.concat([pending, chunk])

      # Bulk-count exact records only when no option transforms the comparison key.
      if key.fields == 0 and key.skip == 0 and key.width < 0 and ! key.fold {
        if let end = data.find(mark) {
          let line = data[0..end]
          let pattern = bytes.concat([line, mark])
          let copies = bytes.repeat_prefix_count(data, pattern)?

          if copies > 1 {
            state = count_record(state, line, key, select, mark)
            state = {...state, count: state.count + copies - 1}
            data = data[copies * pattern.len()..]
          }
        }
      }

      var start = 0

      if sep == 10 {
        for item in data.lines() {
          let end = start + item.len()
          let after = data.byte_at(end) ?? -1
          let crlf = after == 13 and (data.byte_at(end + 1) ?? -1) == 10

          if after == 10 or crlf {
            let line = data[start..end + (if crlf { 1 } else { 0 })]
            state = count_record(state, line, key, select, mark)
            start = end + (if crlf { 2 } else { 1 })
          } else {
            break
          }
        }
      } else {
        let records = data.split(mark)

        for record in records[..records.len() - 1] {
          state = count_record(state, record, key, select, mark)
          start += record.len() + 1
        }
      }

      pending = data[start..]
    }

    if ! pending.is_empty() {
      state = count_record(state, pending, key, select, mark)
    }

    if state.active {
      let _ = print_counted_group(state.line, state.count, select, mark, state.printed)
    }

    return
  }

  guard let source = source_for(input_name) else { |failure|
    name_error(input_name, failure)
    exit 1
  }

  # A line goes out once it is known whether it is wanted, so that `uniq` keeps
  # up with a pipe that stays open. Without an option that asks for the end of a
  # group, that is with its first line.
  let at_once = select.unique and select.first and ! select.later and ! select.group and ! select.counts
  let keeps_all = select.group or select.later
  let to_output = output_name == b"-"
  var feed: tio.Feed = tio.Feed(source:, offset: 0, held: [], mark: sep)
  var out = []
  var bunch = []
  var size = 0
  var group_key = b""
  var printed = 0
  var ended = false

  while ! ended {
    guard let step = tio.next_records(feed) else { |failure|
      name_error(input_name, failure)
      exit 1
    }
    feed = step.feed
    ended = step.ended
    let records = split_records(step.data, sep)

    for index in range(records.len() + (if ended { 1 } else { 0 })) {
      let line = if index < records.len() { records[index] } else { b"" }
      let same = index < records.len() and size > 0 and key_of(line, key) == group_key

      if same {
        size += 1
        if keeps_all { bunch += [line] }
        continue
      }

      if size > 0 and ! at_once {
        var lines = []

        if select.group {
          lines = bunch
        } else if select.later {
          if size > 1 {
            lines = if select.first { bunch } else { bunch[..size - 1] }
          }
        } else if (size == 1 and select.unique) or (size > 1 and select.first) {
          lines = [bunch[0]]
        }

        if ! lines.is_empty() {
          let before = select.delimit == "prepend" or select.delimit == "both" or (select.delimit == "separate" and printed > 0)

          if before {
            out += [mark]
          }

          for item in lines {
            if select.counts {
              out += [bytes.from_text(number_prefix(size))]
            }

            out += [item, mark]
          }

          if select.delimit == "append" {
            out += [mark]
          }

          printed += 1
        }
      }

      if index < records.len() {
        bunch = [line]
        size = 1
        group_key = key_of(line, key)
        if at_once { out += [line, mark] }
      }
    }

    if to_output and ! out.is_empty() {
      gnu.write_bytes(bytes.concat(out))
      out = []
    }
  }

  if select.delimit == "both" and printed > 0 {
    out += [mark]
  }

  let result = bytes.concat(out)

  if to_output {
    if ! result.is_empty() { gnu.write_bytes(result) }
    return
  }

  if let Err(failure) = (output_name as Path).write(result) {
    name_error(output_name, failure)
    exit 1
  }
}
