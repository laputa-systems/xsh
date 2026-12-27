#!/bin/xsh
use lib.gnu
use lib.text_a2 as text

type Options = {width: Str, goal: Str, crown: Bool, tagged: Bool, split: Bool, uniform: Bool, quick: Bool, prefix: Str, skip_prefix: Str?, exact_prefix: Bool, exact_skip: Bool, help: Bool, version: Bool, paths: List[Str]}

# GNU fmt lays out a paragraph in buffers of at most this many words and word characters. A
# fuller buffer is cut at a low-cost break and its tail starts the next buffer, so these limits
# change the output of long paragraphs.
const MAX_BUFFER_WORDS = 998
const MAX_BUFFER_CHARS = 5000

# A line without tabs or other blanks than spaces.
const PLAIN = rx"^[^\t-\r]*$"

# Width limits report a numeric range error; goals report the selected width's
# data-type bound. Both options use the same diagnostic name.
proc size(value: Str, limit: Int, width: Bool) -> Int {
  guard rx"^[ \t\n\u{b}\u{c}\r]*[+]?[0-9]+$".matches(value) else {
    gnu.error(f"invalid width: {gnu.quote_value(value)}")
    exit 1
  }
  if let Ok(number) = value.trim().parse_int() {
    return number when number <= limit
  }
  let reason = if width { "Numerical result out of range" } else { "Value too large for defined data type" }
  gnu.error(f"invalid width: {gnu.quote_value(value)}: {reason}")
  exit 1
}

pure indent(line: Bytes) -> Int {
  var at = 0
  while at < line.len() and line.byte_at(at) == 32 { at += 1 }
  at
}

pure words_of(line: Bytes) -> List[Bytes] {
  var start = 0
  collect {
    for at in range(line.len()) {
      let byte = line.byte_at(at) ?? 0
      if byte == 32 or (byte >= 9 and byte <= 13) {
        yield line[start..at] when at > start
        start = at + 1
      }
    }
    yield line[start..] when start < line.len()
  }
}

type Word = {data: Bytes, gap: Int, new_line: Bool}

pure word_parts(line: Bytes) -> List[Word] {
  var at = 0
  var first = true
  if PLAIN.matches(line.utf8() ?? "\t") {
    var gap = 0
    return collect {
      for part in line.split(b" ") {
        if part.is_empty() { gap += 1; continue }
        yield {data: part, gap: gap, new_line: first}
        first = false
        gap = 1
      }
    }
  }
  collect {
    while at < line.len() {
      let gap_start = at
      while at < line.len() and ((line.byte_at(at) ?? 0) == 32 or ((line.byte_at(at) ?? 0) >= 9 and (line.byte_at(at) ?? 0) <= 13)) { at += 1 }
      let begin = at
      while at < line.len() and (line.byte_at(at) ?? 0) != 32 and ! ((line.byte_at(at) ?? 0) >= 9 and (line.byte_at(at) ?? 0) <= 13) { at += 1 }
      if at > begin { yield {data: line[begin..at], gap: begin - gap_start, new_line: first}; first = false }
    }
  }
}

type Layout = {cost: Int, length: Int, next: Int}

pure sentence(word: Bytes) -> Bool {
  var at = word.len() - 1
  while at >= 0 and (word.byte_at(at) ?? 0) in [34, 39, 41, 93, 125] { at -= 1 }
  (word.byte_at(at) ?? 0) in [46, 33, 63]
}

# The space written before words[index]. Uniform spacing and a new input line use two spaces only
# after a word that ends a sentence in the input (final), not after any sentence-like word.
pure spacing(words: List[Word], index: Int, uniform: Bool) -> Int {
  if uniform or words[index].new_line { if final_word(words, index - 1) { 2 } else { 1 } } else { words[index].gap }
}

pure final_word(words: List[Word], index: Int) -> Bool {
  index + 1 == words.len() or (sentence(words[index].data) and (words[index + 1].new_line or words[index + 1].gap > 1))
}

# Costs of a break before words[begin]. The previous word only counts inside the buffer that
# starts at block_start, because a buffer's first line has no earlier line to be compared with.
pure break_cost(words: List[Word], begin: Int, block_start: Int) -> Int {
  var cost = 4900
  if begin > block_start {
    let previous = words[begin - 1].data
    let last = previous.byte_at(previous.len() - 1) ?? 0
    if sentence(previous) { cost += if final_word(words, begin - 1) { -2500 } else { 360000 } } else if (last >= 33 and last <= 47) or (last >= 58 and last <= 64) or (last >= 91 and last <= 96) or (last >= 123 and last <= 126) { cost -= 1600 } else if begin > block_start + 1 and final_word(words, begin - 2) { cost += 40000 / (previous.len() + 2) }
  }
  let first = words[begin].data.byte_at(0) ?? 0
  if first in [34, 39, 40, 91, 96] { cost -= 1600 } else if final_word(words, begin) { cost += 22500 / (words[begin].data.len() + 2) }
  cost
}

type Flushed = {next_start: Int, last_length: Int}

# Costs of the cheapest layout of words[begin..end) for every suffix, indexed by end - start.
# A buffer's first line is measured with first_length and cannot be compared with the line
# before it unless previous_length (the last line already written) is known.
pure layout_buffer(words: List[Word], sizes: List[Int], gaps: List[Int], begin: Int, end: Int, width: Int, goal: Int, first_length: Int, later_length: Int, previous_length: Int) -> List[Layout] {
  var layouts: List[Layout] = [{cost: 0, length: 0, next: end}]
  for offset in range(end - begin) {
    let start = end - offset - 1
    var length = if start == begin { first_length } else { later_length }
    var best = {cost: 9223372036854775807, length: 0, next: start + 1}
    for stop in range(start + 1, end + 1) {
      length += sizes[stop - 1] + (if stop > start + 1 { gaps[stop - 1] } else { 0 })
      break when length > width and stop > start + 1
      let suffix = layouts[end - stop]
      var cost = suffix.cost
      if stop < end {
        let departure = goal - length
        cost += 100 * departure * departure
        if suffix.next < end { let difference = length - suffix.length; cost += 50 * difference * difference }
      }
      if start == begin and previous_length > 0 { let difference = length - previous_length; cost += 50 * difference * difference }
      if cost < best.cost { best = {cost: cost, length: length, next: stop} }
    }
    layouts += [{cost: best.cost + break_cost(words, start, begin), length: best.length, next: best.next}]
  }
  layouts
}

# The spaces of a line as tabs where they reach one, for input that has tabs.
pure with_tabs(line: Bytes) -> Bytes {
  var column = 0
  var gap = 0
  bytes.concat(collect {
    for part in line.split(b" ") {
      if part.is_empty() { gap += 1; continue }
      let target = column + gap
      if column + 1 < target / 8 * 8 {
        while column < target / 8 * 8 { yield b"\t"; column = (column / 8 + 1) * 8 }
      }
      yield bytes.from_text(text.padding(target - column))
      yield part
      column = target + part.len()
      gap = 1
    }
  })
}

# Writes words[begin..end) as lines. A flush instead cuts at the line start that GNU's
# credit-biased comparison prefers and writes only the lines before that cut.
proc emit_buffer(words: List[Word], sizes: List[Int], gaps: List[Int], begin: Int, end: Int, flushing: Bool, first: Str, later: Str, tabs: Bool, width: Int, goal: Int, previous_length: Int) -> Flushed {
  let layouts = layout_buffer(words, sizes, gaps, begin, end, width, goal, first.byte_len(), later.byte_len(), previous_length)
  var cut = end
  if flushing {
    var best_break = 9223372036854775807
    var candidate = layouts[end - begin].next
    while candidate < end {
      let following = layouts[end - candidate].next
      let line_cost = layouts[end - candidate].cost - layouts[end - following].cost
      if line_cost < best_break { cut = candidate; best_break = line_cost }
      if best_break <= 9223372036854775807 - 3 { best_break += 3 }
      candidate = following
    }
  }
  var line_start = begin
  var last_length = previous_length
  while line_start < cut {
    let line = layouts[end - line_start]
    last_length = line.length
    var out: List[Bytes] = [bytes.from_text(if line_start == begin { first } else { later })]
    for index in range(line_start, line.next) {
      if index > line_start { out += [if gaps[index] == 1 { b" " } else { bytes.from_text(text.padding(gaps[index])) }] }
      out += [words[index].data]
    }
    let line_text = bytes.concat(out)
    gnu.write_bytes(bytes.concat([if tabs { with_tabs(line_text) } else { line_text }, b"\n"]))
    line_start = line.next
  }
  {next_start: cut, last_length: last_length}
}

# Optimize each suffix once. Costs favor sentence boundaries, discourage
# false sentence breaks after initials, and balance neighboring filled lines.
proc paragraph(lines: List[Bytes], width: Int, goal: Int, quick: Bool, first: Str, later: Str, tabs: Bool, uniform: Bool) {
  let words = lines |> flat-map(word_parts)
  return when words.is_empty()
  if quick {
    let breaks = collect {
      var begin = 0
      while begin < words.len() {
        var end = begin
        var length = if begin == 0 { first.byte_len() } else { later.byte_len() }
        while end < words.len() {
          let added = words[end].data.len() + (if end > begin { spacing(words, end, uniform) } else { 0 })
          break when length + added > width and end > begin
          length += added; end += 1
        }
        yield end
        begin = end
      }
    }
    var line_start = 0
    for end in breaks {
      var out: List[Bytes] = [bytes.from_text(if line_start == 0 { first } else { later })]
      for item in words[line_start..end] |> enumerate() {
        if item.index > 0 { out += [bytes.from_text(text.padding(spacing(words, line_start + item.index, uniform)))] }
        out += [item.value.data]
      }
      let line_text = bytes.concat(out)
      gnu.write_bytes(bytes.concat([if tabs { with_tabs(line_text) } else { line_text }, b"\n"])); line_start = end
    }
  } else {
    let sizes = [word.data.len() for word in words]
    let gaps = [if index == 0 { 0 } else { spacing(words, index, uniform) } for index in range(words.len())]
    var begin = 0
    var previous_length = 0
    var chars = 0
    for index in range(words.len()) {
      let word_size = sizes[index]
      if index > begin and (index - begin == MAX_BUFFER_WORDS or chars + word_size > MAX_BUFFER_CHARS) {
        let flushed = emit_buffer(words, sizes, gaps, begin, index, true, first, later, tabs, width, goal, previous_length)
        begin = flushed.next_start
        previous_length = flushed.last_length
        chars = 0
        for at in range(begin, index) { chars += sizes[at] }
      }
      chars += word_size
    }
    let _ = emit_buffer(words, sizes, gaps, begin, words.len(), false, first, later, tabs, width, goal, previous_length)
  }
}

proc modernize(argv: List[Str]) -> List[Str] {
  var enabled = true
  var value = false
  for item in argv |> enumerate() {
    if item.value == "--" { enabled = false }
    if enabled and ! value and rx"^-[0-9]".matches(item.value) {
      return ["-w", item.value.byte_slice(1), @argv[1..]] when item.index == 0
      gnu.error(f"invalid option -- {item.value.byte_slice(1, length: 1)}; -WIDTH is recognized only when it is the first\noption; use -w N instead")
      exit 1
    }
    value = item.value in ["-w", "--width", "-g", "--goal", "-p", "--prefix", "-P", "--skip-prefix"]
  }
  argv
}

# The margin that a tagged paragraph of one line has for the rest, if it is
# wrapped: that of the paragraph before, or another one where it is no other.
pure tag_margin(first: Str, before: Str) -> Str {
  if before != first { before } else if first == "" { "   " } else { "" }
}

proc main(...argv: List[Bytes]) {
  let arguments = text.normalize_arguments(argv)
  let opts: Options = cli.applet(modernize(arguments.values), {
    gnu: {status: 1},
    width: {form: "-w --width WIDTH", default: ""},
    goal: {form: "-g --goal WIDTH", default: ""},
    crown: {form: "-c --crown-margin", default: false},
    tagged: {form: "-t --tagged-paragraph", default: false},
    split: {form: "-s --split-only", default: false},
    uniform: {form: "-u --uniform-spacing", default: false},
    quick: {form: "-q --quick", default: false},
    prefix: {form: "-p --prefix PREFIX", default: ""},
    skip_prefix: {form: "-P --skip-prefix PREFIX"},
    exact_prefix: {form: "-x --exact-prefix", default: false},
    exact_skip: {form: "-X --exact-skip-prefix", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    paths: {form: "...FILE"},
  })?
  if opts.help { gnu.help("Usage: fmt [OPTION]... [FILE]...\nReformat paragraphs.\n  -w, --width=WIDTH\n  -g, --goal=WIDTH\n  -c, --crown-margin\n  -t, --tagged-paragraph\n  -s, --split-only\n  -u, --uniform-spacing\n  -q, --quick\n  -p, --prefix=PREFIX"); return }
  if opts.version { gnu.version("fmt"); return }
  let requested_width = if opts.width != "" { size(opts.width, 2500, true) } else { -1 }
  let goal_value = if opts.goal == "" { 0 } else { size(opts.goal, if requested_width >= 0 { requested_width } else { 75 }, false) }
  let width = if requested_width >= 0 { requested_width } else if opts.goal != "" { goal_value + 10 } else { 75 }
  # Without -g the goal is LEEWAY (7) percent short of the width, computed as GNU does.
  let goal = if opts.goal == "" { width * 187 / 200 } else { goal_value }
  # GNU -p treats leading ASCII spaces in its argument as a minimum
  # indentation, not as literal bytes after the input line's indentation.
  let prefix_lead = if opts.exact_prefix { 0 } else { indent(bytes.from_text(opts.prefix)) }
  let prefix = opts.prefix.byte_slice(prefix_lead)
  let prefix_bytes = bytes.from_text(prefix)
  var prefix_core_end = prefix_bytes.len()
  while prefix_core_end > 0 and prefix_bytes.byte_at(prefix_core_end - 1) == 32 { prefix_core_end -= 1 }
  var failed = false
  var tabs = false
  var secondary = ""
  let paths = if opts.paths.is_empty() { [b"-"] } else { text.argument_bytes_list(arguments, opts.paths) }
  for name in paths {
    guard let data = text.read_operand_bytes(name) else { |failure| text.cannot_open_bytes(name, failure); failed = true; continue }
    var lines = []
    var first = ""
    var later = ""
    var paragraph_prefix_margin = 0
    for raw in text.records(data) {
      if ! tabs and raw.find(b"\t") != null { tabs = true }
      let line = text.expand(raw, {stops: [], interval: 8, relative: false})
      let margin = indent(line)
      let prefix_start = if opts.exact_prefix { 0 } else { margin }
      let matches = margin >= prefix_lead and (prefix == "" or line[prefix_start..prefix_start + prefix_bytes.len()] == prefix_bytes)
      let skip_start = if opts.exact_skip { 0 } else { margin }
      let skipped = if let ignored_prefix = opts.skip_prefix { let encoded = bytes.from_text(ignored_prefix); line[skip_start..skip_start + encoded.len()] == encoded } else { false }
      var prefix_end = margin + prefix_bytes.len()
      while prefix_end < line.len() and line.byte_at(prefix_end) == 32 { prefix_end += 1 }
      let current = text.padding(margin) + prefix + text.padding(prefix_end - margin - prefix_bytes.len())
      # A line blank after the prefix is a paragraph separator, not a wordless
      # paragraph whose prefix disappears. The exact-prefix extension is unchanged.
      let prefixed_blank = ! opts.exact_prefix and ! skipped and matches and prefix_end == line.len()
      let blank = words_of(line).is_empty() or prefixed_blank
      let prefix_shift = ! opts.exact_prefix and ! prefix_bytes.is_empty() and ! lines.is_empty() and margin != paragraph_prefix_margin
      let boundary = blank or skipped or ! matches or prefix_shift or opts.split or (opts.tagged and lines.len() == 1 and current == first) or (! lines.is_empty() and current != later and ! ((opts.crown or opts.tagged) and lines.len() == 1))
      if boundary and ! lines.is_empty() {
        if opts.tagged and lines.len() == 1 { later = tag_margin(first, secondary) }
        secondary = later
        paragraph(lines, width, goal, opts.quick, first, later, tabs, opts.uniform); lines = []
      }
      if blank or skipped or ! matches {
        let content = if ! opts.exact_prefix and ! skipped and margin == line.len() {
          # GNU retains only the minimum prefix indentation on an over-indented
          # blank line when the prefix consists entirely of spaces.
          if prefix_bytes.is_empty() and margin > prefix_lead { bytes.from_text(text.padding(prefix_lead)) } else { b"" }
        } else if prefixed_blank {
          bytes.concat([bytes.from_text(text.padding(margin)), prefix_bytes[..prefix_core_end]])
        } else if opts.prefix == "" and ! skipped and margin == line.len() { b"" } else { raw }
        gnu.write_bytes(bytes.concat([content, b"\n"]))
        continue
      }
      if lines.is_empty() { first = current; later = current; paragraph_prefix_margin = margin } else if lines.len() == 1 and (opts.crown or opts.tagged) { later = current }
      lines += [line[current.byte_len()..]]
    }
    if opts.tagged and lines.len() == 1 { later = tag_margin(first, secondary) }
    secondary = later
    paragraph(lines, width, goal, opts.quick, first, later, tabs, opts.uniform)
  }
  exit text.finish(failed)
}
