#!/bin/xsh
use lib.gnu
use lib.text_a2 as text

const USAGE = """Usage: comm [OPTION]... FILE1 FILE2
Compare sorted files FILE1 and FILE2 line by line.

When FILE1 or FILE2 (not both) is -, read standard input.

With no options, produce three-column output.  Column one contains
lines unique to FILE1, column two contains lines unique to FILE2,
and column three contains lines common to both files.

  -1                      suppress column 1 (lines unique to FILE1)
  -2                      suppress column 2 (lines unique to FILE2)
  -3                      suppress column 3 (lines that appear in both files)

      --check-order       check that the input is correctly sorted, even
                            if all input lines are pairable
      --nocheck-order     do not check that the input is correctly sorted
      --output-delimiter=STR  separate columns with STR
      --total             output a summary
  -z, --zero-terminated   line delimiter is NUL, not newline
      --help        display this help and exit
      --version     output version information and exit

Comparisons use native byte values in every locale; LC_COLLATE does not
change the merge order or the sorted-order checks.

Examples:
  comm -12 file1 file2  Print only lines present in both file1 and file2.
  comm -3  file1 file2  Print lines in file1 not in file2, and vice versa.
"""

type CommOptions = {
  hide1: Bool,
  hide2: Bool,
  hide3: Bool,
  check_order: Bool,
  nocheck_order: Bool,
  delimiter: List[Str],
  total: Bool,
  zero: Bool,
  help: Bool,
  version: Bool,
  files: List[Str],
}

# Records of `data` separated by `sep`; a final unterminated record counts.
pure split_records(data: Bytes, sep: Int) -> List[Bytes] {
  let parts = data.split(if sep == 0 { b"\0" } else { b"\n" })
  if parts[-1].is_empty() { parts[..parts.len() - 1] } else { parts }
}

# -1, 0 or 1 by unsigned byte order, shorter first.
pure order(left: Bytes, right: Bytes) -> Int {
  let found = left.compare(right)

  return 0 when found.equal
  return -1 when found.left < found.right

  1
}

proc read_input(name: Bytes) [fs, process, env, error, io] -> Bytes {
  guard let data = text.read_operand_bytes(name) else { |failure|
    if let Ok(label) = name.utf8() {
      gnu.name_error(label, failure)
    } else {
      text.name_error_bytes(name, failure)
    }
    exit 1
  }

  data
}

proc main(...argv: List[Bytes]) [fs, process, env, error, io] {
  let arguments = gnu.prepare_arguments(argv)
  let opts: CommOptions = cli.applet(
    arguments.text,
    {
      gnu: {status: 1},
      hide1: {form: "-1", default: false},
      hide2: {form: "-2", default: false},
      hide3: {form: "-3", default: false},
      check_order: {form: "--check-order", default: false, conflicts: ["nocheck_order"]},
      nocheck_order: {form: "--nocheck-order", default: false, conflicts: ["check_order"]},
      delimiter: {form: "--output-delimiter STR", repeated: true},
      total: {form: "--total", default: false},
      zero: {form: "-z --zero-terminated", default: false},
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
    gnu.version("comm")
    return
  }

  if opts.files.is_empty() {
    gnu.missing_operand()
  }

  if opts.files.len() == 1 {
    let name = gnu.argument_bytes(opts.files[0], arguments.raw)
    if let Ok(label) = name.utf8() {
      gnu.missing_operand_after(label)
    }
    gnu.usage_error(f"missing operand after {gnu.quote_value_bytes(name)}")
  }

  if opts.files.len() > 2 {
    let name = gnu.argument_bytes(opts.files[2], arguments.raw)
    if let Ok(label) = name.utf8() {
      gnu.extra_operand(label)
    }
    gnu.usage_error(f"extra operand {gnu.quote_value_bytes(name)}")
  }

  let requested_delimiter = gnu.argument_bytes(opts.delimiter.get(0) ?? "\t", arguments.raw)
  for option in opts.delimiter {
    guard gnu.argument_bytes(option, arguments.raw) == requested_delimiter else {
      gnu.error("multiple output delimiters specified")
      exit 1
    }
  }
  let delim = if requested_delimiter.is_empty() { b"\0" } else { requested_delimiter }

  let sep = if opts.zero { 0 } else { 10 }
  let mark = bytes.from_ints([sep])?
  let left = read_input(gnu.argument_bytes(opts.files[0], arguments.raw)) |> split_records(_, sep)
  let right = read_input(gnu.argument_bytes(opts.files[1], arguments.raw)) |> split_records(_, sep)

  let tab2 = if opts.hide1 { b"" } else { delim }
  let tab3 = if opts.hide2 { tab2 } else { bytes.concat([tab2, delim]) }
  let mode = if opts.check_order { "always" } else if opts.nocheck_order { "never" } else { "default" }

  var out = []
  var first = 0
  var second = 0
  var only1 = 0
  var only2 = 0
  var both = 0
  var unpairable = false
  var bad1 = false
  var bad2 = false

  # Check newly read records after outputting the merge row. Default checking
  # starts with the first unpairable row; earlier pairable disorder is ignored.
  # Advancing both inputs checks file 1 first, and EOF rechecks its final pair.
  while first < left.len() or second < right.len() {
    let step = if first >= left.len() {
      1
    } else if second >= right.len() {
      -1
    } else {
      order(left[first], right[second])
    }

    if step != 0 {
      unpairable = true
    }

    if step < 0 {
      if ! opts.hide1 {
        out += [left[first], mark]
      }

      only1 += 1
    } else if step > 0 {
      if ! opts.hide2 {
        out += [tab2, right[second], mark]
      }

      only2 += 1
    } else {
      if ! opts.hide3 {
        out += [tab3, left[first], mark]
      }

      both += 1
    }

    let checking = mode == "always" or (mode == "default" and unpairable)

    if step <= 0 {
      first += 1
      let current = if first < left.len() { first } else { first - 1 }

      if checking and current > 0 and order(left[current - 1], left[current]) > 0 and ! bad1 {
        gnu.error("file 1 is not in sorted order")
        bad1 = true

        if mode == "always" {
          gnu.write_bytes(bytes.concat(out))
          exit 1
        }
      }
    }

    if step >= 0 {
      second += 1
      let current = if second < right.len() { second } else { second - 1 }

      if checking and current > 0 and order(right[current - 1], right[current]) > 0 and ! bad2 {
        gnu.error("file 2 is not in sorted order")
        bad2 = true

        if mode == "always" {
          gnu.write_bytes(bytes.concat(out))
          exit 1
        }
      }
    }
  }

  if opts.total {
    out += [bytes.from_text(f"{only1}"), delim, bytes.from_text(f"{only2}"), delim, bytes.from_text(f"{both}"), delim, b"total", mark]
  }

  gnu.write_bytes(bytes.concat(out))

  if bad1 or bad2 {
    gnu.error("input is not in sorted order")
    exit 1
  }
}
