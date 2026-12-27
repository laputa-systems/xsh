##! Byte-preserving arguments, input, and text operations for core text applets.
use gnu
use textio_a1 as tio

# Text in which every byte takes one column.
const PLAIN = rx"^[ -~]*$"

# Combining and wide character ranges used by the byte-preserving renderers.
const ZERO = rx"[\x{300}-\x{36f}\x{483}-\x{489}\x{591}-\x{5bd}\x{5bf}\x{5c1}\x{5c2}\x{5c4}\x{5c5}\x{5c7}\x{610}-\x{61a}\x{64b}-\x{65f}\x{670}\x{6d6}-\x{6dc}\x{6df}-\x{6e4}\x{6e7}\x{6e8}\x{6ea}-\x{6ed}\x{711}\x{730}-\x{74a}\x{7a6}-\x{7b0}\x{900}-\x{902}\x{93a}\x{93c}\x{941}-\x{948}\x{94d}\x{951}-\x{957}\x{962}\x{963}\x{e31}\x{e34}-\x{e3a}\x{e47}-\x{e4e}\x{200b}-\x{200f}\x{2060}-\x{2064}\x{20d0}-\x{20f0}\x{fe00}-\x{fe0f}\x{fe20}-\x{fe2f}\x{feff}\x{1ab0}-\x{1aff}\x{1dc0}-\x{1dff}]"
const WIDE = rx"[\x{1100}-\x{115f}\x{231a}\x{231b}\x{2329}\x{232a}\x{23e9}-\x{23ec}\x{23f0}\x{23f3}\x{25fd}\x{25fe}\x{2614}\x{2615}\x{2648}-\x{2653}\x{267f}\x{2693}\x{26a1}\x{26aa}\x{26ab}\x{26bd}\x{26be}\x{26c4}\x{26c5}\x{26ce}\x{26d4}\x{26ea}\x{26f2}\x{26f3}\x{26f5}\x{26fa}\x{26fd}\x{2705}\x{270a}\x{270b}\x{2728}\x{274c}\x{274e}\x{2753}-\x{2755}\x{2757}\x{2795}-\x{2797}\x{27b0}\x{27bf}\x{2b1b}\x{2b1c}\x{2b50}\x{2b55}\x{2e80}-\x{303e}\x{3041}-\x{33ff}\x{3400}-\x{4dbf}\x{4e00}-\x{9fff}\x{a000}-\x{a4cf}\x{a960}-\x{a97f}\x{ac00}-\x{d7a3}\x{f900}-\x{faff}\x{fe10}-\x{fe19}\x{fe30}-\x{fe6f}\x{ff00}-\x{ff60}\x{ffe0}-\x{ffe6}\x{1f300}-\x{1f64f}\x{1f900}-\x{1f9ff}\x{20000}-\x{3fffd}]"


## Successful input and whether any operand failed.
export type Input = {data: Bytes, failed: Bool}

## Parser strings paired with original argv bytes and offsets for attached values.
export type RawArguments = {values: List[Str], original: List[Bytes], value_offsets: List[Int]}

pure inline_value_prefix(raw: Bytes, options: List[Str]) -> Str? {
  for option in options {
    let option_bytes = bytes.from_text(option)
    if option.starts_with("--") {
      let prefix = bytes.concat([option_bytes, b"="])
      return option + "=" when raw.len() > prefix.len() and raw[..prefix.len()] == prefix
    } else if raw.len() > option_bytes.len() and raw[..option_bytes.len()] == option_bytes {
      return option
    }
  }
  null
}

## Keep invalid UTF-8 operands in a form the string option parser can carry.
export pure normalize_arguments(original: List[Bytes], inline_value_options: List[Str] = []) -> RawArguments {
  var options = true
  var values = []
  var value_offsets = []
  for at in range(original.len()) {
    let raw = original[at]
    if raw == b"--" {
      options = false
      values += ["--"]
      value_offsets += [0]
    } else if let Ok(value) = raw.utf8() {
      values += [value]
      value_offsets += [0]
    } else if options and raw.starts_with(b"-") {
      if let prefix = inline_value_prefix(raw, inline_value_options) {
        values += [prefix + f"\u{0}xsh-raw-arg:{at}\u{0}"]
        value_offsets += [bytes.from_text(prefix).len()]
      } else {
        # Keep undecodable options in option space so the parser still rejects them.
        values += [f"--xsh-raw-arg:{at}"]
        value_offsets += [0]
      }
    } else {
      # NUL cannot occur in an OS argument, so this marker cannot alias a path.
      values += [f"\u{0}xsh-raw-arg:{at}\u{0}"]
      value_offsets += [0]
    }
  }
  {values: values, original: original, value_offsets: value_offsets}
}

## Restore a parsed argument's original bytes when it was not valid UTF-8.
export pure argument_bytes(arguments: RawArguments, value: Str) -> Bytes {
  for at in range(arguments.original.len()) {
    if value == f"\u{0}xsh-raw-arg:{at}\u{0}" or value == f"--xsh-raw-arg:{at}" {
      let raw = arguments.original[at]
      let offset = arguments.value_offsets[at]
      return raw[offset..]
    }
  }
  bytes.from_text(value)
}

## Restore path operands in the order returned by the option parser.
export pure argument_bytes_list(arguments: RawArguments, values: List[Str]) -> List[Bytes] {
  collect { for value in values { yield argument_bytes(arguments, value) } }
}

## Absolute stops and the continuation interval after the last stop.
export type Tabs = {stops: List[Int], interval: Int, relative: Bool}


## One UTF-8 character, or one undecodable byte, and its terminal width.
export type Character = {size: Int, width: Int}

## Decode one character without replacing invalid input bytes.
export pure character(data: Bytes, at: Int) -> Character {
  let lead = data.byte_at(at) ?? 0
  return {size: 1, width: if lead < 32 or lead == 127 { 0 } else { 1 }} when lead < 128
  let size = if lead >= 194 and lead <= 223 { 2 } else if lead >= 224 and lead <= 239 { 3 } else if lead >= 240 and lead <= 244 { 4 } else { 1 }
  return {size: 1, width: 1} when size == 1 or at + size > data.len()
  guard let decoded = data[at..at + size].utf8() else { |_| return {size: 1, width: 1} }
  let width = if ZERO.matches(decoded) or rx"[\x7f-\x9f]".matches(decoded) { 0 } else if WIDE.matches(decoded) { 2 } else { 1 }
  {size: size, width: width}
}

## Read operands in order and retain successful input after a read error.
export proc read(paths: List[Str]) [fs, process, env, error, io] -> Input {
  var failed = false
  let chunks = collect {
    for name in if paths.is_empty() { ["-"] } else { paths } {
      match gnu.read_operand(name) {
        Ok(data) => { yield data }
        Err(failure) => { gnu.name_error(name, failure); failed = true }
      }
    }
  }
  {data: bytes.concat(chunks), failed: failed}
}

## Read a byte-preserving operand; `-` consumes standard input.
export proc read_operand_bytes(name: Bytes) [fs, error, io] -> Result[Bytes, Error] {
  return io.stdin_bytes() when name == b"-"
  Path.parse_bytes(name)?.read_bytes()
}

## Report an operand read failure while keeping its original bytes.
export proc name_error_bytes(name: Bytes, failure: Error) [process, env] -> Result[Unit, Error] {
  gnu.error(f"{gnu.quote_bytes(name, always: false)}: {gnu.strerror(failure)}")
}

## Read the parsed path operands without decoding their original bytes.
export proc read_arguments(arguments: RawArguments, paths: List[Str]) [fs, process, env, error, io] -> Input {
  var failed = false
  let chunks = collect {
    for value in if paths.is_empty() { ["-"] } else { paths } {
      let name = argument_bytes(arguments, value)
      match read_operand_bytes(name) {
        Ok(data) => { yield data }
        Err(failure) => { name_error_bytes(name, failure); failed = true }
      }
    }
  }
  {data: bytes.concat(chunks), failed: failed}
}

## How `expand` (`to_spaces`) or `unexpand` changes blanks. `every` takes in the
## blanks behind the first other character of a line.
export type TabChange = {to_spaces: Bool, stops: Tabs, every: Bool, by_bytes: Bool}

proc changed_tabs(data: Bytes, change: TabChange) [process, env, error, io] -> Bytes {
  if change.to_spaces { expand(data, change.stops, ! change.every, gnu_controls: true) } else { unexpand(data, change.stops, change.every, by_bytes: change.by_bytes) }
}

## Writes the input with its blanks changed, in whole lines and as they come.
## The operands follow each other as one text, so a last line without an end
## goes on in the next one. Returns whether one of them could not be read.
export proc write_tabs(arguments: RawArguments, paths: List[Str], change: TabChange) [fs, process, env, error, io] -> Bool {
  var failed = false
  var open_end = []
  for value in if paths.is_empty() { ["-"] } else { paths } {
    let name = argument_bytes(arguments, value)
    guard let opened = tio.open_feed(name) else { |failure|
      name_error_bytes(name, failure)
      failed = true
      continue
    }
    var feed: tio.Feed = {...opened, held: open_end}
    open_end = []
    loop {
      guard let step = tio.next_records(feed) else { |failure|
        name_error_bytes(name, failure)
        failed = true
        break
      }
      feed = step.feed
      if step.ended {
        open_end = if step.data.is_empty() { [] } else { [step.data] }
        break
      }
      gnu.write_bytes(changed_tabs(step.data, change))
    }
  }
  if ! open_end.is_empty() { gnu.write_bytes(changed_tabs(bytes.concat(open_end), change)) }
  failed
}

## Report a failed open with a byte-preserving file name.
export proc cannot_open_bytes(name: Bytes, failure: Error) [process, env] -> Result[Unit, Error] {
  gnu.error(f"cannot open {gnu.quote_bytes(name)} for reading: {gnu.strerror(failure)}")
}

## Split on a byte delimiter, keeping an unterminated last record.
export pure records(data: Bytes, mark = 10) -> List[Bytes] {
  var start = 0
  collect {
    for at in range(data.len()) {
      if data.byte_at(at) == mark {
        yield data[start..at]
        start = at + 1
      }
    }
    yield data[start..] when start < data.len()
  }
}

## Repeat a character only when output requires it.
export pure padding(count: Int, character = " ") -> Str {
  return "" when count <= 0
  var remaining = count
  var block = character
  var result = ""
  while remaining > 0 {
    if remaining % 2 == 1 { result += block }
    remaining /= 2
    if remaining > 0 { block += block }
  }
  result
}

# Tab-list errors end with the diagnostic alone; GNU expand and unexpand print no usage hint for them.
proc tab_error(message: Str) [process, env] -> Unit {
  gnu.error(message)
  exit 1
}

## Parse GNU tab lists, including final /N and +N continuation stops.
export proc tabs(values: List[Str]) [process, env] -> Tabs {
  var stops = []
  var interval = 0
  var relative = false
  var last_marker = ""
  for value in values {
    for part in value.replace(",", with: " ").fields() {
      if interval > 0 { tab_error(f"{gnu.quote_value(last_marker)} specifier only allowed with the last value") }
      var prefix = 0
      var marker = ""
      while prefix < part.byte_len() and part.byte_slice(prefix, length: 1) in ["/", "+"] {
        marker = part.byte_slice(prefix, length: 1); prefix += 1
      }
      let extended = prefix > 0
      let digits = part.byte_slice(prefix)
      continue when digits == ""
      if ! rx"^[0-9]+$".matches(digits) {
        for offset in range(digits.byte_len()) {
          let mark = digits.byte_slice(offset, length: 1)
          if mark in ["/", "+"] { tab_error(f"{gnu.quote_value(mark)} specifier not at start of number: {gnu.quote_value(digits.byte_slice(offset))}") }
        }
        var first_invalid = 0
        while first_invalid < digits.byte_len() and rx"^[0-9]$".matches(digits.byte_slice(first_invalid, length: 1)) { first_invalid += 1 }
        tab_error(f"tab size contains invalid character(s): {gnu.quote_value(digits.byte_slice(first_invalid))}")
      }
      guard let number = digits.parse_int() else { |_| tab_error(f"tab stop is too large {gnu.quote_value(digits)}"); exit 1 }
      continue when number == 0 and extended and ! stops.is_empty()
      if number <= 0 { tab_error("tab size cannot be 0") }
      if extended {
        interval = number
        last_marker = marker
        relative = marker == "+"
      } else {
        if ! stops.is_empty() and number <= stops[-1] { tab_error("tab sizes must be ascending") }
        stops += [number]
      }
    }
  }
  if stops.is_empty() and interval == 0 { interval = 8 }
  if stops.len() == 1 and interval == 0 { interval = stops[0]; stops = [] }
  {stops: stops, interval: interval, relative: relative}
}

## Return the next column or -1 when a finite tab list is exhausted.
export pure next_stop(column: Int, spec: Tabs) -> Int {
  for stop in spec.stops { return stop when stop > column }
  return -1 when spec.interval == 0
  let base = if spec.relative and ! spec.stops.is_empty() { spec.stops[-1] } else { 0 }
  let distance = spec.interval - (column - base) % spec.interval
  if column > 9223372036854775807 - distance { -1 } else { column + distance }
}

## Rewrite obsolete numeric options without changing operands after --.
export pure numeric_options(argv: List[Str], option: Str) -> List[Str] {
  var enabled = true
  var value = false
  let long = if option == "-w" { "--width" } else { "--tabs" }
  collect {
    for item in argv {
      if item == "--" { enabled = false }
      if value { yield item; value = false; continue }
      if enabled and rx"^-[0-9][0-9,]*$".matches(item) {
        yield @[option, item.byte_slice(1)]
      } else {
        yield item
        value = enabled and (item == long or (item.starts_with("-") and ! item.starts_with("--") and item.ends_with(option.byte_slice(1))))
      }
    }
  }
}

## C and POSIX count bytes; locale selection follows the character-type environment precedence.
export proc byte_columns() [env] -> Bool {
  var locale = ""
  for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
    let value = env.get(name) ?? ""
    if value != "" { locale = value; break }
  }
  locale in ["", "C", "POSIX"]
}

# GNU tab applets count NUL as zero, and nonprinting control characters as
# one column (wcwidth returns a negative value). Keep combining marks zero-width.
pure tab_column_width(data: Bytes, at: Int, unit: Character, by_bytes: Bool) -> Int {
  let value = data.byte_at(at) ?? 0
  return 0 when value == 0
  return 1 when by_bytes
  return 1 when unit.width == 0 and (value < 128 or (value == 194 and unit.size == 2))
  unit.width
}

## Expand tabs by locale columns, with byte-preserving backspace and newline accounting.
export proc expand(data: Bytes, spec: Tabs, initial = false, tab_byte = 9, gnu_controls = false) [env] -> Bytes {
  let by_bytes = byte_columns()
  var column = 0
  var leading = true
  var held = 0
  var at = 0
  # The next tab, and the end of the data when there is none.
  var tab = if tab_byte == 9 { -1 } else { data.len() }
  let out = collect {
    while at < data.len() {
      if tab_byte == 9 and tab < at {
        tab = data.find(b"\t", start: at) ?? data.len()
        break when tab == data.len()
      }
      # What is left of a line without a tab stays as it is, and plain text
      # before a tab needs no look at each character.
      if tab_byte == 9 and at < tab {
        let end = data.find(b"\n", start: at) ?? data.len()
        if end < tab {
          at = end + 1
          column = 0
          leading = true
          continue
        }
        if PLAIN.matches(data[at..tab].utf8() ?? "\n") {
          column += tab - at
          if data[at..tab] != bytes.from_text(padding(tab - at)) { leading = false }
          at = tab
          continue
        }
      }
      let unit = if by_bytes { {size: 1, width: 1} } else { character(data, at) }
      let value = data.byte_at(at) ?? 0
      if value == tab_byte or value == 9 {
        let stop = if value == 9 and tab_byte != 9 { column + 8 - column % 8 } else { next_stop(column, spec) }
        let width = if stop < 0 { 1 } else { stop - column }
        if leading or ! initial {
          yield @[data[held..at], bytes.from_text(padding(width))]
          held = at + 1
        }

        column += width
      } else {
        if value == 10 {
          column = 0
          leading = true
        } else if value == 8 {
          if column > 0 { column -= 1 }
          leading = false
        } else {
          column += if gnu_controls { tab_column_width(data, at, unit, by_bytes) } else { unit.width }
          if initial and leading and blank_size(data, at, by_bytes) == 0 { leading = false }
        }
      }

      at += unit.size
    }
  }
  bytes.concat([@out, data[held..]])
}

## Number of bytes in a blank character, or zero; byte mode recognizes only space and tab.
export pure blank_size(data: Bytes, at: Int, by_bytes = false) -> Int {
  let byte = data.byte_at(at) ?? 0
  return 1 when byte == 32 or byte == 9
  return 0 when by_bytes
  let unit = character(data, at)
  if unit.size > 1 and rx"[\x{1680}\x{2000}-\x{2006}\x{2008}-\x{200a}\x{205f}\x{3000}]".matches(data[at..at + unit.size].utf8() ?? "") { unit.size } else { 0 }
}

## Compress blank runs while keeping isolated noninitial spaces unchanged.
## Byte mode counts undecodable bytes and controls as one column, except NUL;
## backspace and newline retain their cursor behavior.
export proc unexpand(data: Bytes, spec: Tabs, all: Bool, column_start = 0, by_bytes = false) [] -> Bytes {
  var out = []
  var held = 0
  var at = 0
  var column = column_start
  var leading = true
  while at < data.len() {
    # Only blanks change: those at the start of a line, or with `all` those
    # that stand together.
    if (! all and ! leading) or (all and column == 0 and leading) {
      let end = data.find(b"\n", start: at) ?? data.len()
      if ! all or (spec.interval == 8 and PLAIN.matches(data[at..end].utf8() ?? "\n") and data[at..end].find(b"  ") == null and data.byte_at(at) != 32) {
        break when end == data.len()
        at = end + 1
        column = 0
        leading = true
        continue
      }
    }
    let value = data.byte_at(at) ?? 0
    if blank_size(data, at, by_bytes) > 0 and (leading or all) {
      out += [data[held..at]]
      let start = at
      let origin = column
      while at < data.len() and blank_size(data, at, by_bytes) > 0 {
        if data.byte_at(at) == 9 {
          let next = next_stop(column, spec)
          break when next < 0
          column = next
        } else { column += if by_bytes { 1 } else { character(data, at).width } }
        at += blank_size(data, at, by_bytes)
      }
      if at == start { out += [data[at..at + 1]]; at += 1; held = at; column += 1; continue }
      var pos = origin
      var converted = false
      let blanks = collect {
        while pos < column {
          let next = next_stop(pos, spec)
          var boundary = origin
          var cursor = start
          var aligned = false
          while cursor < at and boundary < next {
            let unit = if by_bytes { {size: 1, width: 1} } else { character(data, cursor) }
            boundary = if data.byte_at(cursor) == 9 { next_stop(boundary, spec) } else { boundary + unit.width }
            cursor += unit.size
            if boundary == next { aligned = true }
          }

          # A nonleading single space just before a finite last stop stays
          # pending: blanks beyond that stop cannot make it a tab.
          let pending_at_last_stop = spec.interval == 0 and ! leading and value != 9
            and pos == origin and next > 0 and next == origin + 1 and next == spec.stops[-1]
          if next > pos and next <= column and aligned and ! pending_at_last_stop and (leading or at - start > 1 or value == 9) {
            yield b"\t"
            pos = next
            converted = true
          } else {
            yield bytes.from_text(padding(column - pos))
            pos = column
          }
        }
      }
      out += if converted { blanks } else { [data[start..at]] }
      held = at
    } else {
      let unit = if by_bytes { {size: 1, width: if value == 0 { 0 } else { 1 }} } else { character(data, at) }
      let width = tab_column_width(data, at, unit, by_bytes)
      at += unit.size
      if value == 10 {
        column = 0
        leading = true
      } else if value == 8 {
        if column > 0 { column -= 1 }
        leading = false
      } else if value == 9 {
        let next = next_stop(column, spec)
        column = if next < 0 { column + 1 } else { next }
      } else {
        column += width
        if value != 32 { leading = false }
      }
    }
  }
  bytes.concat([@out, data[held..]])
}

## Flush buffered output and choose the final command status.
export proc finish(failed: Bool) [process, io] -> Int {
  if let Err(failure) = io.flush_stdout() {
    return 141 when gnu.errno(failure) == 32
    gnu.error(f"write error: {gnu.strerror(failure)}")
    return 1
  }
  if failed { 1 } else { 0 }
}

## A borrowed stdin cursor or an owned descriptor for one operand.
export enum TextSource { Stdin, File(Int) }

## Open a byte source without reading or seeking it.
export proc open_source(name: Str) [process, error] -> Result[TextSource, Error] {
  return Ok(Stdin) when name == "-"
  Ok(File(unix.open_fd(fp"{name}", nonblock: false)?))
}

## Open a byte-preserving file operand; `-` borrows standard input.
export proc open_source_bytes(name: Bytes) [process, error] -> Result[TextSource, Error] {
  return Ok(Stdin) when name == b"-"
  Ok(File(unix.open_fd(name as Path, nonblock: false)?))
}

## Read one bounded chunk, allowing a short read and returning empty at EOF.
export proc read_source(source: TextSource, max_bytes = 65536) [net, process, io] -> Result[Bytes, Error] {
  match source {
    Stdin => io.stdin_read(max_bytes)
    File(fd) => unix.read_fd(fd, max_bytes)
  }
}

## Close an owned source; stdin stays with its caller.
export proc close_source(source: TextSource) [process] -> Result[Unit, Error] {
  match source {
    Stdin => Ok()
    File(fd) => unix.close_fd(fd)
  }
}
