##! Whole-input check and merge of text already in sort order. core/sort.xsh runs this script for -c, -C and -m on larger
##! files and takes its exit status 99 to mean the ordinary route must decide; it parses only the simple options itself.
use lib.gnu

const BULK_KEY_LOW = -99999999999999999
const BULK_KEY_HIGH = 999999999999999999

type SortIntPair = {left: Int, right: Str}
type SortTextPair = {left: Str, right: Str}
type SortCheck = {index: Int, line: Str, count: Int}

pure numeric_pairs(text: Str, delimiter: Str, field: Int) -> List[SortIntPair]? {
  return null when text.is_empty() or text.find("\"") != null or text.find("\r") != null
  let body = if text.ends_with("\n") { text.byte_slice(0, length: text.byte_len() - 1) } else { text }
  let lines = body.split("\n")
  let keys = if field < 0 {
    body.replace("\n", with: ",")
  } else {
    return null when text.starts_with("\u{feff}")
    let table = csv.decode(text, headers: false, delimiter:) ?? { |_| return null }
    let rows = table.require(List[List[Str]]) ?? { |_| return null }
    return null when rows.len() != lines.len() or rows[0].len() <= field
    (rows |> map .[field]).join(",")
  }
  let json_text = "[" + keys + "]"
  let decoded = json.decode(json_text) ?? { |_| return null }
  let numbers = decoded.require(List[Int]) ?? { |_| return null }
  return null when numbers.len() != lines.len() or json.encode(numbers) != Ok(json_text)
  let low = (numbers |> min()) ?? { |_| return null }
  let high = (numbers |> max()) ?? { |_| return null }
  return null when low < BULK_KEY_LOW or high > BULK_KEY_HIGH
  numbers |> zip(lines)
}

pure text_pairs(text: Str, delimiter: Str, field: Int) -> List[SortTextPair]? {
  return null when text.is_empty() or text.find("\"") != null or text.find("\r") != null or text.starts_with("\u{feff}")
  let body = if text.ends_with("\n") { text.byte_slice(0, length: text.byte_len() - 1) } else { text }
  let lines = body.split("\n")
  let table = csv.decode(text, headers: false, delimiter:) ?? { |_| return null }
  let rows = table.require(List[List[Str]]) ?? { |_| return null }
  return null when rows.len() != lines.len() or rows[0].len() <= field
  (rows |> map .[field]) |> zip(lines)
}

pure split_lines(text: Str) -> List[Str] {
  let body = if text.ends_with("\n") { text.byte_slice(0, length: text.byte_len() - 1) } else { text }
  body.split("\n")
}

pure numbers_in_order(items: List[SortIntPair], reverse: Bool) -> Bool {
  items == (items |> sort(desc: reverse))
}

pure texts_in_order(items: List[SortTextPair], reverse: Bool) -> Bool {
  items == (items |> sort(desc: reverse))
}

pure lines_in_order(lines: List[Str], reverse: Bool, strict: Bool) -> Bool {
  return false unless lines == (lines |> sort(desc: reverse))
  ! strict or set.from(lines).len() == lines.len()
}

pure first_number_disorder(items: List[SortIntPair], reverse: Bool) -> Int {
  return -1 when numbers_in_order(items, reverse)
  var low = 0
  var high = items.len() - 1
  while high - low > 1 {
    let middle = (low + high) / 2
    if numbers_in_order(items[low..middle + 1], reverse) { low = middle } else { high = middle }
  }
  high
}

pure first_text_disorder(items: List[SortTextPair], reverse: Bool) -> Int {
  return -1 when texts_in_order(items, reverse)
  var low = 0
  var high = items.len() - 1
  while high - low > 1 {
    let middle = (low + high) / 2
    if texts_in_order(items[low..middle + 1], reverse) { low = middle } else { high = middle }
  }
  high
}

pure first_line_disorder(lines: List[Str], reverse: Bool, strict: Bool) -> Int {
  return -1 when lines_in_order(lines, reverse, strict)
  var low = 0
  var high = lines.len() - 1
  while high - low > 1 {
    let middle = (low + high) / 2
    if lines_in_order(lines[low..middle + 1], reverse, strict) { low = middle } else { high = middle }
  }
  high
}

pure check_text(text: Str, kind: Str, field: Int, delimiter: Str, reverse: Bool, unique: Bool) -> SortCheck? {
  return {index: -1, line: "", count: 0} when text.is_empty()
  if kind == "line" {
    let lines = split_lines(text)
    let index = first_line_disorder(lines, reverse, unique)
    return {index: index, line: if index >= 0 { lines[index] } else { "" }, count: lines.len()}
  }
  if kind == "number" {
    guard let pairs = numeric_pairs(text, delimiter, field) else { return null }
    let index = first_number_disorder(pairs, reverse)
    return {index: index, line: if index >= 0 { pairs[index].right } else { "" }, count: pairs.len()}
  }
  guard let pairs = text_pairs(text, delimiter, field) else { return null }
  let index = first_text_disorder(pairs, reverse)
  {index: index, line: if index >= 0 { pairs[index].right } else { "" }, count: pairs.len()}
}

pure next_line_start(text: Str, from: Int) -> Int {
  for step in range(4) {
    if let at = text.find("\n", start: from + step) { return at + 1 }
  }
  -1
}

pure merge_text(texts: List[Str], kind: Str, field: Int, delimiter: Str, reverse: Bool, unique: Bool) -> Str? {
  if kind == "line" {
    let merged = collect {
      for text in texts {
        continue when text.is_empty()
        let part = split_lines(text)
        return null unless lines_in_order(part, reverse, false)
        yield @part
      }
    }
    return "" when merged.is_empty()
    let ordered = merged |> sort(desc: reverse)
    let kept = if unique { ordered |> unique-by { |line| line } } else { ordered }
    return kept.join("\n") + "\n"
  }
  if kind == "number" {
    let merged: List[SortIntPair] = collect {
      for text in texts {
        continue when text.is_empty()
        guard let part = numeric_pairs(text, delimiter, field) else { return null }
        return null unless numbers_in_order(part, reverse)
        yield @part
      }
    }
    return "" when merged.is_empty()
    return ((merged |> sort(desc: reverse)) |> map .right).join("\n") + "\n"
  }
  let merged: List[SortTextPair] = collect {
    for text in texts {
      continue when text.is_empty()
      guard let part = text_pairs(text, delimiter, field) else { return null }
      return null unless texts_in_order(part, reverse)
      yield @part
    }
  }
  return "" when merged.is_empty()
  ((merged |> sort(desc: reverse)) |> map .right).join("\n") + "\n"
}

type SortRequest = {check: Str, merge: Bool, kind: Str, field: Int, delimiter: Str, reverse: Bool, unique: Bool, files: List[Str]}

pure parse_request(args: List[Str]) -> SortRequest? {
  var check = ""
  var merge = false
  var numeric = false
  var reverse = false
  var unique = false
  var stable = false
  var specs = []
  var separators = []
  var files = []
  var at = 0
  while at < args.len() {
    let arg = args[at]
    at += 1
    return null when arg == "-" or arg.starts_with("+") or arg.starts_with("--")
    if ! arg.starts_with("-") {
      files += [arg]
      continue
    }
    let raw = bytes.from_text(arg)
    var position = 1
    while position < raw.len() {
      let flag = raw.byte_at(position) ?? 0
      position += 1
      if flag in [99, 67] {
        return null when check != "" and check != arg.byte_slice(position - 1, length: 1)
        check = arg.byte_slice(position - 1, length: 1)
      } else if flag == 109 {
        merge = true
      } else if flag == 110 {
        numeric = true
      } else if flag == 114 {
        reverse = true
      } else if flag == 117 {
        unique = true
      } else if flag == 115 {
        stable = true
      } else if flag in [107, 116] {
        let value = if position < raw.len() {
          arg.byte_slice(position)
        } else {
          return null when at >= args.len()
          at += 1
          args[at - 1]
        }
        if flag == 107 { specs += [value] } else { separators += [value] }
        position = raw.len()
      } else {
        return null
      }
    }
  }
  return null when files.is_empty() or specs.len() > 1 or separators.len() > 1 or (check != "" and merge) or (check == "" and ! merge)
  let delimiter = separators.get(0) ?? ""
  return null when delimiter != "" and (delimiter.byte_len() != 1 or delimiter in ["\n", "\r", "\"", "\\"])
  return null unless check == "" or files.len() == 1
  let base = {check: check, merge: merge, delimiter: delimiter, reverse: reverse, unique: unique, files: files}
  if specs.is_empty() {
    guard numeric else { return {...base, kind: "line", field: -1} }
    return null when stable or unique
    return {...base, kind: "number", field: -1}
  }
  return null when stable or unique or delimiter == ""
  let parts = rx"^([1-9][0-9]{0,8})(n?),([1-9][0-9]{0,8})(n?)$".captures(specs[0])
  return null when parts.len() < 5 or parts[1] != parts[3]
  let field = (parts[1].parse_int() ?? 1) - 1
  if numeric or parts[2] == "n" or parts[4] == "n" { {...base, kind: "number", field: field} } else { {...base, kind: "text", field: field} }
}

proc fail(prog: Str, message: Str) [process] -> Unit {
  eprint f"{prog}: {message}"
}

proc flush(prog: Str, data: Bytes, intermediate: Bool) [io, env, process] -> Unit {
  if let Err(failure) = io.write_stdout_bytes(data) {
    if gnu.errno(failure) == 32 { exit 141 }
    fail(prog, f"write failed: 'standard output': {gnu.strerror(failure)}")
    fail(prog, "write error")
    exit 2
  }
  if let Err(failure) = io.flush_stdout() {
    if gnu.errno(failure) == 32 { exit 141 }
    let action = if intermediate { "write failed" } else { "fflush failed" }
    fail(prog, f"{action}: 'standard output': {gnu.strerror(failure)}")
    fail(prog, "write error")
    exit 2
  }
}

proc check_file(prog: Str, request: SortRequest) [fs, io, env, process, error] -> Bool {
  let name = request.files[0]
  let data = fp"{name}".read_bytes() ?? { |_| return false }
  let text = data.utf8() ?? { |_| return false }
  let length = text.byte_len()
  var start = 0
  var before = 0
  var size = 16384
  loop {
    var end = length
    var boundary = -1
    if start + size < length { boundary = next_line_start(text, start + size) }
    let more = boundary > 0 and boundary < length
    if more {
      let follow = next_line_start(text, boundary)
      end = if follow > 0 { follow } else { length }
    }
    guard let checked = check_text(text.byte_slice(start, length: end - start), request.kind, request.field, request.delimiter, request.reverse, request.unique) else { return false }
    if checked.index >= 0 {
      if request.check == "c" {
        io.write_stderr_bytes(bytes.from_text(f"{prog}: {gnu.quote_bytes(bytes.from_text(name), always: false)}:{before + checked.index + 1}: disorder: {checked.line}\n"))
      }
      exit 1
    }
    return true unless more
    before += checked.count - 1
    start = boundary
    size *= 8
  }
}

proc merge_files(prog: Str, request: SortRequest) [fs, io, env, process, error] -> Bool {
  let texts = collect {
    for name in request.files {
      let data = fp"{name}".read_bytes() ?? { |_| return false }
      yield data.utf8() ?? { |_| return false }
    }
  }
  guard let merged = merge_text(texts, request.kind, request.field, request.delimiter, request.reverse, request.unique) else { return false }
  var at = 0
  while merged.byte_len() - at >= 65536 {
    let cut = (merged.find("\n", start: at + 65535) ?? merged.byte_len() - 1) + 1
    flush(prog, bytes.from_text(merged.byte_slice(at, length: cut - at)), true)
    at = cut
  }
  if at < merged.byte_len() { flush(prog, bytes.from_text(merged.byte_slice(at)), false) }
  true
}

proc main(...argv: List[Str]) [fs, io, env, process, error] {
  guard let request = parse_request(argv[1..]) else { exit 99 }
  for name in request.files {
    let metadata = fs.stat(fp"{name}", follow_symlinks: true) ?? { |_| exit 99 }
    if metadata.mode / 4096 % 16 != 8 { exit 99 }
  }
  let handled = if request.check != "" { check_file(argv[0], request) } else { merge_files(argv[0], request) }
  if ! handled { exit 99 }
}
