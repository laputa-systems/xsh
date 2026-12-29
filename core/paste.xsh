#!/bin/xsh
use lib.gnu
use lib.text_a2 as text

type Options = {serial: Bool, delimiters: Str, zero: Bool, help: Bool, version: Bool, paths: List[Str]}

## GNU leaves ordinary printable ASCII delimiter lists unquoted in this diagnostic.
proc diagnostic_delimiters(data: Bytes) -> Str {
  for at in range(data.len()) {
    let value = data.byte_at(at) ?? 0
    return gnu.quote_bytes(data, always: false) when value < 32 or value >= 127
  }
  data.utf8() ?? gnu.quote_bytes(data, always: false)
}

enum DelimiterEncoding { SingleByte, Utf8, Gb18030 }

# A nonempty LC_ALL, LC_CTYPE, or LANG chooses the delimiter character width.
proc delimiter_encoding() [env] -> DelimiterEncoding {
  for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
    guard let value = env.get(name) else { continue }
    continue when value == ""
    let locale = value.lower()
    return Gb18030 when "gb18030" in locale
    return Utf8 when "utf-8" in locale or "utf8" in locale
    return SingleByte
  }
  SingleByte
}

# GB18030 two-byte characters are not valid UTF-8, so a GB18030 locale must size them
# as one delimiter unit or a multi-byte delimiter is split across columns.
pure gb18030_pair(data: Bytes, at: Int) -> Bool {
  let lead = data.byte_at(at) ?? 0
  let trail = data.byte_at(at + 1) ?? 0
  lead >= 129 and lead <= 254 and trail >= 64 and trail <= 254 and trail != 127
}

pure delimiter_unit_size(data: Bytes, at: Int, encoding: DelimiterEncoding) -> Int {
  return 1 when encoding == SingleByte
  return 2 when encoding == Gb18030 and gb18030_pair(data, at)
  text.character(data, at).size
}

proc delimiters(data: Bytes) -> List[Bytes] {
  var at = 0
  let encoding = delimiter_encoding()
  collect {
    while at < data.len() {
      let value = data.byte_at(at) ?? 0
      if value == 92 {
        if at + 1 >= data.len() { gnu.error(f"delimiter list ends with an unescaped backslash: {diagnostic_delimiters(data)}"); exit 1 }
        at += 1
        let escaped = data.byte_at(at) ?? 0
        if escaped == 48 { yield b"" } else if escaped in [97, 98, 102, 110, 114, 116, 118] {
          let byte = if escaped == 97 { 7 } else if escaped == 98 { 8 } else if escaped == 102 { 12 } else if escaped == 110 { 10 } else if escaped == 114 { 13 } else if escaped == 116 { 9 } else { 11 }
          yield bytes.from_ints([byte])?
        } else {
          let size = delimiter_unit_size(data, at, encoding)
          yield data[at..at + size]
          at += size - 1
        }
      } else {
        let size = delimiter_unit_size(data, at, encoding)
        yield data[at..at + size]
        at += size - 1
      }
      at += 1
    }
    yield b"" when data.is_empty()
  }
}

type Reader = {source: text.TextSource, buffer: Bytes, eof: Bool}
type Step = {reader: Reader, found: Bool, read_error: Error?}

# Emit bytes as they arrive, so a record without a terminator cannot delay
# stdout errors or require memory proportional to an unbounded device.
proc next_record(reader: Reader, mark: Int, prefix: Bytes) -> Step {
  var current = reader
  var held_prefix = prefix
  var found = false
  while ! current.eof or ! current.buffer.is_empty() {
    var end = -1
    for at in range(current.buffer.len()) {
      if current.buffer.byte_at(at) == mark { end = at; break }
    }
    if end >= 0 {
      gnu.write_bytes(bytes.concat([held_prefix, current.buffer[..end]]))
      return {reader: {source: current.source, buffer: current.buffer[end + 1..], eof: current.eof}, found: true, read_error: null}
    }
    if ! current.buffer.is_empty() {
      gnu.write_bytes(bytes.concat([held_prefix, current.buffer]))
      held_prefix = b""; found = true
      current = {source: current.source, buffer: b"", eof: current.eof}
    }
    break when current.eof
    guard let chunk = text.read_source(current.source, 8192) else { |failure|
      return {reader: {source: current.source, buffer: b"", eof: true}, found: found, read_error: failure}
    }
    current = {source: current.source, buffer: chunk, eof: chunk.is_empty()}
  }
  {reader: current, found: found, read_error: null}
}

proc main(...argv: List[Bytes]) {
  let arguments = gnu.prepare_arguments(argv)
  let opts: Options = cli.applet(arguments.text, {
    gnu: {status: 1},
    serial: {form: "-s --serial", default: false},
    delimiters: {form: "-d --delimiters LIST", default: "\t"},
    zero: {form: "-z --zero-terminated", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...FILE"},
  })?
  if opts.help { gnu.help("Usage: paste [OPTION]... [FILE]...\nMerge lines of files.\n  -s, --serial\n  -d, --delimiters=LIST\n  -z, --zero-terminated"); return }
  if opts.version { gnu.version("paste"); return }
  let paths = if opts.paths.is_empty() { [b"-"] } else { [gnu.argument_bytes(value, arguments.raw) for value in opts.paths] }
  let separators = delimiters(gnu.argument_bytes(opts.delimiters, arguments.raw))
  let end = if opts.zero { b"\0" } else { b"\n" }
  let mark = if opts.zero { 0 } else { 10 }
  var failed = false
  if opts.serial {
    for name in paths {
      guard let source = text.open_source_bytes(name) else { |failure| text.name_error_bytes(name, failure); failed = true; continue }
      defer text.close_source(source)
      var reader: Reader = Reader(source:, buffer: b"", eof: false)
      var index = 0
      loop {
        let prefix = if index == 0 { b"" } else { separators[(index - 1) % separators.len()] }
        let step = next_record(reader, mark, prefix)
        if let failure = step.read_error { text.name_error_bytes(name, failure); failed = true; break }
        reader = step.reader
        break when ! step.found
        index += 1
      }
      gnu.write_bytes(end)
    }
  } else {
    var readers: List[Reader] = []
    for name in paths {
      guard let source = text.open_source_bytes(name) else { |failure|
        text.name_error_bytes(name, failure)
        for reader in readers { text.close_source(reader.source) }
        exit 1
      }
      readers += [{source: source, buffer: b"", eof: false}]
    }
    defer { for reader in readers { text.close_source(reader.source) } }
    var stdin: Reader = Reader(text.Stdin, b"", false)
    loop {
      var found = false
      var prefix = b""
      for column in range(readers.len()) {
        if column > 0 { prefix = bytes.concat([prefix, separators[(column - 1) % separators.len()]]) }
        let reader = if paths[column] == b"-" { stdin } else { readers[column] }
        let step = next_record(reader, mark, prefix)
        # Retire a failed read as EOF, but complete this row and the remaining inputs.
        if let failure = step.read_error { text.name_error_bytes(paths[column], failure); failed = true }
        if paths[column] == b"-" { stdin = step.reader } else { readers = [@readers[..column], step.reader, @readers[column + 1..]] }
        if step.found { found = true; prefix = b"" }
      }
      break when ! found
      gnu.write_bytes(bytes.concat([prefix, end]))
    }
  }
  exit text.finish(failed)
}
