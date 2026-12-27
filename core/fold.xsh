#!/bin/xsh
use lib.gnu
use lib.text_a2 as text

type Options = {width: Str, bytes: Bool, characters: Bool, spaces: Bool, help: Bool, version: Bool, paths: List[Str]}

type FoldState = {held: Bytes, column: Int, last_width: Int, at: Int, blank: Int, pending: Int}

# Zero-width input must not grow the line buffer without bound. Flushing this
# prefix preserves its column and gives the remaining bytes a fresh blank search.
const LINE_BUFFER_BYTES = 262144

# A line in which every byte takes one column.
const PLAIN = rx"^[ -~]*$"

pure advance(column: Int, byte: Int, by_bytes: Bool, width: Int, last_width: Int) -> Int {
  return column + width when by_bytes
  return if column != 0 { column - last_width } else { 0 } when byte == 8
  return 0 when byte == 13
  if byte == 9 {
    let remainder = column % 8
    return column + 8 - (if remainder < 0 { remainder + 8 } else { remainder })
  }
  column + width
}

# Wraps such a line, given with its end, without looking at each byte.
pure fold_plain(line: Bytes, width: Int, spaces: Bool) -> List[Bytes] {
  let end = line.len() - 1
  collect {
    var start = 0
    while end - start > width {
      var cut = start + width
      if spaces {
        while cut > start and line.byte_at(cut - 1) != 32 { cut -= 1 }
        if cut == start { cut = start + width }
      }
      yield line[start..cut]
      yield b"\n"
      start = cut
    }
    yield line[start..]
  }
}

proc fold_chunk(data: Bytes, opts: Options, width: Int, eof: Bool, byte_columns: Bool, state: FoldState) -> FoldState {
  var start = 0
  var at = state.at
  var column = state.column
  var last_width = state.last_width
  var blank = state.blank
  var pending = state.pending
  var replay_until = 0
  var out = []
  while at < data.len() {
    if out.len() >= 1024 { gnu.write_bytes(bytes.concat(out)); out = [] }
    if column == 0 and pending == 0 and start == at {
      if let end = data.find(b"\n", start: at) {
        if PLAIN.matches(data[at..end].utf8() ?? "\n") {
          out += fold_plain(data[at..end + 1], width, opts.spaces)
          if end > at { last_width = 1 }
          at = end + 1
          start = at
          blank = -1
          continue
        }
      }
    }
    let byte = data.byte_at(at) ?? 0
    if byte == 10 {
      out += [data[start..at + 1]]; start = at + 1; column = 0; blank = -1; pending = 0; at += 1; continue
    }
    let lead = data.byte_at(at) ?? 0
    let need = if lead >= 194 and lead <= 223 { 2 } else if lead >= 224 and lead <= 239 { 3 } else if lead >= 240 and lead <= 244 { 4 } else { 1 }
    break when ! eof and ! byte_columns and at + need > data.len()
    let unit = if byte_columns { {size: 1, width: if opts.bytes or byte >= 128 { 1 } else { text.character(data, at).width }} } else { text.character(data, at) }
    # Nonprinting control characters count as one column in GNU fold;
    # NUL and combining characters keep their zero width.
    let control = unit.width == 0 and byte != 0 and (byte < 128 or (byte == 194 and unit.size == 2))
    let width_here = if opts.characters or control {
      1
    } else if ! byte_columns and byte >= 128 and unit.size == 1 and at < replay_until {
      # GNU's retained-word scan treats an invalid encoding byte like
      # NUL for width; the original input read counts the raw byte.
      0
    } else {
      unit.width
    }
    let next = advance(column, byte, opts.bytes, if opts.bytes { unit.size } else { width_here }, last_width)
    if byte != 8 and byte != 9 and byte != 13 { last_width = width_here }
    # Negative columns stand for GNU's wrapped unsigned values. A retained
    # word is recounted without output before the overflowing unit is retried.
    if (next > width or next < 0) and pending > 0 and at >= replay_until {
      let end = if opts.spaces and blank >= start { blank + 1 } else { at }
      out += [data[start..end], b"\n"]
      replay_until = at
      start = end; at = end; column = 0; blank = -1; pending = 0; continue
    }
    if pending + unit.size >= LINE_BUFFER_BYTES {
      out += [data[start..at]]; start = at; blank = -1; pending = 0
    }
    column = next
    if byte == 32 or byte == 9 or (! byte_columns and text.blank_size(data, at) > 0) { blank = at + unit.size - 1 }
    at += unit.size
    pending += unit.size
  }
  if eof { gnu.write_bytes(bytes.concat([@out, data[start..]])); return {held: b"", column: 0, last_width: last_width, at: 0, blank: -1, pending: 0} }
  # Only space wrapping can move an earlier blank to the next line. Without
  # it, processed bytes are final; retain the logical buffer length and column
  # while releasing their storage before the next read.
  if ! opts.spaces { out += [data[start..at]]; start = at }
  gnu.write_bytes(bytes.concat(out))
  {held: data[start..], column: column, last_width: last_width, at: at - start, pending: pending, blank: if blank >= start { blank - start } else { -1 }}
}

proc main(...argv: List[Bytes]) {
  let prepared = gnu.prepare_arguments(argv)
  let opts: Options = cli.applet(text.numeric_options(prepared.text, "-w"), {
    gnu: {status: 1},
    width: {form: "-w --width WIDTH", default: "80"},
    bytes: {form: "-b --bytes", default: false, conflicts: ["characters"]},
    characters: {form: "-c --characters", default: false, conflicts: ["bytes"]},
    spaces: {form: "-s --spaces", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...FILE"},
  })?
  if opts.help { gnu.help("Usage: fold [OPTION]... [FILE]...\nWrap each input line to fit in specified width.\n  -w, --width=WIDTH\n  -b, --bytes\n  -s, --spaces"); return }
  if opts.version { gnu.version("fold"); return }
  let width = opts.width.parse_int() ?? 0
  if width <= 0 { gnu.error(f"invalid number of columns: {gnu.quote_value_bytes(gnu.argument_bytes(opts.width, prepared.raw))}{if rx"^[0-9]+$".matches(opts.width) { ": Numerical result out of range" } else { "" }}"); exit 1 }
  let byte_columns = text.byte_columns()
  var failed = false
  var last_width = 0
  let paths = if opts.paths.is_empty() { [b"-"] } else { [gnu.argument_bytes(path, prepared.raw) for path in opts.paths] }
  for name in paths {
    guard let source = text.open_source_bytes(name) else { |failure| text.name_error_bytes(name, failure); failed = true; continue }
    defer text.close_source(source)
    var state: FoldState = FoldState(held: b"", column: 0, last_width:, at: 0, blank: -1, pending: 0)
    loop {
      guard let chunk = text.read_source(source) else { |failure|
        state = fold_chunk(state.held, opts, width, true, byte_columns, state)
        text.name_error_bytes(name, failure); failed = true; break
      }
      let eof = chunk.is_empty()
      state = fold_chunk(bytes.concat([state.held, chunk]), opts, width, eof, byte_columns, state)
      break when eof
    }
    last_width = state.last_width
  }
  exit text.finish(failed)
}
