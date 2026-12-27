#!/bin/xsh
use lib.gnu

const USAGE = """Usage: strings [OPTION]... [FILE]...
Print the runs of printable characters in each FILE, or in standard input.

  -a, --all                 scan the whole file, as is always done
  -f, --print-file-name     print the name of the file before each string
  -n, --bytes=N, -N         print runs of at least N characters (default: 4)
  -t, --radix={o,d,x}       print where each string starts, in base 8, 10 or 16
  -o                        the same as --radix=o
  -s, --output-separator=S  end each string with S instead of a newline
  -h, --help                display this help and exit
  -V, --version             output version information and exit
"""

type Options = {all: Bool, name: Bool, least: Str, radix: Str?, octal: Bool, separator: Str, help: Bool, version: Bool, files: List[Str]}

pure digits(value: Int, base: Int) -> Str {
  var rest = value
  var out = ""
  while rest >= base { out = f"{"0123456789abcdef".byte_slice(rest % base, 1)}{out}"; rest /= base }
  f"{"0123456789abcdef".byte_slice(rest, 1)}{out}"
}

pure place(offset: Int, radix: Str) -> Str {
  f"{digits(offset, if radix == "x" { 16 } else if radix == "o" { 8 } else { 10 }):>7} "
}

# The runs of at least LEAST printable characters and tabs in DATA, each behind HEAD.
pure listing(data: Bytes, least: Int, head: Str, radix: Str, separator: Str) -> Bytes {
  # `strings` ends a run at a tab, so a tab stands in as a printable byte.
  let pieces = data.split(b"\t")
  let shown = if pieces.len() == 1 { data } else {
    bytes.concat(collect {
      for index, piece in pieces {
        yield b"~" when index > 0
        yield piece
      }
    })
  }
  let front = bytes.from_text(head)
  let end = bytes.from_text(separator)
  var at = 0
  bytes.concat(collect {
    for run_text in shown.strings(least) {
      # The run is the first place its text stands: an earlier one would be a run itself.
      let start = shown.find(bytes.from_text(run_text), at) ?? at
      at = start + run_text.byte_len()
      yield front when ! front.is_empty()
      yield bytes.from_text(place(start, radix)) when radix != ""
      yield data[start..at]
      yield end
    }
  })
}

proc main(...argv: List[Str]) [fs, error, io, process, env] {
  # `-6` is an old way to write `-n 6`.
  var words = argv
  for index, word in argv {
    break when word == "--"
    if rx"^-[0-9]+$".matches(word) and (index == 0 or argv[index - 1] not in ["-n", "--bytes", "-s", "--output-separator"]) { words[index] = f"-n{word.byte_slice(1)}" }
  }

  let opts: Options = cli.applet(words, {
    gnu: {status: 1},
    all: {form: "-a --all", default: false},
    name: {form: "-f --print-file-name", default: false},
    least: {form: "-n --bytes N", default: "4"},
    radix: {form: "-t --radix BASE"},
    octal: {form: "-o", default: false},
    separator: {form: "-s --output-separator TEXT", default: "\n"},
    help: {form: "-h --help", default: false, stop: true},
    version: {form: "-V -v --version", default: false, stop: true},
    files: {form: "...FILE"},
  })?

  if opts.help { gnu.help(USAGE); return }
  if opts.version { gnu.version("strings"); return }

  let least = opts.least.parse_int() ?? 0
  if least < 1 { gnu.error(f"minimum string length is too small: {opts.least}"); exit 1 }
  let radix = opts.radix ?? (if opts.octal { "o" } else { "" })
  if radix not in ["", "o", "d", "x"] { gnu.usage_error(f"invalid radix {gnu.quote(radix)}") }

  var failed = false
  for name in if opts.files.is_empty() { ["-"] } else { opts.files } {
    match gnu.read_operand(name) {
      Ok(data) => {
        let head = if ! opts.name { "" } else if name == "-" { "{standard input}: " } else { f"{name}: " }
        gnu.write_bytes(listing(data, least, head, radix, opts.separator))
      }
      Err(failure) => { gnu.name_error(name, failure); failed = true }
    }
  }
  if failed { exit 1 }
}
