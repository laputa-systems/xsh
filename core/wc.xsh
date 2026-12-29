#!/bin/xsh
##! wc: count lines, words, characters, bytes and display width. `-l` counts
##! LF line endings, so a CRLF pair counts once, and `-c` counts bytes without
##! decoding UTF-8. Characters, words and display width interpret text. A read
##! failure is reported and makes the exit status fail.
use lib.gnu
use lib.operand_io

const USAGE = """Usage: wc [OPTION]... [FILE]...
  or:  wc [OPTION]... --files0-from=F
Print newline, word, and byte counts for each FILE, and a total line if
more than one FILE is specified.  A word is a non-zero-length sequence of
printable characters delimited by white space.

With no FILE, or when FILE is -, read standard input.

The options below may be used to select which counts are printed, always in
the following order: newline, word, character, byte, maximum line length.
  -c, --bytes            print the byte counts
  -m, --chars            print the character counts
  -l, --lines            print the newline counts
      --debug            report line-count acceleration status
      --files0-from=F    read input from the files specified by
                           NUL-terminated names in file F;
                           If F is - then read names from standard input
  -L, --max-line-length  print the maximum display width
  -w, --words            print the word counts
      --total=WHEN       when to print a line with total counts;
                           WHEN can be: auto, always, only, never
      --help        display this help and exit
      --version     output version information and exit
"""

type WcOptions = {
  bytes: Bool,
  chars: Bool,
  debug: Bool,
  lines: Bool,
  max_line_length: Bool,
  words: Bool,
  files0_from: Str?,
  total: Str,
  help: Bool,
  version: Bool,
  files: List[Str],
}

# File sizes fit signed integers, but their GNU byte total can reach UINT64_MAX.
# Decimal limbs preserve that total without overflowing XSH integer arithmetic.
type ByteCount = {high: UInt, low: UInt, overflow: Bool}
const BYTE_BASE = 1000000000
const BYTE_MAX_HIGH = 18446744073
const BYTE_MAX_LOW = 709551615
const MEBIBYTE = 1048576

# Characters `unicode-width` gives no width (controls are matched apart) or
# two columns.
const ZERO = "[\\x{300}-\\x{36f}\\x{483}-\\x{489}\\x{591}-\\x{5bd}\\x{5bf}\\x{5c1}\\x{5c2}\\x{5c4}\\x{5c5}\\x{5c7}\\x{610}-\\x{61a}\\x{64b}-\\x{65f}\\x{670}\\x{6d6}-\\x{6dc}\\x{6df}-\\x{6e4}\\x{6e7}\\x{6e8}\\x{6ea}-\\x{6ed}\\x{711}\\x{730}-\\x{74a}\\x{7a6}-\\x{7b0}\\x{900}-\\x{902}\\x{93a}\\x{93c}\\x{941}-\\x{948}\\x{94d}\\x{951}-\\x{957}\\x{962}\\x{963}\\x{e31}\\x{e34}-\\x{e3a}\\x{e47}-\\x{e4e}\\x{200b}-\\x{200f}\\x{2060}-\\x{2064}\\x{20d0}-\\x{20f0}\\x{fe00}-\\x{fe0f}\\x{fe20}-\\x{fe2f}\\x{feff}\\x{1ab0}-\\x{1aff}\\x{1dc0}-\\x{1dff}]"
const WIDE = "[\\x{1100}-\\x{115f}\\x{231a}\\x{231b}\\x{2329}\\x{232a}\\x{23e9}-\\x{23ec}\\x{23f0}\\x{23f3}\\x{25fd}\\x{25fe}\\x{2614}\\x{2615}\\x{2648}-\\x{2653}\\x{267f}\\x{2693}\\x{26a1}\\x{26aa}\\x{26ab}\\x{26bd}\\x{26be}\\x{26c4}\\x{26c5}\\x{26ce}\\x{26d4}\\x{26ea}\\x{26f2}\\x{26f3}\\x{26f5}\\x{26fa}\\x{26fd}\\x{2705}\\x{270a}\\x{270b}\\x{2728}\\x{274c}\\x{274e}\\x{2753}-\\x{2755}\\x{2757}\\x{2795}-\\x{2797}\\x{27b0}\\x{27bf}\\x{2b1b}\\x{2b1c}\\x{2b50}\\x{2b55}\\x{2e80}-\\x{303e}\\x{3041}-\\x{33ff}\\x{3400}-\\x{4dbf}\\x{4e00}-\\x{9fff}\\x{a000}-\\x{a4cf}\\x{a960}-\\x{a97f}\\x{ac00}-\\x{d7a3}\\x{f900}-\\x{faff}\\x{fe10}-\\x{fe19}\\x{fe30}-\\x{fe6f}\\x{ff00}-\\x{ff60}\\x{ffe0}-\\x{ffe6}\\x{1f300}-\\x{1f64f}\\x{1f900}-\\x{1f9ff}\\x{20000}-\\x{3fffd}]"

pure byte_count(size: Int) -> ByteCount {
  {high: size / BYTE_BASE, low: size % BYTE_BASE, overflow: false}
}

pure add_bytes(left: ByteCount, right: ByteCount) -> ByteCount {
  let low = left.low + right.low
  let high = left.high + right.high + low / BYTE_BASE
  let remainder = low % BYTE_BASE
  if left.overflow or right.overflow or high > BYTE_MAX_HIGH or (high == BYTE_MAX_HIGH and remainder > BYTE_MAX_LOW) {
    return {high: BYTE_MAX_HIGH, low: BYTE_MAX_LOW, overflow: true}
  }
  {high: high, low: remainder, overflow: false}
}

pure byte_text(count: ByteCount) -> Str {
  if count.high == 0 { f"{count.low}" } else {
    let tail = f"{count.low}"
    f"{count.high}" + "000000000".byte_slice(tail.byte_len()) + tail
  }
}

type Counts = {lines: Int, words: Int, chars: Int, bytes: ByteCount, longest: Int}
type ChunkCounts = {counts: Counts, failure: Error?}
type InputResult = {counts: Counts, output: Str, raw_title: Bytes?, diagnostic: Str?, name_failure: Error?, flush: Bool}
type WcState = {total: Counts, output: Str, seen: Int, failed: Bool}

# Which counts are shown, in output order.
type Shown = {lines: Bool, words: Bool, chars: Bool, bytes: Bool, longest: Bool}

# One input to count: `name` is what messages and the output line show (`-`
# is standard input). A nonempty `issue` is the message that rejects this
# entry of a --files0-from list.
type Input = {name: Bytes, path: Path, stdin: Bool, issue: Str}

# Text decoded around invalid bytes: `clean` leaves them out, `marked` holds
# one placeholder word character for each.
type Decoded = {clean: Str, marked: Str}

pure continuation(data: Bytes, at: Int) -> Bool {
  let byte = data.byte_at(at) ?? 0
  byte >= 128 and byte < 192
}

pure byte_in_range(data: Bytes, at: Int, low: Int, high: Int) -> Bool {
  let byte = data.byte_at(at) ?? 0
  byte >= low and byte <= high
}

# Length of the valid UTF-8 sequence starting at `at`, or 0.
pure sequence_width(data: Bytes, at: Int) -> Int {
  let lead = data.byte_at(at) ?? 0

  return 1 when lead < 128
  return 2 when lead >= 194 and lead <= 223 and continuation(data, at + 1)
  return 3 when lead == 224 and byte_in_range(data, at + 1, 160, 191) and continuation(data, at + 2)
  return 3 when ((lead >= 225 and lead <= 236) or lead == 238 or lead == 239) and continuation(data, at + 1) and continuation(
    data,
    at + 2,
  )
  return 3 when lead == 237 and byte_in_range(data, at + 1, 128, 159) and continuation(data, at + 2)
  return 4 when lead == 240 and byte_in_range(data, at + 1, 144, 191) and continuation(data, at + 2) and continuation(
    data,
    at + 3,
  )
  return 4 when lead >= 241 and lead <= 243 and continuation(data, at + 1) and continuation(data, at + 2) and continuation(
    data,
    at + 3,
  )
  return 4 when lead == 244 and byte_in_range(data, at + 1, 128, 143) and continuation(data, at + 2) and continuation(
    data,
    at + 3,
  )

  0
}

# Decode `data`; each byte that does not start a valid sequence counts as a
# word character and nothing else.
pure decode(data: Bytes) -> Decoded {
  if let Ok(text) = data.utf8() {
    return {clean: text, marked: text}
  }

  var start = 0
  var at = 0
  let total = data.len()

  let runs: List[Str] = collect {
    while at < total {
      guard (data.byte_at(at) ?? 0) >= 128 else {
        at += 1
        continue
      }

      let width = sequence_width(data, at)

      if width > 0 {
        at += width
      } else {
        yield data[start..at].utf8() ?? ""
        at += 1
        start = at
      }
    }

    yield data[start..total].utf8() ?? ""
  }

  {clean: runs.join(""), marked: runs.join("X")}
}

pure column_width(text: Str) -> Int {
  text.count_chars() - rx"[\x00-\x1f\x7f-\x9f]".find(text).len()
}

# The longest line's display width: tabs advance to the next multiple of 8,
# controls have no width, and `\r` and `\f` end a line like `\n`.
pure longest_line(text: Str) -> Int {
  let flat = text.replace("\r", with: "\n").replace("\u{c}", with: "\n")
  var best = 0

  # The plain-width fast path cannot include any ZERO or WIDE table entry.
  # Both tables start at or above U+0300; the controls are excluded separately.
  if ! rx"[\t\x00-\x08\x0b\x0e-\x1f\x7f-\x9f]".matches(flat) and ! rx"[\x{300}-\x{10ffff}]".matches(
    flat,
  ) {
    for line in flat.split("\n") {
      let size = line.count_chars()
      best = if size > best { size } else { best }
    }

    return best
  }

  let zero = regex.compile(ZERO) ?? rx"x"
  let wide = regex.compile(WIDE) ?? rx"x"

  for line in flat.split("\n") {
    var position = 0
    var first = true

    for piece in line.split("\t") {
      let size = column_width(piece) - zero.find(piece).len() + wide.find(piece).len()

      if first {
        position = size
        first = false
      } else {
        position = position - position % 8 + 8 + size
      }
    }

    best = if position > best { position } else { best }
  }

  best
}

# Single-byte locales count every byte as a character; GNU also treats the
# nonbreaking-space byte as a word separator unless POSIX mode is requested.
pure byte_words(data: Bytes, posix: Bool) -> Int {
  if let Ok(text) = data.utf8() {
    return text.count_words() unless rx"[^\x00-\x7f]".matches(text)
  }
  var words = 0
  var in_word = false
  for at in range(data.len()) {
    let byte = data.byte_at(at) ?? 0
    let space = byte == 32 or (byte >= 9 and byte <= 13) or (! posix and byte == 160)
    if ! space and ! in_word { words += 1 }
    in_word = ! space
  }
  words
}

pure newline_count(data: Bytes) -> Int {
  let trailing = if ! data.is_empty() and ! data.ends_with(b"\n") { 1 } else { 0 }
  data.count_lines() - trailing
}

pure count_data(data: Bytes, shown: Shown, posix: Bool, utf8: Bool) -> Counts {
  var counts = {lines: 0, words: 0, chars: 0, bytes: byte_count(data.len()), longest: 0}

  if shown.lines {
    counts = {...counts, lines: newline_count(data)}
  }

  if ! utf8 {
    if shown.words { counts = {...counts, words: byte_words(data, posix)} }
    if shown.chars { counts = {...counts, chars: data.len()} }
  }

  if shown.longest or (utf8 and (shown.words or shown.chars)) {
    let text = decode(data)

    if utf8 and shown.words {
      let words = if posix {
        rx"[\x{85}\x{a0}\x{2007}\x{202f}]".replace(text.marked, with: "X").count_words()
      } else {
        text.marked.replace("\u{85}", with: "X").replace("\u{2060}", with: " ").count_words()
      }
      counts = {...counts, words: words}
    }

    if utf8 and shown.chars { counts = {...counts, chars: text.clean.count_chars()} }

    if shown.longest {
      counts = {...counts, longest: longest_line(if utf8 { text.clean } else { rx"[^\x00-\x7f]".replace(text.clean, with: "") })}
    }
  }

  counts
}

# Only additive counts use chunks. Words, UTF-8 characters, and display
# widths need context across chunk boundaries.
proc count_chunks(shown: Shown, fd: Int?, chunk_size: Int) [fs, io, error] -> ChunkCounts {
  var size = byte_count(0)
  var lines = 0
  var chars = 0
  var failure = null

  loop {
    let result = if fd == null { io.stdin_read(chunk_size) } else { unix.read_fd(fd, chunk_size) }
    match result {
      Ok(chunk) => {
        break when chunk.is_empty()
        size = add_bytes(size, byte_count(chunk.len()))
        if shown.lines { lines += newline_count(chunk) }
        if shown.chars { chars += chunk.len() }
      }
      Err(read_failure) => {
        failure = read_failure
        break
      }
    }
  }

  {counts: {lines: lines, words: 0, chars: chars, bytes: size, longest: 0}, failure: failure}
}

proc open_count_input(source: Path) [fs, io, error] -> Result[Int] {
  loop {
    let opened = unix.open_fd(source, nonblock: false)
    if let Err(failure) = opened { continue when gnu.errno(failure) == 4 }
    return opened
  }
}

proc count_named(source: Path, shown: Shown, posix: Bool, utf8: Bool, additive: Bool) [fs, io, error] -> Result[Counts] {
  if additive {
    if let Ok(entry) = fs.stat(source, follow_symlinks: true) {
      # The raw descriptor opener prevents acquiring a controlling terminal.
      # Preserve the existing Path read semantics for character devices.
      guard entry.kind == "char" else {
        let chunk_size = if entry.kind == "file" and entry.size >= 4 * MEBIBYTE { MEBIBYTE } else { operand_io.CHUNK }
        let fd = open_count_input(source)?
        defer { unix.close_fd(fd) }
        let result = count_chunks(shown, fd, chunk_size)
        if let failure = result.failure { return Err(failure) }
        return Ok(result.counts)
      }
    }
  }

  Ok(count_data(source.read_bytes()?, shown, posix, utf8))
}

pure add_counts(left: Counts, right: Counts) -> Counts {
  {
    lines: left.lines + right.lines,
    words: left.words + right.words,
    chars: left.chars + right.chars,
    bytes: add_bytes(left.bytes, right.bytes),
    longest: if right.longest > left.longest { right.longest } else { left.longest },
  }
}

pure column(text: Str, width: Int) -> Str {

  if text.byte_len() >= width { text } else { tui.left_pad(text, width) }
}

pure line_for(counts: Counts, shown: Shown, width: Int, title: Str) -> Str {
  let cells: List[Str] = collect {
    yield column(f"{counts.lines}", width) when shown.lines

    yield column(f"{counts.words}", width) when shown.words

    yield column(f"{counts.chars}", width) when shown.chars

    yield column(byte_text(counts.bytes), width) when shown.bytes

    yield column(f"{counts.longest}", width) when shown.longest

    yield title when title != ""
  }

  cells.join(" ") + "\n"
}

pure shown_count(shown: Shown) -> Int {
  (if shown.lines { 1 } else { 0 }) + (if shown.words { 1 } else { 0 }) + (if shown.chars { 1 } else { 0 }) + (if shown.bytes { 1 } else { 0 }) + (if shown.longest { 1 } else { 0 })
}

# The column width GNU derives from the inputs: the digits of the summed sizes
# of regular files, at least 7 when an input is standard input or not a
# regular file, and 1 for a single input with a single count.
proc number_width(inputs: List[Input], shown: Shown) [fs, error] -> Int {
  return 1 when shown_count(shown) == 1 and inputs.len() == 1

  var minimum = 1
  var total = byte_count(0)

  for input in inputs {
    if input.stdin {
      minimum = 7
    } else if let Ok(entry) = input.path.metadata() {
      if entry.kind == "file" {
        total = add_bytes(total, byte_count(entry.size))
      } else {
        minimum = 7
      }
    }
  }

  let wide = byte_text(total).byte_len()

  if wide > minimum { wide } else { minimum }
}

pure total_choice(value: Str) -> Str {
  let names = ["auto", "always", "only", "never"]

  return value when value in names

  let matches = [name for name in names if value != "" and name.starts_with(value)]

  if matches.len() == 1 { matches[0] } else if matches.is_empty() { "" } else { "?" }
}

proc posix_mode() [env] -> Bool {
  match env.get("POSIXLY_CORRECT") {
    Ok(_) => true
    Err(_) => false
  }
}

proc quote_input(name: Bytes) [env] -> Str {
  if let Ok(text) = name.utf8() { gnu.quote_maybe(text) } else { gnu.quote_bytes(name, always: false) }
}

proc files0_input(name: Bytes, list: Bytes, index: Int, from_stdin: Bool) [env, error] -> Result[Input] {
  if name.is_empty() {
    return {
      name: b"",
      path: p"",
      stdin: false,
      issue: f"{quote_input(list)}:{index}: invalid zero-length file name",
    }
  }

  if name == b"-" and from_stdin {
    return {
      name: b"",
      path: p"",
      stdin: false,
      issue: "when reading file names from standard input, no file name of '-' allowed",
    }
  }

  {name, path: name as Path, stdin: name == b"-", issue: ""}
}

proc count_input(
  input: Input,
  shown: Shown,
  posix: Bool,
  utf8: Bool,
  only_bytes: Bool,
  implicit: Bool,
  mode: Str,
  width: Int,
) [fs, error, io] -> InputResult {
  let zero = Counts(lines: 0, words: 0, chars: 0, bytes: byte_count(0), longest: 0)

  if input.issue != "" {
    return {counts: zero, output: "", raw_title: null, diagnostic: input.issue, name_failure: null, flush: false}
  }

  var data = b""
  var read_error = null
  var counted: Counts? = null
  let additive = ! shown.words and ! shown.longest and (! shown.chars or ! utf8)

  if input.stdin and additive {
    let result = count_chunks(shown, null, operand_io.CHUNK)
    if let failure = result.failure { read_error = gnu.strerror(failure) }
    counted = if read_error != null and ! only_bytes { zero } else { result.counts }
  } else if input.stdin {
    match io.stdin_bytes() {
      Ok(read) => data = read
      Err(failure) => read_error = gnu.strerror(failure)
    }
  } else {
    if only_bytes {
      if let Ok(entry) = input.path.metadata() {
        if entry.kind == "file" and entry.size > MEBIBYTE {
          counted = {lines: 0, words: 0, chars: 0, bytes: byte_count(entry.size), longest: 0}
        }
      }
    }

    if counted == null {
      match count_named(input.path, shown, posix, utf8, additive) {
        Ok(counts) => counted = counts
        Err(failure) => {
          if gnu.errno(failure) == 21 {
            read_error = gnu.strerror(failure)
          } else {
            return {counts: zero, output: "", raw_title: null, diagnostic: null, name_failure: failure, flush: false}
          }
        }
      }
    }
  }

  let counts = counted ?? count_data(data, shown, posix, utf8)
  var raw_title = null
  let title = if mode == "only" or (input.stdin and implicit) {
    ""
  } else if input.name.find(b"\n") != null {
    gnu.quote_bytes(input.name, always: false)
  } else if let Ok(text) = input.name.utf8() {
    text
  } else {
    raw_title = input.name
    ""
  }
  let output = if mode == "only" { "" } else { line_for(counts, shown, width, title) }

  if let failure = read_error {
    let label = if input.stdin { "standard input" } else { quote_input(input.name) }
    return {
      counts: counts,
      output: output,
      raw_title: raw_title,
      diagnostic: f"{label}: {failure}",
      name_failure: null,
      flush: true,
    }
  }

  {counts: counts, output: output, raw_title: raw_title, diagnostic: null, name_failure: null, flush: false}
}

proc write_streamed_line(output: Str, raw: Bytes? = null) [process, env, io, error] {
  return when output == "" and raw == null

  let written = if let data = raw { io.write_stdout_bytes(data) } else { io.write_stdout(output) }
  if let Err(failure) = written {
    gnu.error(f"write error: {gnu.strerror(failure)}")
    io.flush_stderr()
    exit 1
  }

  if let Err(failure) = io.flush_stdout() {
    gnu.error(f"write error: {gnu.strerror(failure)}")
    io.flush_stderr()
    exit 1
  }
}

proc count_one(
  state: WcState,
  input: Input,
  shown: Shown,
  posix: Bool,
  utf8: Bool,
  only_bytes: Bool,
  implicit: Bool,
  mode: Str,
  width: Int,
  stream_output: Bool,
) [fs, process, env, error, io] -> WcState {
  let result = count_input(input, shown, posix, utf8, only_bytes, implicit, mode, width)
  var output = ""
  if let title = result.raw_title {
    # A non-UTF-8 title cannot join the text buffer. Preserve any preceding
    # buffered rows and emit this row with the original title bytes.
    let cells = result.output.byte_slice(0, length: result.output.byte_len() - 1)
    let raw = bytes.concat([bytes.from_text(state.output + cells + " "), title, b"\n"])
    if stream_output { write_streamed_line("", raw) } else { gnu.write_bytes(raw) }
  } else {
    output = state.output + result.output
  }
  let total = add_counts(state.total, result.counts)
  let seen = state.seen + 1
  var failed = state.failed

  if let failure = result.name_failure {
    gnu.error(f"{quote_input(input.name)}: {gnu.strerror(failure)}")
    if stream_output { io.flush_stderr() }
    return {total: total, output: output, seen: seen, failed: true}
  }

  if let diagnostic = result.diagnostic {
    if result.flush {
      gnu.write_text(output)
      output = ""
    }

    gnu.error(diagnostic)
    if stream_output { io.flush_stderr() }
    failed = true
  }

  if stream_output {
    if output != "" {
      write_streamed_line(output)
      output = ""
    }
  }

  {total: total, output: output, seen: seen, failed: failed}
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io] {
  let prepared = gnu.prepare_arguments(argv)
  let opts: WcOptions = cli.applet(
    prepared.text,
    {
      gnu: {status: 1},
      bytes: {form: "-c --bytes", default: false},
      chars: {form: "-m --chars", default: false},
      debug: {form: "--debug", default: false},
      lines: {form: "-l --lines", default: false},
      max_line_length: {form: "-L --max-line-length", default: false},
      words: {form: "-w --words", default: false},
      files0_from: {form: "--files0-from FILE"},
      total: {form: "--total WHEN", default: "auto"},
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
    gnu.version("wc")
    return
  }

  # The XSH line counter uses scalar code on every platform.
  if opts.debug {
    gnu.error("avx512 support not detected")
    gnu.error("avx2 support not detected")
    io.flush_stderr()
  }

  let mode = total_choice(opts.total)

  if mode == "" or mode == "?" {
    let raw = gnu.argument_bytes(opts.total, prepared.raw)
    let quoted = if let Ok(text) = raw.utf8() { gnu.quote(text) } else { gnu.quote_value_bytes(raw) }
    gnu.error(f"{if mode == "?" { "ambiguous" } else { "invalid" }} argument {quoted} for '--total'")
    eprint "Valid arguments are:\n  - 'auto'\n  - 'always'\n  - 'only'\n  - 'never'"
    gnu.try_help()
    exit 1
  }

  let any = opts.bytes or opts.chars or opts.lines or opts.max_line_length or opts.words
  let shown = {
    lines: opts.lines or ! any,
    words: opts.words or ! any,
    chars: opts.chars,
    bytes: opts.bytes or ! any,
    longest: opts.max_line_length,
  }
  var inputs: List[Input] = []
  var implicit = false
  var streamed_list = false

  if let list_token = opts.files0_from {
    let list = gnu.argument_bytes(list_token, prepared.raw)
    guard opts.files.is_empty() else {
      gnu.error(f"extra operand {gnu.quote_bytes(gnu.argument_bytes(opts.files[0], prepared.raw))}")
      eprint "file operands cannot be combined with --files0-from"
      gnu.try_help()
      exit 1
    }

    let from_stdin = list == b"-"
    streamed_list = from_stdin and operand_io.standard_file(0) == ""

    if ! streamed_list {
      var data = b""

      if from_stdin {
        match io.stdin_bytes() {
          Ok(read) => data = read
          Err(failure) => {
            gnu.error(f"{gnu.quote_maybe("-")}: read error: {gnu.strerror(failure)}")
            exit 1
          }
        }
      } else {
        match (list as Path).read_bytes() {
          Ok(read) => data = read
          Err(failure) => {
            if gnu.errno(failure) == 21 {
              gnu.error(f"{quote_input(list)}: read error: {gnu.strerror(failure)}")
            } else {
              gnu.error(f"cannot open {gnu.quote_bytes(list)} for reading: {gnu.strerror(failure)}")
            }

            exit 1
          }
        }
      }

      var names = data.split(b"\0")

      if ! names.is_empty() and names[-1].is_empty() {
        names = names[..names.len() - 1]
      }

      var index = 0

      for name in names {
        index += 1
        inputs += [files0_input(name, list, index, from_stdin)?]
      }
    }
  } else if opts.files.is_empty() {
    implicit = true
    inputs = [{name: b"-", path: p"-", stdin: true, issue: ""}]
  } else {
    inputs = collect {
      for operand in opts.files {
        let name = gnu.argument_bytes(operand, prepared.raw)
        yield {name, path: name as Path, stdin: name == b"-", issue: ""}
      }
    }
  }

  let width = if mode == "only" {
    1
  } else if implicit {
    if shown_count(shown) == 1 { 1 } else { 7 }
  } else if streamed_list {
    1
  } else {
    number_width([item for item in inputs if item.issue == ""], shown)
  }

  var locale = ""
  for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
    locale = env.get_or(name, "") ?? ""
    break when locale != ""
  }
  let utf8 = locale.lower().find("utf-8") != null or locale.lower().find("utf8") != null
  let posix = posix_mode()
  let only_bytes = shown.bytes and ! shown.lines and ! shown.words and ! shown.chars and ! shown.longest
  var state: WcState = WcState(Counts(lines: 0, words: 0, chars: 0, bytes: byte_count(0), longest: 0), "", 0, false)

  if streamed_list {
    # A pipe may wait for each count before it sends the next filename.
    var pending = b""
    var index = 0

    loop {
      guard let chunk = io.stdin_read(operand_io.CHUNK) else { |failure|
        gnu.error(f"{gnu.quote_maybe("-")}: read error: {gnu.strerror(failure)}")
        exit 1
      }

      break when chunk.is_empty()

      let data = bytes.concat([pending, chunk])
      var start = 0

      for at in range(data.len()) {
        continue when data.byte_at(at) != 0

        index += 1
        state = count_one(state, files0_input(data[start..at], b"-", index, true)?, shown, posix, utf8, only_bytes, implicit, mode, width, true)
        start = at + 1
      }

      pending = data[start..]
    }

    if ! pending.is_empty() {
      index += 1
      state = count_one(state, files0_input(pending, b"-", index, true)?, shown, posix, utf8, only_bytes, implicit, mode, width, true)
    }
  } else {
    for input in inputs {
      state = count_one(state, input, shown, posix, utf8, only_bytes, implicit, mode, width, false)
    }
  }

  let show_total = mode == "always" or mode == "only" or (mode == "auto" and state.seen > 1)
  var out = state.output

  if show_total {
    if state.total.bytes.overflow {
      gnu.error("total bytes: Value too large for defined data type")
      state = {...state, failed: true}
    }
    out += line_for(state.total, shown, width, if mode == "only" { "" } else { "total" })
  }

  gnu.write_text(out)

  if state.failed {
    exit 1
  }
}
