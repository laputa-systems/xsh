#!/bin/xsh
use lib.gnu
use lib.text_a2 as text
use lib.textio_a1 as tio

const USAGE = """Usage: join [OPTION]... FILE1 FILE2
For each pair of input lines with identical join fields, write a line to
standard output.  The default join field is the first, delimited by blanks.

When FILE1 or FILE2 (not both) is -, read standard input.

  -a FILENUM        also print unpairable lines from file FILENUM, where
                      FILENUM is 1 or 2, corresponding to FILE1 or FILE2
  -e EMPTY          replace missing input fields with EMPTY
  -i, --ignore-case  ignore differences in case when comparing fields
  -j FIELD          equivalent to '-1 FIELD -2 FIELD'
  -o FORMAT         obey FORMAT while constructing output line
  -t CHAR           use CHAR as input and output field separator
  -v FILENUM        like -a FILENUM, but suppress joined output lines
  -1 FIELD          join on this FIELD of file 1
  -2 FIELD          join on this FIELD of file 2
  --check-order     check that the input is correctly sorted, even
                      if all input lines are pairable
  --nocheck-order   do not check that the input is correctly sorted
  --header          treat the first line in each file as field headers,
                      print them without trying to pair them
  -z, --zero-terminated     line delimiter is NUL, not newline
      --help        display this help and exit
      --version     output version information and exit

Unless -t CHAR is given, leading blanks separate fields and are ignored,
else fields are separated by CHAR.  Any FIELD is a field number counted
from 1.  FORMAT is one or more comma or blank separated specifications,
each being 'FILENUM.FIELD' or '0'.  Default FORMAT outputs the join field,
the remaining fields from FILE1, the remaining fields from FILE2, all
separated by CHAR.  If FORMAT is the keyword 'auto', then the first
line of each file determines the number of fields output for each file.

Important: FILE1 and FILE2 must be sorted on the join fields.
E.g., use "sort -k 1b,1" if 'join' has no options,
or use "join -t ''" if 'sort' has no options.
Note, comparisons honor the rules specified by 'LC_COLLATE'.
If the input is not sorted and some lines cannot be joined, a
warning message will be given.
"""

type JoinOptions = {
  unpaired: List[Str],
  empty: List[Str],
  ignore_case: Bool,
  both: List[Str],
  format: List[Str],
  tab: List[Str],
  only: List[Str],
  first: List[Str],
  second: List[Str],
  check_order: Bool,
  nocheck_order: Bool,
  header: Bool,
  zero: Bool,
  help: Bool,
  version: Bool,
  files: List[Str],
}

# One output field: file 0 is the join field, otherwise FILE.FIELD (0-based).
type Spec = {file: Int, field: Int}

# How a line is split (`blank`, `line`, or `sep`) and how output is assembled.
type Layout = {mode: Str, sep: Bytes, out_sep: Bytes, specs: List[Spec], filler: Bytes, keys: List[Int]}

# Everything read from one input: the lines, their fields, and the key of each
# line as compared (case folded when -i).
type Input = {name: Str, texts: List[Bytes], fields: List[List[Bytes]], keys: List[Bytes]}

# Order-check state: whether each file already drew a warning, and whether an
# unpairable line has been seen (the default check starts then).
type Flags = {warned: List[Bool], unpairable: Bool}

# LC_ALL overrides LC_COLLATE, which overrides LANG; an unset or empty value is skipped.
proc collates_in_c() [env] -> Bool {
  for name in ["LC_ALL", "LC_COLLATE", "LANG"] {
    let found = env.get_or(name, "") ?? ""

    return found == "C" or found == "POSIX" or found.starts_with("C.") when found != ""
  }

  true
}

pure field_separator_size(line: Bytes, at: Int, utf8: Bool) -> Int {
  let value = line.byte_at(at) ?? 0
  return 1 when value == 32 or value == 9 or value == 10
  return 0 when ! utf8 or value < 128
  text.blank_size(line, at)
}

pure alphanumeric_key(text: Str) -> Str {
  rx"[^0-9A-Za-z]".replace(text, with: "").lower()
}

# -1, 0 or 1 by unsigned byte order, shorter first. Outside the C collation,
# UTF-8 keys first compare with punctuation and case ignored, as the usual
# collations do; byte order breaks the tie, so distinct keys never compare equal.
# Keys that are not UTF-8 always compare by bytes.
pure order(left: Bytes, right: Bytes, collate_c: Bool) -> Int {
  if ! collate_c {
    if let [Ok(a), Ok(b)] = [left.utf8(), right.utf8()] {
      let ka = alphanumeric_key(a)
      let kb = alphanumeric_key(b)

      return -1 when ka < kb
      return 1 when ka > kb
    }
  }

  let found = left.compare(right)

  return 0 when found.equal
  return -1 when found.left < found.right

  1
}

# The character locale determines whether a delimiter can span UTF-8 bytes.
proc utf8_locale() [env] -> Bool {
  for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
    let value = env.get_or(name, "") ?? ""
    if value != "" {
      let lower = value.lower()
      return lower.find("utf-8") != null or lower.find("utf8") != null
    }
  }
  false
}

# The fields of one line, following GNU join's `xfields`.
pure split_fields(line: Bytes, layout: Layout, utf8: Bool) -> List[Bytes] {
  let total = line.len()

  return [] when total == 0
  return [line] when layout.mode == "line"
  return line.split(layout.sep) when layout.mode == "sep"

  if let Ok(decoded) = line.utf8() {
    # Keep the valid-string regex path; the multibyte class is the same
    # locale blank set as text.blank_size, plus the embedded record newline.
    let fields = if utf8 {
      rx"[^ \t\n\x{1680}\x{2000}-\x{2006}\x{2008}-\x{200a}\x{205f}\x{3000}]+".find(decoded)
    } else {
      rx"[^ \t\n]+".find(decoded)
    }
    return [bytes.from_text(hit.text) for hit in fields]
  }

  var first = 0

  while first < total {
    let size = field_separator_size(line, first, utf8)
    break when size == 0
    first += size
  }

  return [] when first == total

  collect {
    var at = first
    var more = true

    while more {
      let start = at

      while at < total and field_separator_size(line, at, utf8) == 0 {
        at += 1
      }

      yield line[start..at]

      if at == total {
        more = false
      } else {
        while at < total {
          let size = field_separator_size(line, at, utf8)
          break when size == 0
          at += size
        }

        if at == total {
          more = false
        }
      }
    }
  }
}

# Match the bytewise uppercase order of GNU join -i in C/POSIX and common
# UTF-8 locales. Ignore locale-specific mappings; never expand high bytes.
pure fold_valid(text: Str) -> Bytes {
  bytes.from_text(text.translate("abcdefghijklmnopqrstuvwxyz", "ABCDEFGHIJKLMNOPQRSTUVWXYZ"))
}

pure fold_chunk(text: Bytes) -> Result[Bytes] {
  if let Ok(plain) = text.utf8() {
    return Ok(fold_valid(plain))
  }

  bytes.from_ints([{
    let byte = text.byte_at(index) ?? 0
    if byte >= 97 and byte <= 122 { byte - 32 } else { byte }
  } for index in range(text.len())])
}

pure fold(text: Bytes) -> Result[Bytes] {
  let size = 8192
  return fold_chunk(text) when text.len() <= size
  if let Ok(plain) = text.utf8() { return Ok(fold_valid(plain)) }

  # A mostly valid huge key should not need one interpreted Int per byte.
  # Split bytes, not characters: the fallback preserves any split UTF-8 bytes.
  let count = 1 + (text.len() - 1) / size
  let chunks = [{
    let start = index * size
    let end = if index + 1 == count { text.len() } else { start + size }
    fold_chunk(text[start..end])?
  } for index in range(count)]
  Ok(bytes.concat(chunks))
}

# A file name in input-order messages: its text, or its quoted bytes when it is
# not valid UTF-8.
proc shown_name(raw: Bytes) [env] -> Str {
  if let Ok(text) = raw.utf8() {
    return text
  }

  gnu.quote_bytes(raw, always: false)
}

# An operand in usage messages, quoted as `quote` does for text.
proc quoted_operand(raw: Bytes) [env] -> Str {
  if let Ok(text) = raw.utf8() {
    return gnu.quote(text)
  }

  gnu.quote_bytes(raw, always: true)
}

# Text names go through the text reader; other names are opened by their bytes
# so the file system receives the exact operand.
proc read_input(name: Bytes) [fs, process, env, error, io] -> Bytes {
  if let Ok(text) = name.utf8() {
    guard let data = gnu.read_operand(text) else { |failure|
      gnu.name_error(text, failure)
      exit 1
    }

    return data
  }

  let target = name as Path
  guard let data = target.read_bytes() else { |failure|
    gnu.error(f"{gnu.quote_bytes(name, always: false)}: {gnu.strerror(failure)}")
    exit 1
  }

  data
}

# Records of `data` separated by `sep`; a final unterminated record counts.
pure split_records(data: Bytes, sep: Int) -> List[Bytes] {
  let parts = data.split(if sep == 0 { b"\0" } else { b"\n" })
  if parts[-1].is_empty() { parts[..parts.len() - 1] } else { parts }
}

pure field_value(fields: List[Bytes], index: Int, filler: Bytes) -> Bytes {
  if index < fields.len() {
    let found = fields[index]

    return found unless found.is_empty()
  }

  filler
}

# The output line for a pair of lines; `blank` marks the side that is absent
# (an unpairable line from the other file).
pure join_line(left: List[Bytes], right: List[Bytes], blank1: Bool, layout: Layout) -> List[Bytes] {
  let parts: List[Bytes] = collect {
    if ! layout.specs.is_empty() {
      for item in layout.specs {
        if item.file == 0 {
          yield if blank1 {
            field_value(right, layout.keys[1], layout.filler)
          } else {
            field_value(left, layout.keys[0], layout.filler)
          }
        } else if item.file == 1 {
          yield field_value(left, item.field, layout.filler)
        } else {
          yield field_value(right, item.field, layout.filler)
        }
      }
    } else {
      yield if blank1 {
        field_value(right, layout.keys[1], layout.filler)
      } else {
        field_value(left, layout.keys[0], layout.filler)
      }

      for index in range(left.len()) {
        yield field_value(left, index, layout.filler) when index != layout.keys[0]
      }

      for index in range(right.len()) {
        yield field_value(right, index, layout.filler) when index != layout.keys[1]
      }
    }
  }

  parts
}

# Report a line that sorts before its predecessor: a warning (once per file),
# or fatal with --check-order.
proc disorder(flags: Flags, side: Int, text: Bytes, name: Str, number: Int, checking: Str) [process, env] -> Flags {
  gnu.error(f"{name}:{number}: is not sorted: {text.utf8() ?? "(not valid UTF-8)"}")

  if checking == "always" {
    exit 1
  }

  var warned = flags.warned

  warned[side] = true

  {...flags, warned: warned}
}

proc emit(parts: List[Bytes], layout: Layout, eol: Bytes) [process, env, io] -> Unit {
  let pieces: List[Bytes] = collect {
    for index in range(parts.len()) {
      yield layout.out_sep when index > 0

      yield parts[index]
    }
  }

  gnu.write_bytes(bytes.concat([@pieces, eol]))
}

# A field number: 1-based digits, a huge value clamps. Returns the 0-based
# index.
proc field_number(text: Str) [process, env] -> Int {
  if ! rx"^[0-9]+$".matches(text) or rx"^0+$".matches(text) {
    gnu.error(f"invalid field number: {gnu.quote(text)}")
    exit 1
  }

  (text.parse_int() ?? tio.MAX_COUNT) - 1
}

proc file_number(text: Str) [process, env] -> Int {
  return 0 when text == "1"
  return 1 when text == "2"

  gnu.error(f"invalid field number: {gnu.quote(text)}")
  exit 1
}

proc separator_value(raw: Bytes) -> Bytes {
  return b"\n" when raw.is_empty()
  return b"\0" when raw == b"\\0"
  return raw when raw.len() == 1

  if let Ok(text) = raw.utf8() {
    return raw when utf8_locale() and text.count_chars() == 1
  }

  gnu.error(f"multi-character tab {gnu.quote_value_bytes(raw)}")
  exit 1
}

proc parse_format(items: List[Str]) [process, env] -> List[Spec] {
  let specs: List[Spec] = collect {
    for item in items {
      let words = item.replace(",", with: " ").replace("\t", with: " ").split(" ")
      var seen = false

      for word in words {
        continue when word == "" and words.len() > 1

        seen = true

        if word == "0" {
          yield {file: 0, field: 0}
          continue
        }

        if word.starts_with("0") {
          gnu.error(f"invalid field specifier: {gnu.quote(word)}")
          exit 1
        }

        if word == "" or ! (word.starts_with("1") or word.starts_with("2")) {
          gnu.error(f"invalid file number in field spec: {gnu.quote(word)}")
          exit 1
        }

        if word.byte_len() < 2 or word.byte_slice(1, length: 1) != "." {
          gnu.error(f"invalid field specifier: {gnu.quote(word)}")
          exit 1
        }

        yield {file: if word.starts_with("1") { 1 } else { 2 }, field: field_number(word.byte_slice(2))}
      }

      if ! seen {
        gnu.error("invalid file number in field spec: ''")
        exit 1
      }
    }
  }

  specs
}

# `-j1 FIELD` and `-j2 FIELD` are the old spellings of `-1 FIELD` and `-2 FIELD`.
pure modernize(argv: List[Str]) -> List[Str] {
  var options = true

  let out: List[Str] = collect {
    for item in argv {
      if item == "--" {
        options = false
      }

      yield if options and item == "-j1" { "-1" } else if options and item == "-j2" { "-2" } else { item }
    }
  }

  out
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: JoinOptions = cli.applet(
    modernize(prepared.text),
    {
      gnu: {status: 1},
      unpaired: {form: "-a FILENUM", repeated: true},
      empty: {form: "-e EMPTY", repeated: true},
      ignore_case: {form: "-i --ignore-case", default: false},
      both: {form: "-j FIELD", repeated: true},
      format: {form: "-o FORMAT", repeated: true},
      tab: {form: "-t CHAR", repeated: true},
      only: {form: "-v FILENUM", repeated: true},
      first: {form: "-1 FIELD", repeated: true},
      second: {form: "-2 FIELD", repeated: true},
      check_order: {form: "--check-order", default: false, conflicts: ["nocheck_order"]},
      nocheck_order: {form: "--nocheck-order", default: false, conflicts: ["check_order"]},
      header: {form: "--header", default: false},
      zero: {form: "-z --zero-terminated", default: false},
      help: {form: "--help", default: false, stop: true},
      version: {form: "--version", default: false, stop: true},
      files: {form: "...FILE"},
    },
  )?

  var filler = b""
  for index in range(opts.empty.len()) {
    let value = gnu.argument_bytes(opts.empty[index], prepared.raw)
    if index == 0 {
      filler = value
    } else if value != filler {
      gnu.error("conflicting empty-field replacement strings")
      exit 1
    }
  }

  var separator = null
  var out_sep = b" "
  for text in opts.tab {
    let raw = gnu.argument_bytes(text, prepared.raw)
    let next = separator_value(raw)
    if let prior = separator {
      guard prior == next else {
        gnu.error("incompatible tabs")
        exit 1
      }
    }

    separator = next
    # An empty spelling selects whole records without replacing the output separator.
    out_sep = next unless raw.is_empty()
  }

  if opts.help {
    gnu.help(USAGE)
    return
  }

  if opts.version {
    gnu.version("join")
    return
  }

  if opts.files.is_empty() {
    gnu.missing_operand()
  }

  if opts.files.len() == 1 {
    gnu.usage_error(f"missing operand after {quoted_operand(gnu.argument_bytes(opts.files[0], prepared.raw))}")
  }

  if opts.files.len() > 2 {
    gnu.usage_error(f"extra operand {quoted_operand(gnu.argument_bytes(opts.files[2], prepared.raw))}")
  }

  var key1 = -1
  var key2 = -1

  for text in opts.both {
    let value = field_number(text)

    if key1 >= 0 and key1 != value {
      gnu.error(f"incompatible join fields {key1}, {value}")
      exit 1
    }

    key1 = value
    key2 = value
  }

  for text in opts.first {
    let value = field_number(text)

    if key1 >= 0 and key1 != value {
      gnu.error(f"incompatible join fields {key1}, {value}")
      exit 1
    }

    key1 = value
  }

  for text in opts.second {
    let value = field_number(text)

    if key2 >= 0 and key2 != value {
      gnu.error(f"incompatible join fields {key2}, {value}")
      exit 1
    }

    key2 = value
  }

  var print1 = false
  var print2 = false

  for text in opts.unpaired + opts.only {
    if file_number(text) == 0 {
      print1 = true
    } else {
      print2 = true
    }
  }

  let pairable = opts.only.is_empty()
  let sep = separator ?? b""
  let mode = if sep.is_empty() { "blank" } else if sep == b"\n" { "line" } else { "sep" }

  var autoformat = ! opts.format.is_empty()
  let items: List[Str] = collect {
    for text in opts.format {
      if text != "auto" {
        autoformat = false
        yield text
      }
    }
  }

  if ! items.is_empty() {
    autoformat = false
  }

  if opts.files[0] == "-" and opts.files[1] == "-" {
    gnu.error("both files cannot be standard input")
    exit 1
  }

  let layout: Layout = Layout(
    mode:,
    sep:,
    out_sep:,
    specs: parse_format(items),
    filler:,
    keys: [if key1 < 0 { 0 } else { key1 }, if key2 < 0 { 0 } else { key2 }],
  )

  let eol_value = if opts.zero { 0 } else { 10 }
  let eol = bytes.from_ints([eol_value])?
  let utf8 = utf8_locale()
  let inputs: List[Input] = collect {
    for side in [0, 1] {
      let raw_name = gnu.argument_bytes(opts.files[side], prepared.raw)
      let texts = read_input(raw_name) |> split_records(_, eol_value)
      let fields = [split_fields(text, layout, utf8) for text in texts]
      let keys = [
        field_value(row, layout.keys[side], b"")
        for row in fields
      ]

      yield {
        name: shown_name(raw_name),
        texts: texts,
        fields: fields,
        keys: if opts.ignore_case { [fold(key)? for key in keys] } else { keys },
      }
    }
  }

  var layout_out = layout

  if autoformat {
    var specs: List[Spec] = [{file: 0, field: 0}]

    for side in [0, 1] {
      if ! inputs[side].fields.is_empty() {
        for index in range(inputs[side].fields[0].len()) {
          if index != layout.keys[side] {
            specs += [{file: side + 1, field: index}]
          }
        }
      }
    }

    layout_out = {...layout, specs: specs}
  }

  let checking = if opts.check_order { "always" } else if opts.nocheck_order { "never" } else { "default" }
  let collate_c = opts.ignore_case or collates_in_c()
  let counts = [inputs[0].texts.len(), inputs[1].texts.len()]
  let ks = [inputs[0].keys, inputs[1].keys]
  let ts = [inputs[0].texts, inputs[1].texts]
  let rows = [inputs[0].fields, inputs[1].fields]
  let names = [inputs[0].name, inputs[1].name]
  var flags: Flags = Flags([false, false], false)
  var next: List[Int] = [0, 0]
  var head: List[Int] = [-1, -1]
  var start: List[Int] = [0, 0]

  if opts.header {
    let has1 = counts[0] > 0
    let has2 = counts[1] > 0

    if has1 or has2 {
      emit(
        join_line(
          if has1 {
            rows[0][0]
          } else {
            []
          },
          if has2 {
            rows[1][0]
          } else {
            []
          },
          ! has1,
          layout_out,
        ),
        layout_out,
        eol,
      )
    }

    start = [if has1 { 1 } else { 0 }, if has2 { 1 } else { 0 }]
    next = start
  }

  # Taking the next line of a file checks it against the one before it; the
  # check starts once an unpairable line has been seen, or always with
  # --check-order.
  for side in [0, 1] {
    let idx = next[side]

    if idx < counts[side] {
      let watch = checking == "always" or (checking == "default" and flags.unpairable)

      if watch and idx > start[side] and ! flags.warned[side] and order(ks[side][idx - 1], ks[side][idx], collate_c) > 0 {
        flags = disorder(flags, side, ts[side][idx], names[side], idx + 1, checking)
      }

      head[side] = idx
      next[side] = idx + 1
    }
  }

  while head[0] >= 0 and head[1] >= 0 {
    let step = order(ks[0][head[0]], ks[1][head[1]], collate_c)

    if step != 0 {
      let side = if step < 0 { 0 } else { 1 }
      let wanted = if side == 0 { print1 } else { print2 }

      if wanted {
        let row = rows[side][head[side]]
        emit(
          join_line(if side == 0 { row } else { [] }, if side == 1 { row } else { [] }, side == 1, layout_out),
          layout_out,
          eol,
        )
      }

      let idx = next[side]

      if idx < counts[side] {
        let watch = checking == "always" or (checking == "default" and flags.unpairable)

        if watch and idx > start[side] and ! flags.warned[side] and order(ks[side][idx - 1], ks[side][idx], collate_c) > 0 {
          flags = disorder(flags, side, ts[side][idx], names[side], idx + 1, checking)
        }

        head[side] = idx
        next[side] = idx + 1
      } else {
        head[side] = -1
      }

      # The check for the next line runs before the first unpairable line is
      # noted, as in GNU.
      flags = {...flags, unpairable: true}

      continue
    }

    var groups: List[List[Int]] = [[head[0]], [head[1]]]
    var ahead: List[Int] = [-1, -1]

    for side in [0, 1] {
      var more = true

      while more and next[side] < counts[side] {
        let idx = next[side]
        let watch = checking == "always" or (checking == "default" and flags.unpairable)

        if watch and idx > start[side] and ! flags.warned[side] and order(ks[side][idx - 1], ks[side][idx], collate_c) > 0 {
          flags = disorder(flags, side, ts[side][idx], names[side], idx + 1, checking)
        }

        next[side] = idx + 1

        if order(ks[side][idx], ks[side][head[side]], collate_c) == 0 {
          groups[side] += [idx]
        } else {
          ahead[side] = idx
          more = false
        }
      }
    }

    if pairable {
      for one in groups[0] {
        for two in groups[1] {
          emit(join_line(rows[0][one], rows[1][two], false, layout_out), layout_out, eol)
        }
      }
    }

    head = ahead
  }

  for side in [0, 1] {
    let wanted = if side == 0 { print1 } else { print2 }

    while head[side] >= 0 {
      if wanted {
        let row = rows[side][head[side]]
        emit(
          join_line(if side == 0 { row } else { [] }, if side == 1 { row } else { [] }, side == 1, layout_out),
          layout_out,
          eol,
        )
      }

      let idx = next[side]

      if idx < counts[side] {
        let watch = checking == "always" or (checking == "default" and flags.unpairable)

        if watch and idx > start[side] and ! flags.warned[side] and order(ks[side][idx - 1], ks[side][idx], collate_c) > 0 {
          flags = disorder(flags, side, ts[side][idx], names[side], idx + 1, checking)
        }

        head[side] = idx
        next[side] = idx + 1
      } else {
        head[side] = -1
      }
    }
  }

  if flags.warned[0] or flags.warned[1] {
    gnu.error("input is not in sorted order")
    exit 1
  }
}
