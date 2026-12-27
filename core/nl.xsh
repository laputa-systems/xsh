#!/bin/xsh
##! nl: number lines. A `-d` argument of one character gets `:` appended. The
##! For section delimiters, C and POSIX locales count bytes; other locales
##! count UTF-8 characters, and each malformed byte is a unit of its own.
use lib.gnu
use lib.text_a2 as text
use lib.textio_a1 as tio

type Options = {body: Str, header: Str, footer: Str, delimiter: Str, increment: Str, blanks: Str, format: Str, no_reset: Bool, separator: Str, start: Str, width: Str, help: Bool, version: Bool, paths: List[Str]}

proc number(value: Str, what: Str, minimum: Int, maximum: Int) -> Int {
  # GNU nl uses base ten and allows leading, not trailing, ASCII whitespace.
  guard rx"^[\x09-\x0d ]*[+-]?[0-9]+\z".matches(value) else {
    gnu.error(f"invalid {what}: {gnu.quote_value(value)}")
    exit 1
  }
  if value == "-9223372036854775808" and minimum == -9223372036854775807 - 1 { return minimum }
  if let Ok(parsed) = value.parse_int() {
    if parsed < minimum or parsed > maximum {
      let reason = if parsed < minimum { ": Result not representable" } else { ": Value too large for data type" }
      gnu.error(f"invalid {what}: {gnu.quote_value(value)}{reason}")
      exit 1
    }
  
    parsed
  } else {
    let overflow = rx"^[+-]?[0-9]+$".matches(value)
    gnu.error(f"invalid {what}: {gnu.quote_value(value)}{if overflow { ": Value too large for data type" } else { "" }}")
    exit 1
  }
}

proc checked_pattern(style: Str, section: Str) -> Regex? {
  if style not in ["a", "t", "n"] and ! style.starts_with("p") {
    gnu.usage_error(f"invalid {section} numbering style: {gnu.quote_value(style)}")
  }
  if style.starts_with("p") {
    if let Ok(pattern) = regex.compile(style.byte_slice(1)) { return pattern }
    gnu.error("Invalid regular expression")
    exit 1
  }
  null
}

pure formatted(value: Int, width: Int, style: Str) -> Str {
  let digits = f"{value}"
  let count = if width > digits.byte_len() { width - digits.byte_len() } else { 0 }
  if style == "ln" { digits + text.padding(count) } else if style == "rz" and value < 0 { "-" + text.padding(count, "0") + digits.byte_slice(1) } else { text.padding(count, if style == "rz" { "0" } else { " " }) + digits }
}

# Keep malformed bytes separate while counting valid multibyte characters once.
pure character_count(data: Bytes) -> Int {
  var at = 0
  var count = 0
  while at < data.len() {
    let character = text.character(data, at)
    at += character.size
    count += 1
  }
  count
}

proc main(...argv: List[Bytes]) {
  let arguments = text.normalize_arguments(argv, ["-d", "--section-delimiter", "-s", "--number-separator"])
  let opts: Options = cli.applet(arguments.values, {
    gnu: {status: 1},
    body: {form: "-b --body-numbering STYLE", default: "t"},
    header: {form: "-h --header-numbering STYLE", default: "n"},
    footer: {form: "-f --footer-numbering STYLE", default: "n"},
    delimiter: {form: "-d --section-delimiter CC", default: "\\:"},
    increment: {form: "-i --line-increment N", default: "1"},
    blanks: {form: "-l --join-blank-lines N", default: "1"},
    format: {form: "-n --number-format FORMAT", default: "rn"},
    no_reset: {form: "-p --no-renumber", default: false},
    separator: {form: "-s --number-separator STRING", default: "\t"},
    start: {form: "-v --starting-line-number N", default: "1"},
    width: {form: "-w --number-width N", default: "6"},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...FILE"},
  })?
  if opts.help { gnu.help("Usage: nl [OPTION]... [FILE]...\nNumber lines of files or standard input."); return }
  if opts.version { gnu.version("nl"); return }
  let body_pattern = checked_pattern(opts.body, "body")
  let header_pattern = checked_pattern(opts.header, "header")
  let footer_pattern = checked_pattern(opts.footer, "footer")
  if opts.format not in ["ln", "rn", "rz"] { gnu.usage_error(f"invalid line numbering format: {gnu.quote_value(opts.format)}") }
  let width = number(opts.width, "line number field width", 1, 2147483647)
  let increment = number(opts.increment, "line number increment", -9223372036854775807 - 1, 9223372036854775807)
  let start = number(opts.start, "starting line number", -9223372036854775807 - 1, 9223372036854775807)
  let blanks = number(opts.blanks, "line number of blank lines", 0, 9223372036854775807)
  let delimiter_arg = text.argument_bytes(arguments, opts.delimiter)
  let single_delimiter_character = if text.byte_columns() { delimiter_arg.len() == 1 } else { character_count(delimiter_arg) == 1 }
  let delimiter = if single_delimiter_character { bytes.concat([delimiter_arg, b":"]) } else { delimiter_arg }
  let separator = text.argument_bytes(arguments, opts.separator)
  # The unnumbered prefix reserves one space per separator byte.
  let separator_count = separator.len()
  var failed = false
  let paths = if opts.paths.is_empty() { [b"-"] } else { text.argument_bytes_list(arguments, opts.paths) }
  var value = start
  var overflow = false
  var style = opts.body
  var pattern: Regex? = body_pattern
  var empty = 0
  let body_section = bytes.concat([delimiter, delimiter])
  let header_section = bytes.concat([body_section, delimiter])
  let gap = bytes.from_text(text.padding(width + separator_count))
  for name in paths {
    guard let opened = tio.open_feed(name) else { |failure|
      text.name_error_bytes(name, failure); failed = true; continue
    }
    var feed = opened
    var ended = false
    while ! ended {
      guard let step = tio.next_records(feed) else { |failure|
        text.name_error_bytes(name, failure); failed = true; break
      }
      feed = step.feed
      ended = step.ended
      var out = []
      for line in text.records(step.data) {
        if delimiter != b"" and line in [delimiter, body_section, header_section] {
          style = if line == delimiter { opts.footer } else if line == body_section { opts.body } else { opts.header }
          pattern = if line == delimiter { footer_pattern } else if line == body_section { body_pattern } else { header_pattern }
          if ! opts.no_reset { value = start; overflow = false }
          out += [b"\n"]
          continue
        }
        var numbered = style == "t" and ! line.is_empty()
        # GNU counts blank groups only in all-lines sections, retaining an
        # unfinished group across section switches and other numbering styles.
        if style == "a" {
          if blanks <= 1 or ! line.is_empty() {
            empty = 0
            numbered = true
          } else {
            empty += 1
            numbered = empty == blanks
            if numbered { empty = 0 }
          }
        }
        if let selected = pattern { numbered = selected.matches(line.utf8() ?? "") }
        if numbered {
          if overflow { gnu.write_bytes(bytes.concat(out)); gnu.error("line number overflow"); exit 1 }
          out += [bytes.from_text(formatted(value, width, opts.format)), separator]
          overflow = (increment > 0 and value > 9223372036854775807 - increment) or (increment < 0 and value < -9223372036854775807 - 1 - increment)
          if ! overflow { value += increment }
        } else { out += [gap] }
        out += [line, b"\n"]
      }
      if ! out.is_empty() { gnu.write_bytes(bytes.concat(out)) }
    }
  }
  exit text.finish(failed)
}
