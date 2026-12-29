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

type Input = {source: text.TextSource, name: Bytes, records: List[Bytes], pending: Bytes, ended: Bool}

# -1, 0 or 1 by unsigned byte order, shorter first.
pure order(left: Bytes, right: Bytes) -> Int {
  let found = left.compare(right)

  return 0 when found.equal
  return -1 when found.left < found.right

  1
}

proc input_error(name: Bytes, failure: Error) [process, env, error] -> Unit {
  if let Ok(label) = name.utf8() {
    gnu.name_error(label, failure)
  } else {
    text.name_error_bytes(name, failure)
  }
}

proc open_input(name: Bytes) -> Input {
  guard let source = text.open_source_bytes(name) else { |failure| input_error(name, failure); exit 1 }
  Input(source:, name:, records: [], pending: b"", ended: false)
}

# Batch-split each bounded read. Its final segment may continue into the
# next chunk. Accumulate pieces of a long record without recopying them.
proc refill(input: Input, mark: Bytes) -> Input {
  var pieces = []
  if ! input.pending.is_empty() { pieces += [input.pending] }
  loop {
    let chunk = if input.ended { b"" } else { text.read_source(input.source, 32768) ?? { |failure| input_error(input.name, failure); exit 1 } }
    if chunk.is_empty() {
      let records = if pieces.is_empty() { [] } else if pieces.len() == 1 { pieces } else { [bytes.concat(pieces)] }
      return Input(source: input.source, name: input.name, records:, pending: b"", ended: true)
    }
    let segments = chunk.split(mark)
    if segments.len() > 1 {
      let limit = segments.len() - 1
      let records = if pieces.is_empty() {
        segments[..limit]
      } else {
        [bytes.concat([@pieces, segments[0]]), @segments[1..limit]]
      }
      return Input(source: input.source, name: input.name, records:, pending: segments[-1], ended: false)
    }
    pieces += [chunk]
  }
}

proc main(...argv: List[Bytes]) {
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
  let left_name = gnu.argument_bytes(opts.files[0], arguments.raw)
  let right_name = gnu.argument_bytes(opts.files[1], arguments.raw)
  var left = open_input(left_name)
  defer text.close_source(left.source)
  # Read the first input before opening the second, as GNU does.
  left = refill(left, mark)
  var right = open_input(right_name)
  defer text.close_source(right.source)
  # A second "-" used to see the exhausted stdin; retain that behavior.
  if left_name != b"-" or right_name != b"-" { right = refill(right, mark) }
  var left_previous = null
  var right_previous = null
  var first = 0
  var second = 0
  var left_records = left.records
  var right_records = right.records

  let tab2 = if opts.hide1 { b"" } else { delim }
  let tab3 = if opts.hide2 { tab2 } else { bytes.concat([tab2, delim]) }

  var out = []
  var written = 0
  var only1 = 0
  var only2 = 0
  var both = 0
  var unpairable = false
  var bad1 = false
  var bad2 = false

  # Check newly read records after outputting the merge row. Default checking
  # starts with the first unpairable row; earlier pairable disorder is ignored.
  # Advancing both inputs checks file 1 first.
  while first < left_records.len() or second < right_records.len() {
    let step = if first >= left_records.len() { 1 } else if second >= right_records.len() { -1 } else { order(left_records[first], right_records[second]) }
    if step != 0 { unpairable = true }
    if step < 0 {
      only1 += 1
      if ! opts.hide1 {
        let row = left_records[first]
        out += [row, mark]
        written += row.len() + 1
      }
    } else if step > 0 {
      only2 += 1
      if ! opts.hide2 {
        let row = right_records[second]
        out += [tab2, row, mark]
        written += tab2.len() + row.len() + 1
      }
    } else {
      both += 1
      if ! opts.hide3 {
        let row = left_records[first]
        out += [tab3, row, mark]
        written += tab3.len() + row.len() + 1
      }
    }

    if written >= 8192 {
      gnu.write_bytes(bytes.concat(out))
      out = []; written = 0
    }

    let checking = opts.check_order or (! opts.nocheck_order and unpairable)
    if step <= 0 {
      first += 1
      let descending = if first < left_records.len() {
        checking and ! bad1 and order(left_records[first - 1], left_records[first]) > 0
      } else {
        let last = left_records[-1]
        let previous: Bytes? = if first > 1 { left_records[-2] } else { left_previous }
        # Flush before refilling: output rows may retain views of this chunk.
        if written > 0 { gnu.write_bytes(bytes.concat(out)); out = []; written = 0 }
        left = refill(left, mark)
        left_records = left.records
        left_previous = last
        first = 0
        # At EOF recheck the final pair, even when it crossed a chunk boundary.
        checking and ! bad1 and (if left_records.is_empty() {
          previous != null and order(previous, last) > 0
        } else { order(last, left_records[0]) > 0 })
      }
      if descending {
        gnu.error("file 1 is not in sorted order")
        bad1 = true
        if opts.check_order { gnu.write_bytes(bytes.concat(out)); exit 1 }
      }
    }
    if step >= 0 {
      second += 1
      let descending = if second < right_records.len() {
        checking and ! bad2 and order(right_records[second - 1], right_records[second]) > 0
      } else {
        let last = right_records[-1]
        let previous: Bytes? = if second > 1 { right_records[-2] } else { right_previous }
        # Flush before refilling: output rows may retain views of this chunk.
        if written > 0 { gnu.write_bytes(bytes.concat(out)); out = []; written = 0 }
        right = refill(right, mark)
        right_records = right.records
        right_previous = last
        second = 0
        checking and ! bad2 and (if right_records.is_empty() {
          previous != null and order(previous, last) > 0
        } else { order(last, right_records[0]) > 0 })
      }
      if descending {
        gnu.error("file 2 is not in sorted order")
        bad2 = true
        if opts.check_order { gnu.write_bytes(bytes.concat(out)); exit 1 }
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
