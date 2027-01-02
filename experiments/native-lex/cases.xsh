use sqlite

type Token = {text: Str, at: List[Int], next: Int?}

const names: Map[Str] = {a: "first", ab: "second"}
const bytes_digits = b"abcdefghijklmnopqrstuvwxyz0123456789"
const FIRST = Token("first", [3, 4], null)
const sticky_size: Size = .Short
const fixed_sizes: List[Size] = [.Empty, .Long]
const for_text_map: Map[Int] = {a: 1, x: 2, y: 3}
const for_second_map: Map[Int] = {bb: 7, a: 9}
const dense_digits = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29]

error Case = Failed(message: Str, code: Int)
error OtherCase = Boom

type Kept = {first: Result[Int], second: Int}

type Copies = {before: List[Int], after: List[Int], kept: Map[Int, Int], counts: Map[Int, Int], total: Int}

# Two failing operands show which one is evaluated first; copies taken before a write keep their values.
proc case_copies(n: Int, text: Str) [] -> Result[Copies] {
  let chars = text.split("")
  var items = []
  var cursor = 0
  while cursor < chars.len() { items += [cursor]; cursor += 1 }
  if n == 1 { items[cursor + 1] = 9223372036854775807 + cursor }
  if n == 2 { items[9223372036854775807 + cursor] = items[cursor + 1] }
  if n == 3 { cursor = items[cursor + 1] - items[cursor + 2] }
  let before = items
  items[0] = 100
  items += [200]
  var counts: Map[Int, Int] = {}
  counts[1] = 1
  let kept = counts
  counts[1] = 2
  counts[2] = 3
  var total = 0
  for item in items { items[1] = item; total += item }
  {before: before, after: items, kept: kept, counts: counts, total: total}
}

pure checked(n: Int) -> Result[Int] {
  return Err(Case.Failed(message: "low", code: n)) when n < 2
  Ok(n)
}

# A Result that is kept is a value: only `?` and a discarded call propagate its error.
pure case_kept_result(n: Int, text: Str) -> Result[Int] {
  let kept = checked(n)
  let other = checked(text.byte_len())?
  return kept when n == 7
  Ok(other)
}

pure case_result_items(n: Int, text: Str) -> Result[Int] {
  var items = []
  items += [checked(n)]
  items += [checked(text.byte_len())]
  Ok(items.len() + (items[0] ?? 40))
}

pure case_result_choice(n: Int, text: Str) -> Result[Int] {
  let chosen = if text == "" { checked(n) } else { checked(3) }
  Ok((chosen ?? 100) + 1)
}

pure case_result_record(n: Int, text: Str) -> Kept {
  {first: checked(n), second: text.byte_len()}
}

pure case_unsigned_let(n: Int, text: Str) -> Int {
  let size: UInt = n - 2
  size + text.byte_len()
}

pure case_unsigned_assign(n: Int, text: Str) -> Int {
  var size: UInt = text.byte_len()
  size = n
  size -= 1
  size
}

pure case_parts(n: Int, text: Str) -> Int {
  text.split("").len() + text.split(",").len() * n
}

# The two calls fail with different codes, so the error names the one that ran first.
pure case_call_order(n: Int, text: Str) -> Result[Int] {
  Ok(checked(n)? + checked(text.byte_len() - 1)?)
}

# The loop runs over the list as it was before the body wrote to it.
pure case_written_list(n: Int, text: Str) -> List[Int] {
  var values = [n, 2]
  for value in values {
    values += [value + text.byte_len()]
    values[0] = 9
  }

  values
}

pure case_kept_items(n: Int, text: Str) -> List[Str] {
  let rows = [text.split(","), [text]]
  [item for row in rows for item in row if item.byte_len() != n]
}

pure case_guard(n: Int, text: Str) -> Str {
  let parts = text.split(",")
  guard let part = parts.get(n) else { return "none" }
  part
}

pure case_find(n: Int, text: Str) -> Int {
  match text.find("b") {
    null => n
    at => (at ?? 0) * 2
  }
}

# "ab" starts with "a" and ends with "b", so exchanging the two predicates changes the result.
pure case_edges(n: Int, text: Str) -> Int {
  let first = if text.starts_with("a") { 1 } else { 0 }
  let last = if text.ends_with("b") { 2 } else { 0 }
  first + last + n
}

# Each function passes an error on in its own way, so the call path of a traceback differs.
pure propagated(n: Int) -> Result[Int] { Ok(checked(n)? + 1) }

pure returned(n: Int) -> Result[Int] { propagated(n - 1) }

pure held(n: Int) -> Result[Int] {
  let result = propagated(n)
  result
}

proc stated(n: Int) [error] {
  fail "negative" when returned(n)? < 0
}

pure case_path_returned(n: Int, text: Str) -> Result[Int] {
  Ok(returned(n)? + returned(text.byte_len())?)
}

pure case_path_kept(n: Int, text: Str) -> Result[Int] {
  Ok(held(n)? + held(text.byte_len())?)
}

proc case_path_stated(n: Int, text: Str) [error] -> Result[Int] {
  stated(n)
  stated(text.byte_len())
  Ok(n)
}

# The second error is equal to the one that `??` handles, but it has its own path.
pure case_path_handled(n: Int, text: Str) -> Result[Int] {
  Ok((returned(n) ?? checked(n)?) + text.byte_len())
}

pure case_path_unpropagated(n: Int, text: Str) -> Result[Int] {
  return checked(n) when text == ""
  returned(n)
}

pure case_spin(n: Int, text: Str) -> Int {
  var turn = 0
  while text == "spin" or (turn < n and turn < 3) { turn = if turn < 1000 { turn + 1 } else { 0 } }
  turn
}

enum Size { Empty, Short, Long }

enum Frame { Idle, Payload(Int), Note(Int, Str) }

type Cursor = {size: Size, start: Int, name: Str, seen: List[Int], note: Str? = null}

pure size_of(text: Str, limit = 3, longest: Size = .Long) -> Size {
  return .Empty when text == ""
  if text.byte_len() < limit { .Short } else { longest }
}

pure moved(state: Cursor, by: Int, why = "moved") -> Cursor {
  var next = state
  next.start += by
  next.name += why
  next.seen += [by]
  next.note = why
  next
}

pure size_name(size: Size) -> Str {
  match size {
    Empty => "empty"
    Short => "short"
    Long => "long"
  }
}

pure case_variants(n: Int, text: Str) -> Str {
  let size = size_of(text)
  let other = size_of(text, longest: .Short)
  let same = if size == other { "same" } else { "other" }
  let wanted: Size = if n > 1 { .Long } else { .Empty }
  return size_name(size) + "!" + same when size != wanted and size != .Short
  size_name(size) + same + size_name(size_of(text, n))
}

# A store changes only its own copy of a record, and an overflow stops it.
pure case_record_stores(n: Int, text: Str) -> List[Cursor] {
  let first = Cursor(.Empty, 1, text, [])
  var second = first
  second.size = size_of(text)
  second.start += n
  second.start -= 1
  let third = moved(second, n)
  second.seen = third.seen
  second.seen += [n]
  [first, second, third, moved(third, 1, why: "again")]
}

pure wound(state: Cursor, by: Int) -> Cursor {
  var next = state
  next.start = by
  next.name = f"{state.start}{state.name}{next.start}"
  next.seen += [state.seen.len()]
  if state.seen.is_empty() or state.name.is_empty() { next.note = null }
  next
}

# A record that is handed on keeps the fields it had for whoever still reads them.
pure case_record_handed(n: Int, text: Str) -> List[Cursor] {
  var state = Cursor(.Short, n, text, [n])
  let first = state
  state = wound(state, 2)
  state = wound(state, state.start)
  let second = state
  for step in [1, 2] { state = wound(moved(state, step), step) }
  [first, second, state, wound(first, 9)]
}

pure case_bytes(n: Int, text: Str) -> List[Int] {
  var found = [text.byte_at(n) ?? -1, text.byte_at(-1) ?? -2]
  if text.byte_at(n) == 98 { found += [1] }
  if text.byte_at(n + 1) != 44 { found += [2] }
  if (text.byte_at(0) ?? -1) in [97, 98] { found += [3] }
  let letter = text.byte_slice(0, 1)
  found += [letter.ord() ?? 0, text.ord() ?? 0]
  found
}

pure case_byte_overflow(n: Int, text: Str) -> Int { text.byte_at(n + 9223372036854775807) ?? n }

pure case_division(n: Int, text: Str) -> Int {
  let low = -9223372036854775807 - 1
  return low / (n - 1) when text == ""
  return low % n when text == "ab"
  (n * 7 + 3) / 2 - n % (text.byte_len() - 8)
}

pure case_regex(n: Int, text: Str) -> Bool {
  let two = rx"^[ab]{2}$".matches(text)
  two or (n > 1 and rx"é$".matches(text + "é".byte_slice(0, 0)))
}

pure case_numbers(n: Int, text: Str) -> Int {
  guard let given = f"{n}".parse_int() else { return -5 }
  guard let other = text.parse_int() else { return given }
  given + other
}

pure lookup(n: Int, text: Str) -> Str? {
  return null when n == 0
  return null when n == 1 and text == ""
  names.get(text) ?? text
}

pure case_optional_binding(n: Int, text: Str) -> Str {
  var answer = "none"
  if let found = lookup(n, text) {
    answer = found + "."
  } else if n == 0 {
    answer += "zero"
  } else {
    answer += text
  }
  answer
}

pure case_from_end(n: Int, text: Str) -> Str {
  let parts = text.split(",")
  let last = parts[-1]
  return last when n < 2
  last + parts[-3]
}

pure case_decode(n: Int, text: Str) -> Str {
  guard let value = json.decode("\"" + text + (if n == 2 { "" } else { "\"" })) else { return "not JSON" }
  guard let decoded = value.require(Str) else { return "not a text" }
  decoded
}

pure case_decode_error(n: Int, text: Str) -> Result[Str] {
  let value = json.decode(if n > 2 { text } else { f"[{n}]" })?
  Ok(value.require()?)
}

pure case_ranges(n: Int, text: Str) -> List[Int] {
  var seen = [line for line in range(1, n + 1)]
  for down in range(n, n - 3) { seen += [down * 10] }
  for never in range(n, n) { seen += [never] }
  for step in range(0, text.count_chars()) {
    continue when step == 1
    break when step > 3
    seen += [step + 100]
  }
  seen
}

pure case_range_ends(n: Int, text: Str) -> Int {
  var total = 0
  for item in range(9223372036854775807 - n, 9223372036854775807) { total += item - 9223372036854775800 }
  for item in range(total + text.byte_len(), total - 90) { break when item < total; total += 1 }
  for item in range(-9223372036854775807, if n > 3 { 9223372036854775807 } else { 0 - 9223372036854775807 }) { total += item }
  total
}

pure case_map_index(n: Int, text: Str) -> Int {
  var places: Map[Int, Int] = {}
  var groups: Map[Int, List[Str]] = {}
  for part in text.split(",") { places[part.byte_len()] = n; groups[n] = [part, text] }
  let own = groups[n]
  places[1] + own.len() + groups[n][1].count_chars() + (if n > 3 { places[n] } else { 0 })
}

pure case_join(n: Int, text: Str) -> Str {
  let parts = text.split(",")
  let none = [part for part in parts if part.byte_len() > 40]
  parts.join("+") + parts.join("") + none.join(text) + [f"{n}", text].join(text)
}

pure case_constant_records(n: Int, text: Str) -> List[Token] {
  let empty = Token("", [], null)
  var own = FIRST
  own.next = n
  own.at += [n]
  var found: List[Token] = [FIRST, own, empty]
  if "a" in text { found += [FIRST] }
  found
}

# Record controls also exercise the boxed ownership-transfer route: source
# evaluation order, width subtyping, and returned records in mixed consumers.
type ControlPair = {left: Int, right: Int}

pure record_argument(row: ControlPair, offset: Int) -> Int {
  row.left + offset
}

# Later argument evaluation changes the caller's binding, never the earlier
# argument's value. This remains a named translator refusal until supported.
pure record_argument_snapshot(n: Int, text: Str) -> Int {
  var row = {left: n, right: text.byte_len()}
  let observed = record_argument(row, { row = {left: 0, right: 0}; 1 })
  observed + row.left
}

# At MAX both operands fail. The error belongs to the first source field,
# although the physical layout sorts field names in the opposite order.
pure case_record_field_order(n: Int, text: Str) -> ControlPair {
  {right: n + 1, left: n + text.byte_len() + 2}
}

type ControlMixed = {left: Int, flag: Bool, word: Str, right: Int}

pure record_list_item(n: Int, text: Str) -> Result[ControlMixed] {
  fail "negative item" when n < 0
  Ok({word: text, flag: n == 0, right: n + 1, left: n + 2})
}

pure case_record_direct_list(n: Int, text: Str) -> Result[List[ControlMixed]] {
  Ok([record_list_item(i, text)? for i in [n, 0]])
}

pure record_mixed_item(n: Int, text: Str) -> Result[ControlMixed] {
  fail "negative item" when n < 0
  Ok({word: text, flag: n == 0, right: n + 1, left: n + 2})
}

type ControlConsumers = {first: Int, rows: List[ControlMixed]}

pure case_record_mixed_consumer(n: Int, text: Str) -> Result[ControlConsumers] {
  let first = record_mixed_item(n, text)?
  let rows = [record_mixed_item(i, text)? for i in [0, n]]
  Ok({first: first.left, rows})
}

type ControlNarrow = {left: Int}

pure record_narrow(row: ControlNarrow) -> ControlNarrow { row }

pure case_record_width(n: Int, text: Str) -> ControlNarrow {
  let wider = {left: n, extra: text}
  record_narrow(wider)
}


# Each dynamic list operand can be the first failure. The comparison matrix
# triggers positions 0..4 for n=-1..3 and success for n=7/MAX.
pure long_list_item(n: Int, at: Int, text: Str) -> Result[ControlMixed] {
  return Err(Case.Failed(message: "long list item", code: at)) when n == at - 1
  Ok({word: text, flag: at == 0, right: at, left: at + 1})
}

pure case_long_list(n: Int, text: Str) -> Result[List[ControlMixed]] {
  Ok([long_list_item(n, 0, text)?, long_list_item(n, 1, text)?, long_list_item(n, 2, text)?,
      long_list_item(n, 3, text)?, long_list_item(n, 4, text)?])
}

# Both nested and outer lists use the dynamic long-list emission; the
# comprehension still uses its existing collection-builder path.
pure case_long_nested(n: Int, text: Str) -> List[List[Int]] {
  [[n, 0, 1, 2, 3], [1, n, 2, 3, 4], [2, 3, n, 4, 5],
   [3, 4, 5, n, 6], [i for i in range(0, text.byte_len() % 6)]]
}

pure case_long_record_snapshots(n: Int, text: Str) -> List[Cursor] {
  var state = Cursor(.Short, n, text, [n])
  let before = state
  state = wound(state, 2)
  let second = state
  state = wound(state, 3)
  [before, second, state, wound(before, 9), wound(second, 10), wound(state, 11)]
}

# Empty/small/static lists retain their existing emission paths.
pure case_list_shapes(n: Int, text: Str) -> List[List[Int]] {
  let empty = []
  let small = [n, text.byte_len(), 0, 1]
  let static = [1, 2, 3, 4, 5, 6]
  [empty, small, static]
}

pure long_word(n: Int = 2, label: Str = "default") -> Str {
  f"{n}{label}"
}

# Exercise literal/default table entries, a prepared map, and the fully
# verified requirement path together with a long dynamic literal.
pure case_long_checks_defaults(n: Int, text: Str) -> Result[List[Str]] {
  let value = json.decode(if n > 2 { text } else { "\"text\"" })?
  let decoded = value.require(Str)?
  Ok([long_word(), long_word(n), long_word(n, label: text), names.get("a") ?? "", decoded, text])
}

pure case_word_ops(n: Int, text: Str) -> Int {
  let base = n * 9 - 4
  let mask = text.byte_len() + 7
  let mixed = base.word_and(mask).word_or(n + 1).word_xor(base.word_shr(1)).word_sar(2)
  mixed.word_shl(3).word_shr(1) + (n - 3).word_sar(4).word_and(-1)
}

pure case_word_shift_count(n: Int, text: Str) -> Int {
  let count = if text == "" { n } else { 2 }
  (n * 3).word_shl(count).word_xor((n + 1).word_shr(count))
}

pure case_bytes_reads(n: Int, text: Str) -> List[Int] {
  let mark = text.byte_len()
  var found = [bytes_digits.len(), bytes_digits.byte_at(n) ?? -1, bytes_digits.byte_at(-1) ?? -2, bytes_digits.byte_at(40) ?? -3]
  found += [bytes.read_le(bytes_digits, 4, n) ?? -4, bytes.read_be(bytes_digits, 4, n) ?? -5]
  found += [bytes.read_le(bytes_digits, 8, 1) ?? -6, bytes.read_be(bytes_digits, 8, 1) ?? -7]
  found += [bytes.read_le(bytes_digits, 2, 2) ?? -8, bytes.read_le(bytes_digits, 3, 2) ?? -9, bytes.read_le(bytes_digits, 1, 40) ?? -10]
  found += [bytes.read_le(bytes_digits, 4, n + mark) ?? -11, bytes.read_be(bytes_digits, 2, mark) ?? -12]
  if (bytes.read_le(bytes_digits, 4, 0) ?? 0) > 0 { found += [1] }
  if bytes_digits.byte_at(1) == 98 { found += [2] }
  if bytes_digits.is_empty() { found += [3] }
  found
}

pure case_bytes_sum(n: Int, text: Str) -> Int {
  let limit = if n < 0 { 0 } else if n > bytes_digits.len() { bytes_digits.len() } else { n }
  var total = text.byte_len()
  var count = 0
  for byte in bytes_digits {
    if count < limit { total += byte * (count + 1) }
    count += 1
  }
  total + count
}

pure case_bytes_slice(n: Int, text: Str) -> List[Int] {
  let rest = text.byte_slice(if text == "" { 0 } else { 1 })
  let tail = text.byte_slice(text.byte_len())
  let nonnegative = if n < 0 { 0 } else { n }
  let piece = bytes_digits.slice(nonnegative, 4)
  let from_end = bytes_digits.slice(nonnegative)
  let begin = if n < 0 { 1 } else { n }
  let whole = bytes_digits.slice(begin, 2)
  let again = piece.slice(1, 2)
  [rest.byte_len(), tail.byte_len(), piece.len(), from_end.len(), whole.len(), again.len(), piece.byte_at(0) ?? -1, again.byte_at(0) ?? -2]
}

pure case_bytes_pack(n: Int, text: Str) -> Result[List[Int]] {
  let order = if text == "" { "little" } else { "big" }
  let wide = bytes.pack_le(n, 8)?
  let big = bytes.pack_be(n, 4)?
  let signed = bytes.pack_signed(n, 8, order)?
  let signed_big = bytes.pack_signed(n, 4, "big")?
  Ok([wide.len(), big.len(), signed.len(), signed_big.len(), wide.byte_at(0) ?? -1, big.byte_at(0) ?? -1,
      wide.byte_at(7) ?? -2, signed.byte_at(7) ?? -3, signed_big.byte_at(3) ?? -4, bytes.read_le(wide, 8, 0) ?? -5])
}

pure case_bytes_pack_errors(n: Int, text: Str) -> List[Int] {
  let invalid = bytes.pack_le(n, 3) ?? b"none"
  let fallen = bytes.pack_be(n, 4) ?? b"fallback"
  let order = if text == "" { "middle" } else { text }
  let endian = bytes.pack_signed(n, 4, order) ?? b"odd"
  [invalid.len(), fallen.len(), fallen.byte_at(0) ?? -1, fallen.byte_at(7) ?? -2, endian.len(), endian.byte_at(0) ?? -3]
}

pure error_make(n: Int, text: Str) -> Case {
  .Failed(message: text, code: n)
}

pure case_error_raised(n: Int, text: Str) -> Result[Int] {
  Err(error_make(n + 1, text))
}

pure case_error_branch(n: Int, text: Str) -> Result[Int] {
  if n < 0 { Err(Case.Failed(message: text, code: n)) } else { Ok(n * 2) }
}

pure case_error_fallback(n: Int, text: Str) -> Int {
  let first = case_error_raised(n, text) ?? -7
  let second = case_error_branch(n, text) ?? -9
  first + second
}

pure case_discard_comp(n: Int, text: Str) -> List[List[Int]] {
  let zeros = [n for _ in range(6)]
  let from_text = [text.byte_len() for _ in bytes_digits]
  let filtered = [index for index in range(10) if index % 2 == 1]
  let items = [index for index in [5, 6, 7]]
  [zeros, from_text, filtered, items]
}

pure case_bytes_module(n: Int, text: Str) -> Result[List[Int]] {
  let from_text = bytes.from_text(text)
  let joined = bytes.concat([from_text, b"-", bytes.from_text("xy")])
  let zeros = bytes.zero(n + 2)?
  let ints = bytes.from_ints([65, 66, n, 255])?
  let patched = bytes.with_bytes(joined, 1, b"ZZ") ?? b"none"
  let missed = bytes.with_bytes(joined, 100, b"ZZ") ?? b"miss"
  Ok([from_text.len(), joined.len(), zeros.len(), ints.len(), patched.len(), missed.len(),
      patched.byte_at(0) ?? -1, patched.byte_at(1) ?? -2, patched.byte_at(2) ?? -3, ints.byte_at(2) ?? -4])
}

pure case_bytes_module_errors(n: Int, text: Str) -> List[Int] {
  let negative_zero = bytes.zero(n - text.byte_len()) ?? b"z"
  let bad_int = bytes.from_ints([n, 256]) ?? b"i"
  let bad_negative = bytes.from_ints([n, -1]) ?? b"j"
  let empty_concat = bytes.concat([])
  [negative_zero.len(), bad_int.len(), bad_negative.len(), empty_concat.len()]
}

# Enum variants with fields: construction and equality compare the payload.
# Patterns that bind variant fields: whole binding arms and nested field patterns.
pure frame_size_sum(frame: Frame) -> Int {
  match frame {
    Idle => 0
    Payload(value) => value
    Note(at, label) => at + label.byte_len()
  }
}

pure frame_rank(frame: Frame) -> Int {
  match frame {
    Idle => 0
    Payload(1) => 11
    Payload(value) => value
    Note(2, "x") => 20
    Note(at, _) => at
  }
}

pure case_variant_patterns(n: Int, text: Str) -> List[Int] {
  let idle: Frame = Idle
  let payload = Payload(n + 1)
  let note = Note(n, text)
  let one = Payload(1)
  let two = Note(2, "x")
  [frame_size_sum(idle), frame_size_sum(payload), frame_size_sum(note), frame_rank(idle), frame_rank(payload), frame_rank(one), frame_rank(note), frame_rank(two)]
}

pure case_variant_fields(n: Int, text: Str) -> List[Bool] {
  let payload = Payload(n + 1)
  let twin = Payload(n + 1)
  let other = Payload(n)
  let note = Note(n, text)
  let idle: Frame = Idle
  [payload == twin, payload == other, payload == idle, idle == Idle, note == Note(n, text), note == Note(n, text + "!")]
}

pure variant_helper(n: Int) -> Int { n * 2 + 1 }

# A variant whose field calls a covered function: the value is bound before `rt.tag`.
pure case_variant_call(n: Int, text: Str) -> List[Int] {
  let frame = Note(variant_helper(n), text)
  let payload = Payload(variant_helper(n + 1))
  let idle: Frame = Idle
  [if frame == Note(n * 2 + 1, text) { 1 } else { 0 }, if payload == Payload(n * 2 + 3) { 1 } else { 0 }, if idle == Idle { 1 } else { 0 }]
}

pure case_record_spread(n: Int, text: Str) -> List[Cursor] {
  let base = Cursor(.Empty, 1, text, [])
  let changed = {...base, start: n, seen: [n]}
  let renamed = {...changed, name: text + "!"}
  let twice = {...base, start: 7, start: n + 2}
  [base, changed, renamed, twice]
}

pure case_const_spread(n: Int, text: Str) -> List[Token] {
  let base = {...FIRST, text: text}
  let with_next = {...base, next: n}
  [base, with_next]
}

# Method calls whose arguments call covered functions: arguments are bound before the rt call.
pure pick_index(n: Int) -> Int { if n > 2 { 2 } else { n } }
pure pick_key(n: Int, text: Str) -> Str { if n > 0 { text } else { "zz" } }
pure pick_bytes(n: Int) -> Bytes { if n > 1 { b"cd" } else { b"ab" } }

pure case_method_call_args(n: Int, text: Str) -> Result[List[Int]] {
  let items = [10, 20, 30]
  let data = b"abcdef"
  var out = []
  out += [items.get(pick_index(n))?]
  out += [for_text_map.get(pick_key(n, text)) ?? -1]
  out += [if let Ok(value) = names.get(pick_key(n, text)) { value.byte_len() } else { -2 }]
  out += [data.find(pick_bytes(n), start: pick_index(n)) ?? -3]
  out += [if data.starts_with(pick_bytes(n)) { 1 } else { 0 }]
  out += [if data.ends_with(pick_bytes(n)) { 1 } else { 0 }]
  out += [data.hex().byte_len()]
  out += [text.replace(pick_key(n, text), with: "XY").byte_len()]
  out += [text.find(pick_key(n, text), start: pick_index(n)) ?? -4]
  Ok(out)
}

# Slice expressions on a dense-list constant, a local list and a Str, with open and negative bounds.
pure case_list_slice(n: Int, text: Str) -> List[Int] {
  let items = if n < 0 { [1, 2, 3] } else { dense_digits }
  let from_one = items[1..]
  let to_two = items[..2]
  let mid = items[1..3]
  let neg = items[-2..]
  let tail = text[1..]
  let piece = dense_digits[n..n + 2]
  [from_one.len(), to_two.len(), mid.len(), neg.len(), tail.byte_len(), piece.len(), from_one[0], mid[0], neg[0], piece[0]]
}

# Loops over Bytes values that are temporaries: slices, `if` results and a `??` fallback.
pure case_bytes_loop_slice(n: Int, text: Str) -> List[Int] {
  let data = b"abcdef"
  var total = 0
  for byte in data[n..] {
    total = total * 31 + byte
  }
  var count = 0
  for _ in data[1..3] {
    count += 1
  }
  let chosen = if n > 2 { data[2..4] } else { data }
  var chosen_total = 0
  for byte in chosen {
    chosen_total += byte + text.byte_len()
  }
  var patched = 0
  for byte in bytes.with_bytes(data, 1, b"XY") ?? b"" {
    patched = patched * 3 + byte
  }
  [total, count, chosen_total, patched]
}

# Str-keyed map stores and `key in map` membership.
pure case_str_map(n: Int, text: Str) -> List[Int] {
  var marked: Map[Bool] = {}
  marked[text] = true
  marked["fixed"] = n > 1
  let present = if text in marked { 1 } else { 0 }
  let absent = if "missing" in marked { 1 } else { 0 }
  let known = if "fixed" in marked { 1 } else { 0 }
  var counts: Map[Int] = {}
  counts[text] = n
  counts["other"] = n + 1
  let got = marked.get(text) ?? false
  let count = counts.get(text) ?? -1
  let other = counts.get("other") ?? -1
  var empty_counts: Map[Int] = {}
  [present, absent, known, if got { 1 } else { 0 }, count, other, marked.len(), counts.len(), if marked.is_empty() { 1 } else { 0 }, if empty_counts.is_empty() { 1 } else { 0 }]
}
# Compound stores into lists: List[Int] `+=`/`-=` and List[List[Int]] `+=` a list.
pure case_compound_stores(n: Int, text: Str) -> List[Int] {
  var counts = [0, 1, 2, 3]
  counts[n % 4] += 5
  counts[0] -= 1
  counts[text.byte_len() % 4] += n * 2
  var groups: List[List[Int]] = [[], [1]]
  groups[n % 2] += [n + 7]
  groups[0] += [4, 5]
  groups[1] += [text.byte_len()]
  [counts[0], counts[1], counts[2], counts[3], groups[0].len(), groups[1].len(), groups[n % 2][0], groups[0][0] + groups[0][1], groups[1][groups[1].len() - 1]]
}

# Str methods (upper, trim, trim_end, translate, fields, parse_int_decimal, repeat), Map.keys and Bytes.compare/repeat.
pure case_str_methods(n: Int, text: Str) -> Result[List[Int]] {
  let upper = text.upper()
  let trimmed = ("  " + text + "  ").trim()
  let trimmed_end = (text + "  ").trim_end()
  let translated = text.translate("a", "XY")
  let fields = (" " + text + " a b ").fields()
  let parts = (text + ",a,b").fields(",")
  let keys = for_text_map.keys()
  let first = b"abc"
  let compared = first.compare(b"abd")
  let same = first.compare(b"abc")
  let parsed = text.parse_int_decimal() ?? -1
  let number = "42".parse_int_decimal() ?? -1
  let doubled = if let Ok(t) = "ab".repeat(n) { t.byte_len() } else { -1 }
  let pad = " ".repeat(n) ?? ""
  let zeros = b"\x00".repeat(n) ?? b""
  let again = b"\x00".repeat(n)?.len()
  Ok([upper.byte_len(), trimmed.byte_len(), trimmed_end.byte_len(), translated.byte_len(), fields.len(), parts.len(), keys.len(), keys[0].byte_len(), if compared.equal { 1 } else { 0 }, compared.byte, compared.line, compared.left, compared.right, if same.equal { 1 } else { 0 }, parsed, number, doubled, pad.byte_len(), zeros.len(), again])
}

type Rel = {offset: Int, value: Int}

pure pick_rel(items: List[Rel], n: Int) -> Rel? {
  for item in items { return item when item.offset >= n }
  null
}

# `Bytes.utf8()` as a Result (match, if let, `??`, `?`), `decode_lossy()`, and a null match on a narrowed optional.
pure case_utf8_nullmatch(n: Int, text: Str) -> Result[List[Int]] {
  let raw = bytes.from_text(text)
  let valid = if let Ok(t) = raw.utf8() { t.byte_len() } else { -1 }
  let measured = raw.utf8()?.count_chars()
  let bad = bytes.from_ints([255, 254, n % 128])?
  let rejected = if let Ok(t) = bad.utf8() { t.byte_len() } else { -2 }
  let recovered = bad.utf8() ?? "none"
  let loose = bad.decode_lossy().byte_len()
  let items = [Rel(offset: 1, value: 10), Rel(offset: 5, value: 50)]
  let found = pick_rel(items, n)
  let missed = if found == null { -3 } else { (found ?? Rel(offset: 0, value: 0)).value }
  let hit = pick_rel([Rel(offset: 2, value: 20)], 1)
  let last = if hit == null { -4 } else { (hit ?? Rel(offset: 0, value: 0)).value }
  Ok([valid, measured, rejected, recovered.byte_len(), loose, missed, last])
}

type Row = {name: Str, at: Int}

# List pipelines: sort-by a field, sort-by a closure, sort(), where a field, and chained stages.
pure case_pipelines(n: Int, text: Str) -> List[Int] {
  let rows = [Row("b", 2), Row("a", 1), Row("c", n)]
  let ordered = rows |> sort-by .at
  let named = ordered |> sort-by .name
  let plain = [3, 1, 2] |> sort()
  let kept = rows |> where .at >= 2
  let indexes = [2, 0, 1] |> sort-by { |index| rows[index].at }
  let chained = [3, 1, 2, 1] |> where . > 1 |> sort()
  [ordered[0].at, ordered[2].at, named[0].at, named[2].at, plain[0], plain[2], kept.len(), kept[0].name.byte_len(), indexes[0], indexes[1], indexes[2], chained[0], chained.len(), text.byte_len()]
}

error Problem = Small(value: Int, message: Str) | Big(value: Int, message: Str) | Plain

pure problem_of(n: Int) -> Result[Int, Problem] {
  if n < 0 { Err(.Small(value: -n, message: "negative")) } else if n > 10 { Err(.Big(value: n, message: "big")) } else if n == 5 { Err(.Plain("five")) } else { Ok(n * 2) }
}

pure problem_size(problem: Problem) -> Int {
  match problem {
    Problem.Small {value: value, message: label, ..} => value + label.byte_len()
    Problem.Big {value: value, message: label, ..} => value * 10 + label.byte_len()
    else => -1
  }
}

pure problem_result_size(result: Result[Int, Problem]) -> Int {
  match result {
    Ok(value) => value
    Err(.Small {value: value, ..}) => value * 3
    Err(.Big {value: value, ..}) => value * 2
    Err(_) => -7
  }
}

pure problem_text(problem: Problem, extra: Str) -> Int {
  let message = problem.message
  let shown = f"{problem.message}{extra}"
  message.byte_len() + shown.byte_len()
}

# Statement and expression matches on error families: variant tests, named field bindings, Err(...) over a Result, and field reads.
pure case_error_patterns(n: Int, text: Str) -> List[Int] {
  let small = Problem.Small(value: n + 1, message: text)
  let big = Problem.Big(value: n, message: "b")
  let plain: Problem = .Plain("p")
  let missing: Result[Int, Problem] = Err(.Small(value: n + 2, message: "m"))
  [problem_size(small), problem_size(big), problem_size(plain), problem_result_size(problem_of(n)), problem_result_size(problem_of(n + 100)), problem_result_size(problem_of(5)), problem_result_size(Ok(n)), problem_result_size(missing), problem_text(small, "!"), problem_text(big, "")]
}

type Slot = {start: Int, name: Str, items: List[Int]}

# Stores through paths: a field of a list element, a field push on a list element, and a nested list element.
pure case_path_stores(n: Int, text: Str) -> List[Int] {
  var slots = [Slot(1, text, []), Slot(2, "b", [7])]
  slots[1].start = n + 10
  slots[0].start += 1
  slots[0].name = f"{text}!"
  slots[n % 2].items += [n]
  slots[1].items += [3, 4]
  var grid = [[false, false], [false, true]]
  grid[0][1] = true
  grid[1][1] = false
  [slots[0].start, slots[1].start, slots[0].name.byte_len(), slots[1].name.byte_len(), slots[0].items.len(), slots[1].items.len(), if grid[0][1] { 1 } else { 0 }, if grid[1][1] { 1 } else { 0 }]
}


# Text matches: a Str switch with an else arm, as a value and as a statement.
pure tag_name(tag: Str) -> Str {
  match tag {
    "b" => "bool"
    "c" => "char"
    "x" => "i64"
    else => ""
  }
}

pure code_of(problem: Str, n: Int) -> Int {
  match problem {
    "small" => n
    "big" => n * 10
    "five" => -5
    else => -1
  }
}

pure case_str_match(n: Int, text: Str) -> List[Int] {
  let name = tag_name(text[0..1])
  let first = match text { "ab" => 1, "xyz" => 2, else => 3 }
  var total = 0
  for piece in text.split(",") {
    match piece {
      "a" => total += n
      "b" => total += n * 2
      else => total += 100
    }
  }
  [name.byte_len(), first, total, code_of("big", n), code_of("five", n), code_of(text, n), tag_name(text[0..1]).byte_len()]
}

# A `loop` statement: break, continue, and a return out of the loop.
pure find_limit(n: Int, limit: Int) -> Int {
  var total = 0
  var step = 0
  loop {
    step += 1
    continue when step % 3 == 0
    total += step
    break when total > n or step >= limit
  }
  total + step
}

pure count_bytes(text: Str) -> Int {
  var count = 0
  var index = 0
  loop {
    let ch = text.byte_at(index)
    break when ch == null
    index += 1
    continue when ch == 32
    count += 1
  }
  count * 100 + index
}

pure early(n: Int) -> Result[Int] {
  var value = 0
  var count = 0
  loop {
    value += n + 1
    count += 1
    return Ok(value + count) when value > 7
    return Err(Case.Failed(message: "stuck", code: count)) when count > 100
  }
}

pure case_loops(n: Int, text: Str) -> List[Int] {
  [find_limit(n, 10), count_bytes(text), early(n) ?? -1]
}

# List concatenation (`left + right`) of Ints, Strs, and a fallback-filled list.
pure case_list_concat(n: Int, text: Str) -> List[Int] {
  let left = [n, n + 1]
  let right = [-n for _ in range(3)]
  let joined = left + right
  let first = [n * 2]
  let marked = first + joined
  var words = ["c"]
  for item in [text, "b"] { let head = [item.upper()]; words = head + words }
  let optional: List[Int]? = if n > 1 { joined } else { null }
  let tail = [99]
  let base = optional ?? [-1 for _ in range(2)]
  let filled = base + tail
  [joined.len(), marked[0], marked[1], words[0].byte_len(), words[2].byte_len(), filled.len(), filled[0], filled[-1]]
}

pure case_const_tags(n: Int, text: Str) -> List[Str] {
  let chosen: Size = if n > 0 { sticky_size } else { fixed_sizes[text.byte_len() % 2] }
  let same = if chosen == sticky_size { "same" } else { "diff" }
  [size_name(sticky_size), size_name(chosen), same]
}

pure byte_shift(value: Int, index: Int) -> Int {
  value.word_shr(index * 8).word_and(255)
}

pure byte_width(n: Int) -> Int {
  if n < 0 { 1 } else { 2 }
}

# A call or loop in an argument evaluates `rt` mutably, so the generated call binds it first.
pure case_bytes_computed(n: Int, text: Str) -> Result[List[Int]] {
  let packed = bytes.from_ints([byte_shift(n, index) for index in range(4)]) ?? b""
  let joined = bytes.concat([bytes.pack_le(n + index, 2) ?? b"x" for index in range(2)])
  let zeroed = bytes.zero(byte_width(n) + 1)?
  let patched = bytes.with_bytes(joined, byte_width(n) - 1, bytes.pack_le(1, 1) ?? b"") ?? b""
  let read = bytes.read_le(joined, byte_width(n), byte_width(n)) ?? -1
  let order = if text == "" { "little" } else { "big" }
  let signed = bytes.pack_signed(n, byte_width(n), order) ?? b""
  Ok([packed.len(), joined.len(), zeroed.len(), patched.len(), read, signed.len(), packed.byte_at(0) ?? -2, patched.byte_at(1) ?? -3])
}

# Result patterns: if-let expressions and statements, a match statement, and a bound error passed on.
pure case_result_patterns(n: Int, text: Str) -> Result[List[Int]] {
  let parsed = if let Ok(value) = text.parse_int() { value } else { -1 }
  let packed = if let Ok(data) = bytes.pack_signed(n, 2, "little") { data.len() } else { -7 }
  var too_big = -8
  if let Ok(data) = bytes.from_ints([n, 300]) {
    too_big = data.len()
  }
  let fitted = if let Ok(data) = bytes.from_ints([n + 1, 2]) { data.len() } else { -9 }
  let poked = bytes.with_bytes(b"abcd", 1, b"XY")?.byte_at(1) ?? -10
  Ok([parsed, packed, too_big, fitted, poked])
}

proc case_result_propagate(n: Int, text: Str) [error] -> Result[List[Int]] {
  match bytes.from_ints([n, 200]) {
    Ok(built) => Ok([built.len(), text.byte_len()])
    Err(problem) => Err(problem)
  }
}

proc case_result_statements(n: Int, text: Str) -> List[Int] {
  var out = if let Ok(data) = bytes.pack_signed(n, 2, "little") { [data.len(), data.byte_at(0) ?? -1] } else { [-1] }
  if let Ok(value) = text.parse_int() {
    out += [value * 2]
  } else {
    out += [-2]
  }
  match n {
    0 => out += [100]
    1 => out += [200]
    else => out += [300 + n]
  }
  out
}

type ForRow = {name: Str, at: Int}

pure case_for_enumerate(n: Int, text: Str) -> List[Int] {
  let rows = [ForRow(text, n + index) for index in range(4)]
  var out = [n]
  for index, row in rows {
    out += [index * row.at + row.name.byte_len()]
  }
  for index, char in ["ab", "cd"] {
    out += [index + char.byte_len()]
  }
  out
}

pure case_for_enumerate_break(n: Int, text: Str) -> Int {
  var total = text.byte_len()
  for index, value in [n, n + 1, n + 2, n + 3] {
    continue when index == 2
    total += index * value
  }
  for index, value in [5, 6, 7, 8] {
    break when index == 1
    total += index + value
  }
  total
}

pure case_for_map(n: Int, text: Str) -> List[Int] {
  var out = [n, text.byte_len()]
  for {key, value} in for_text_map {
    out += [key.byte_len() * 100 + value + n]
  }
  for {key, value} in for_second_map {
    out += [value * 1000 + key.byte_len()]
  }
  for {key, value: _} in for_text_map {
    out += [key.byte_len()]
  }
  for {value, key: _} in for_second_map {
    out += [value]
  }
  out
}

# Bytes predicates and finds, List/Map get as Result values, hex and replace.
pure case_method_results(n: Int, text: Str) -> Result[List[Int]] {
  let items = [10, 20, 30]
  var out = []
  let data = b"abcdef"
  out += [if data.starts_with(b"abc") { 1 } else { 0 }]
  out += [if data.starts_with(b"def") { 1 } else { 0 }]
  out += [if data.ends_with(b"def") { 1 } else { 0 }]
  out += [data.find(b"cd") ?? -1]
  out += [data.find(b"cd", start: 3) ?? -1]
  out += [data.find(b"zz") ?? -1]
  out += [data.find(bytes.from_text(text), start: n) ?? -2]
  out += [if let Ok(value) = items.get(n) { value } else { -1 }]
  out += [if let Ok(value) = items.get(2) { value } else { -1 }]
  if let Ok(value) = items.get(n + 1) { out += [value] }
  let chosen = items.get(1)?
  out += [chosen]
  var counts: Map[Int, Int] = {}
  counts[1] = 7
  counts[2] = n
  out += [for_text_map.get("a") ?? -3]
  out += [if let Ok(value) = for_text_map.get("zz") { value } else { -4 }]
  out += [counts.get(2)?]
  out += [if let Ok(value) = counts.get(9) { value } else { -5 }]
  out += [names.get("ab")?.byte_len()]
  out += [text.find("a", start: n) ?? -6]
  out += [text.find("a", start: 2) ?? -6]
  out += [data.hex().byte_len()]
  out += [text.replace("a", with: "xy").byte_len()]
  Ok(out)
}

# Recursive helpers are refused by the default translator; hybrid callers reach them through a boundary.
pure hybrid_countdown(k: Int) -> Int {
  if k < 1 { 0 } else if k > 17 { 17 } else { hybrid_countdown(k - 1) + 1 }
}

pure case_hybrid_recursive(n: Int, text: Str) -> Int {
  hybrid_countdown(if n > 20 { 20 } else { n }) + text.byte_len()
}

# A refused callee for an uncovered construct: `Str.lines()`.
pure hybrid_lines_count(text: Str) -> Int {
  text.lines().len()
}

pure case_hybrid_construct(n: Int, text: Str) -> Int {
  hybrid_lines_count(text) * 10 + n
}

pure hybrid_forward(k: Int, text: Str) -> Int {
  hybrid_lines_count(text) + k
}

pure case_hybrid_transitive(n: Int, text: Str) -> Int {
  hybrid_forward(n, text) * 2
}

# A refused callee that returns Err.
pure hybrid_result(k: Int, text: Str) -> Result[Int] {
  return Err(Case.Failed(message: "hybrid", code: k)) when k < 0 or text == ""
  Ok(text.lines().len() + k)
}

pure case_hybrid_result(n: Int, text: Str) -> Result[Int] {
  if let Ok(value) = hybrid_result(n, text) { Ok(value * 2) } else { Err(Case.Failed(message: "kept", code: n)) }
}

pure case_hybrid_propagate(n: Int, text: Str) -> Result[Int] {
  Ok(hybrid_result(n, text)? + 1)
}

pure hybrid_inner_question(k: Int, text: Str) -> Result[Int] {
  let extra = text.lines().len()
  Ok(hybrid_result(k, text)? + extra)
}

pure case_hybrid_nested(n: Int, text: Str) -> Result[Int] {
  hybrid_inner_question(n, text)
}

# A refused callee that handles its own propagated error before returning.
pure hybrid_handles(k: Int, text: Str) -> Int {
  let extra = text.lines().len()
  (hybrid_inner_question(k, text) ?? 11) + extra
}

pure case_hybrid_handled(n: Int, text: Str) -> Result[Int] {
  let first = hybrid_handles(n, text)
  return Err(Case.Failed(message: "later", code: first)) when n < 0
  Ok(first)
}

# A refused callee with a defer: a failing deferred action becomes the Result's Err.
pure hybrid_defer_fails(k: Int) -> Result[Unit] {
  return Err(Case.Failed(message: "deferred", code: k)) when k < 0
  Ok(())
}

proc hybrid_deferred(k: Int, text: Str) [error] -> Result[Int] {
  var count = text.lines().len()
  defer hybrid_defer_fails(k)
  return Err(Case.Failed(message: "body", code: k)) when k == 7
  Ok(count + k)
}

proc case_hybrid_defer(n: Int, text: Str) [error] -> Result[Int] {
  Ok(hybrid_deferred(n, text)? + 1)
}

# An in-memory database fixture for the sqlite cases; the driver opens one per engine run.
proc sqlite_fixture() [fs] -> Result[SqliteDb, Error] {
  sqlite.memory()
}

# A SqliteDb parameter passes through compiled code to the evaluator's sqlite operations.
proc case_sqlite_execute(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let created = db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)")?
  let first = db.execute("INSERT INTO t (name) VALUES (?)", [text])?
  let second = if n < 0 {
    db.execute("INSERT INTO t (id, name) VALUES (1, ?)", [text])?
  } else {
    db.execute("INSERT INTO t (name) VALUES (?)", [text + "!"])?
  }
  let updated = db.execute("UPDATE t SET name = ? WHERE id = 1", [f"{n}:{text}"])?
  let removed = db.execute("DELETE FROM t WHERE id = 1")?
  Ok([created, first, second, updated, removed])
}

# Query returns its columns and cells; a missing cell is null and an empty result keeps its columns.
proc case_sqlite_query(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (name TEXT, n INTEGER)")?
  let _ = db.execute("INSERT INTO t (name, n) VALUES (?, ?)", [text, n])?
  let _ = db.execute("INSERT INTO t (name, n) VALUES (NULL, ?)", [n + 1])?
  let table = db.query("SELECT name, n FROM t ORDER BY rowid")?
  let row = table.rows[0]
  let name = row[0].require(Str)?
  let number = row[1].require(Int)?
  let missing = if table.rows[1][0] == null { 1 } else { 0 }
  let empty = db.query("SELECT name, n FROM t WHERE 0")?
  Ok([table.columns.len(), table.rows.len(), name.byte_len(), number, missing, empty.columns.len(), empty.rows.len()])
}

# Default transaction modes, rollback, an explicit immediate mode and a nested begin that fails.
proc case_sqlite_transaction(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, label TEXT, count INTEGER)")?
  let before = if db.in_transaction() { 1 } else { 0 }
  db.begin(.Immediate)
  let inside = if db.in_transaction() { 1 } else { 0 }
  let _ = db.execute("INSERT INTO t (label, count) VALUES (?, ?)", [text, n])?
  db.rollback()
  let rolled = if db.in_transaction() { 1 } else { 0 }
  db.begin()
  let _ = db.execute("INSERT INTO t (label, count) VALUES (?, ?)", [text, n + text.byte_len()])?
  if n == 7 {
    db.begin()
  }
  db.commit()
  let after = if db.in_transaction() { 1 } else { 0 }
  Ok([before, inside, rolled, after])
}

# A close outcome as an integer: 0 for success, 1 for an error.
pure sqlite_closed_code(result: Result[Unit, Error]) -> Int {
  if let Ok(_) = result { 0 } else { 1 }
}

# Closing a handle closes every alias: later operations and a second close report a closed database.
proc case_sqlite_close(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (label TEXT, x INTEGER)")?
  let _ = db.execute("INSERT INTO t (label, x) VALUES (?, ?)", [text, n])?
  db.close()
  let executed = db.execute("INSERT INTO t (label, x) VALUES (?, ?)", [text, n]) ?? -1
  let again = sqlite_closed_code(db.close())
  let closed = if db.in_transaction() ?? true { 1 } else { 0 }
  Ok([executed, again, closed])
}

# A deferred rollback runs on an early error return and is skipped after a commit.
proc case_sqlite_defer(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (x INTEGER)")?
  db.begin(.Immediate)
  defer { if db.in_transaction() ?? false { let _ = db.rollback() } }
  let _ = db.execute("INSERT INTO t (x) VALUES (?)", [n])?
  return Err(Case.Failed(message: text, code: n)) when n < 0
  db.commit()
  Ok([if db.in_transaction() { 1 } else { 0 }, n])
}

# A handle passes through a compiled function and back to its caller without copying a capability.
proc sqlite_alias(db: SqliteDb) -> SqliteDb {
  db
}

proc case_sqlite_identity(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (x INTEGER)")?
  let alias = sqlite_alias(db)
  let first = alias.execute("INSERT INTO t (x) VALUES (?)", [n])?
  let second = db.execute("INSERT INTO t (x) VALUES (?)", [n + text.byte_len()])?
  Ok([first, second])
}

# A callee refused by the default translator; hybrid callers pass handles through a boundary.
proc hybrid_sqlite_count(db: SqliteDb, text: Str) [fs, error] -> Result[Int, Error] {
  let table = db.query("SELECT name FROM t WHERE name = ? AND length(name) = ?", [text, text.byte_len()])?
  table.rows.len() + text.lines().len()
}

proc hybrid_sqlite_pick(db: SqliteDb, other: SqliteDb, text: Str) [fs, error] -> Result[SqliteDb, Error] {
  let _ = db.query("SELECT 1")?
  let _ = db.execute("INSERT INTO t (name) VALUES (?)", [text])?
  let _ = text.lines().len()
  Ok(other)
}

proc case_hybrid_sqlite_boundary(db: SqliteDb, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let _ = db.execute("CREATE TABLE t (name TEXT)")?
  let _ = db.execute("INSERT INTO t (name) VALUES (?)", [text])?
  let matched = hybrid_sqlite_count(db, text)?
  let missing = hybrid_sqlite_count(db, "missing")?
  let alias = hybrid_sqlite_pick(db, db, text)?
  let inserted = alias.execute("INSERT INTO t (name) VALUES (?)", ["alias"])?
  let direct = db.execute("INSERT INTO t (name) VALUES (?)", ["direct"])?
  Ok([matched, missing, inserted, direct, n, text.byte_len()])
}

# `let _ = value` evaluates and drops a value, whether or not it is a Result.
pure case_let_discard(n: Int, text: Str) -> Result[Int] {
  let _ = ()
  let _ = if n > 0 { 1 } else { 2 }
  let _ = bytes.zero(if n < 0 { 0 } else { 2 })?
  let _ = checked(n)
  var total = text.byte_len()
  if n > 3 { let _ = Case.Failed(message: text, code: n); total += 5 }
  let _ = text.split(",")
  if n == 1 { let _ = checked(n)?; total += 200 }
  Ok(total + n)
}

const DEFAULT_LONG: Size = .Long
type Defaulted = {count: Int = 3, label: Str = "f", items: List[Int] = [], flags: Map[Int] = {}, choice: Size = DEFAULT_LONG, note: Str? = null}

pure default_total(options: Defaulted = Defaulted(), extra: List[Int] = [], flags: Map[Int] = {}, note: Str? = null, choice: Size = .Short, base: Int = 1) -> Int {
  options.count + options.label.byte_len() + options.items.len() + options.flags.len() + size_name(options.choice).byte_len() + extra.len() + flags.len() + (note ?? "").byte_len() + size_name(choice).byte_len() + base
}

# Omitted defaults: null, empty list, empty map, a record constructor and enum tags.
pure case_defaults(n: Int, text: Str) -> List[Int] {
  let plain = default_total()
  var flags: Map[Int] = {}
  flags[text] = n
  let explicit = default_total(Defaulted(n, text, [n], flags, .Empty), [n, n + 1], flags, null, .Long, n)
  let mixed = default_total(note: text)
  let custom = default_total(Defaulted(label: "z"), base: n)
  [plain, explicit, mixed, custom]
}

type NamedRow = {name: Str, at: Int}

# Indexing a `Map(Str, T)` yields its value, and a missing key raises the same failure as Int keys.
pure case_str_map_index(n: Int, text: Str) -> List[Int] {
  var values: Map[Int] = {}
  values["a"] = n
  values[text] = text.byte_len()
  values["b"] = n + 1
  var rows: Map[NamedRow] = {}
  rows[text] = NamedRow(text, n)
  let row = rows[text]
  return [values["missing"], row.at] when n == 2 and text == ""
  [values["a"], values[text], values["b"], row.at, row.name.byte_len(), rows[text].at]
}

# Loop targets that bind only the key or only the value of a map.
pure case_partial_targets(n: Int, text: Str) -> List[Int] {
  var out = [n, text.byte_len()]
  for {key: name} in for_text_map { out += [name.byte_len()] }
  for {value: number} in for_second_map { out += [number] }
  for {key: name} in for_second_map { out += [name.byte_len() * 10] }
  for {value: number} in for_text_map { out += [number * 100] }
  out
}

pure call_name(n: Int, text: Str) -> Str {
  if n < 0 { "zz" } else if text == "" { "x" } else { text.byte_slice(0, 1) }
}

pure call_num(n: Int) -> Int { n.word_and(3) }

# Membership whose needle is a call: in a list and in a map, Int and Str.
pure case_membership_calls(n: Int, text: Str) -> List[Int] {
  let parts = text.split(",")
  let numbers = [call_num(n), call_num(n + 1)]
  [if call_name(n, text) in parts { 1 } else { 0 }, if call_name(n + 1, text) not in parts { 1 } else { 0 }, if call_name(n, text) in for_text_map { 1 } else { 0 }, if call_name(n + 1, text) not in for_text_map { 1 } else { 0 }, if call_num(n + 2) in numbers { 1 } else { 0 }]
}

type NestedLeaf = {count: Int, items: List[Int], labels: Map[Int]}
type NestedBranch = {leaf: NestedLeaf, scores: Map[Int], name: Str}

# Stores through nested record fields, and through a list of Int-keyed maps.
pure case_nested_stores(n: Int, text: Str) -> List[Int] {
  var branch = NestedBranch(leaf: NestedLeaf(n, [n], {}), scores: {}, name: text)
  let before = branch
  branch.leaf.count = n + 10
  branch.leaf.items += [n + 1]
  branch.leaf.items[0] += 3
  branch.leaf.items[1] = n + 5
  branch.leaf.labels[text] = n
  branch.scores[text] = n + 2
  branch.name += "!"
  var table: List[Map[Int, Int]] = [{}, {}]
  table[n.word_and(1)][1] = n
  table[0][2] = n + 1
  [before.leaf.count, before.leaf.items.len(), before.leaf.labels.len(), before.scores.len(), branch.leaf.count, branch.leaf.items.len(), branch.leaf.items[0], branch.leaf.items[1], branch.leaf.labels[text], branch.scores[text], branch.name.byte_len(), table[0].get(2) ?? -1, table[1].get(1) ?? table[0].get(1) ?? -2]
}

# `Result[Unit]` functions return `Ok(())`; the unit literal is an empty value block.
pure unit_check(n: Int, text: Str) -> Result[Unit, Case] {
  return Ok(()) when n == 2
  for part in text.split(",") {
    fail .Failed(message: text, code: n) when part == "a"
  }
  Ok(())
}

pure case_unit_returns(n: Int, text: Str) -> Result[Unit, Case] {
  unit_check(n, text)
  let _ = unit_check(n - 2, "a")
  return Ok(()) when n == 1
  unit_check(n + 1, text)
}

# A text match whose arms are Results: the function tail and a `??` fallback propagate its error.
pure size_result(name: Str) -> Result[Size, Case] {
  match name {
    "Empty" => Ok(.Empty)
    "Short" => Ok(.Short)
    else => Err(.Failed(message: name, code: -1))
  }
}

pure case_str_match_result(n: Int, text: Str) -> Result[List[Str]] {
  let first = size_result(if n == 7 or text == "ab" { "Short" } else { "Empty" })?
  let fallback = size_result(text) ?? .Long
  Ok([size_name(first), size_name(fallback)])
}

# Bytes predicates whose needle is not UTF-8, so it cannot be a Str literal.
pure case_bytes_predicates(n: Int, text: Str) -> List[Int] {
  let data = b"ab\xde\xc0"
  let typed = bytes.from_text(text)
  var out = [if data.starts_with(b"\xde") { 1 } else { 0 }, if data.starts_with(b"ab\xde") { 1 } else { 0 }, if data.ends_with(b"\xde\xc0") { 1 } else { 0 }, if data.ends_with(b"ab") { 1 } else { 0 }, if typed.starts_with(b"a") { 1 } else { 0 }, if typed.ends_with(b"b") { 1 } else { 0 }]
  if data.starts_with(b"ab\xde") { out += [7] }
  if data.ends_with(b"\xc0") { out += [8] }
  if typed.starts_with(b"a") { out += [9] }
  if typed.ends_with(b"b") { out += [10] }
  out += [data.len() + n]
  out
}

type FieldLists = {codes: List[Int], flags: List[Bool], rows: List[Str]}

# `record.field[index] = value` changes an owned record's lists in place and copies those a snapshot shares.
pure case_field_list_store(n: Int, text: Str) -> Result[Int] {
  let count = if n < 0 { 0 } else if n > 40 { 40 } else { n }
  let bias = count % 5
  let row_text = text + "!"
  var codes = []
  var flags = []
  var rows = []
  var i = 0
  while i < count {
    codes += [i + bias]
    flags += [i % 2 == 0]
    rows += [text]
    i += 1
  }
  var state = FieldLists(codes:, flags:, rows:)
  var tick = 0
  while tick < 3 {
    var j = 0
    while j < count {
      state.codes[j] = j + tick
      state.flags[j] = tick % 2 == 0
      state.rows[j] = row_text
      j += 1
    }
    tick += 1
  }
  let before = state
  if count > 0 {
    state.codes[0] = 77
    state.flags[0] = !before.flags[0]
    state.rows[0] = "changed"
  }
  var total = 0
  var k = 0
  while k < count {
    total += state.codes[k]
    if state.flags[k] { total += 3 }
    total += state.rows[k].byte_len()
    if before.codes[k] == 77 { total += 1000 }
    if before.flags[k] != state.flags[k] { total += 100 }
    if before.rows[k] != state.rows[k] { total += 10 }
    k += 1
  }
  Ok(total)
}

# `slot = bytes.with_bytes(slot, offset, patch) ?? slot` changes a sole value in place and copies one another binding shares.
pure case_bytes_patch_handover(n: Int, text: Str) -> Result[Str] {
  let count = if n < 0 { 0 } else if n > 60 { 60 } else { n }
  let base = bytes.from_text(text)
  var out = base
  let patch = b"XY"
  var i = 0
  while i < count {
    out = bytes.with_bytes(out, i % 7, patch) ?? out
    i += 1
  }
  let missed = bytes.with_bytes(out, 100000, patch) ?? out
  let alias = out
  out = bytes.with_bytes(out, 0, b"Z") ?? out
  var view = base[..2]
  view = bytes.with_bytes(view, 1, b"Q") ?? view
  out = bytes.with_bytes(out, 1, out[..1]) ?? out
  let other = bytes.with_bytes(base, 100000, patch) ?? b"none"
  Ok(base.hex() + "|" + out.hex() + "|" + missed.hex() + "|" + alias.hex() + "|" + view.hex() + "|" + other.hex())
}

# List literals with runtime splices keep value semantics while sharing held lists.
pure case_list_build(n: Int, text: Str) -> List[Int] {
  let base = [n, text.byte_len()]
  let tail = [n + 1, 4]
  let built = [@base, 9, @tail, n]
  let words = [@text.split(","), "end"]
  [@built, words.len()]
}

pure case_list_build_shared(n: Int, text: Str) -> List[Str] {
  var source = [text, f"{n}"]
  let built = [@source, "b"]
  source += ["c"]
  [@built, @source]
}

pure case_list_build_alias(n: Int, text: Str) -> List[Int] {
  var source = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]
  let built = [@source, n]
  source[0] = 99
  source += [100]
  [built[0], built.len(), source[0], source.len(), built[20], text.byte_len()]
}

# A Path parameter and path format strings.
pure path_join_case(prefix: Path, name: Str) -> Str {
  let direct = fp"{prefix}/{name}.sock"
  let nested = fp"{direct}/run"
  let shown = direct.display()
  let shown_prefix = prefix.display()
  f"{shown}|{nested.name()}|{shown_prefix}"
}

pure case_path_format(n: Int, text: Str) -> Str {
  let absolute = p"/var/run"
  let relative = p"logs"
  let combined = fp"{absolute}/{n}/{text}"
  let shown = combined.display()
  f"{path_join_case(absolute, text)};{path_join_case(relative, text)};{shown};{combined.name()}"
}

# A generic Error parameter, its pattern matching and its message field.
pure error_param_label(problem: Error) -> Str {
  match problem {
    Case.Failed { message, code } => f"{code}:{message}"
    OtherCase.Boom => "boom"
    else => problem.message
  }
}

pure error_param_message(problem: Error) -> Str {
  problem.message
}

pure case_error_param(n: Int, text: Str) -> Str {
  let failure = Case.Failed(message: text, code: n)
  let other = OtherCase.Boom(text)
  f"{error_param_label(failure)}|{error_param_label(other)}|{error_param_message(failure)}|{other.message}"
}

# print and eprint write their values separated by spaces.
proc case_print(n: Int, text: Str) [] -> Int {
  print f"n={n} text={text}"
  if n == 7 { eprint "seven" }
  n + text.byte_len()
}

# exit aborts the script with a status from 0 to 255.
proc case_abort(n: Int, text: Str) [process] -> Int {
  if n >= 0 {
    if n == 7 { exit 256 }
    n + text.byte_len()
  } else {
    exit 2
  }
}

# Block-scoped defers run last-in first-out on normal and early exits.
proc case_defer(n: Int, text: Str) [] -> Result[List[Int]] {
  var marks = []
  if n > -100 {
    defer { marks += [n] }
    let inside = text.byte_len()
    defer { marks += [inside] }
    if inside < 2 {
      marks += [10]
    } else {
      marks += [20]
    }
  }
  Ok(marks)
}

proc case_defer_loop(n: Int, text: Str) [] -> Result[List[Int]] {
  var marks = []
  var i = 0
  while i < 3 {
    defer { marks += [i] }
    i += 1
    break when i > n or text == "stop"
    marks += [100 + i]
  }
  Ok(marks)
}

pure defer_fallible(n: Int, text: Str) -> Result[Int] {
  return Err(Case.Failed(message: text, code: n)) when n < 0
  Ok(n + text.byte_len())
}

# try captures a propagated error; its block defers run on both exits.
proc case_defer_flow(n: Int, text: Str) [error] -> Result[List[Int]] {
  var marks = []
  let captured = try {
    defer { marks += [1] }
    errdefer { marks += [4] }
    let value = defer_fallible(n, text)?
    defer { marks += [2] }
    marks += [3]
    value
  }
  if let Ok(value) = captured { Ok([@marks, value]) } else { Ok(marks) }
}

proc case_try(n: Int, text: Str) [error] -> Result[List[Int]] {
  let one = try { defer_fallible(n, text)? + 1 }
  let two = try { defer_fallible(n - 2, text)? }
  if let Ok(value) = one { Ok([value, two ?? -1]) } else { Ok([-1, 2]) }
}

# A failing deferred action becomes the Result's Err when the body succeeded.
pure defer_action_fails(k: Int, text: Str) -> Result[Unit] {
  return Err(Case.Failed(message: text, code: k)) when k < 0
  Ok(())
}

proc case_defer_failure(n: Int, text: Str) [error] -> Result[Int] {
  defer defer_action_fails(n, text)
  return Err(Case.Failed(message: "body", code: n)) when n == 7
  Ok(text.byte_len())
}

proc case_defer_block_failure(n: Int, text: Str) [error] -> Result[Int] {
  defer { defer_action_fails(n, text) }
  Ok(text.byte_len())
}

proc case_defer_return(n: Int, text: Str) [process] -> Result[Int] {
  defer { exit 4 when n == 0 }
  return Ok(text.byte_len()) when n == 0
  Ok(n)
}

type DeferBox = {items: List[Int], label: Str}

proc defer_box_copy(box: DeferBox, n: Int) [] -> Result[Int] {
  var own = box
  defer { own.items += [n] }
  own.items += [100]
  Ok(own.items.len() + own.label.byte_len())
}

proc case_defer_taken(n: Int, text: Str) [] -> Result[Int] {
  let box = DeferBox([n], text)
  defer_box_copy(box, text.byte_len())
}

# Pure module calls: bytes.unpack_be/le, crypto helpers, json.encode, hash, Path.parse_bytes and linux.net_constants.
pure case_module_unpack(n: Int, text: Str) -> Result[List[Int], Error] {
  let data = bytes.from_text(text)
  let width = if n < 1 { 2 } else if n > 8 { 8 } else { n }
  let offset = if n < 0 { 0 } else if n > 3 { 3 } else { n }
  let big = bytes.unpack_be(data, width, offset)?
  let little = bytes.unpack_le(data, 2, offset)?
  let defaulted = bytes.unpack_be(data, 2)?
  Ok([big, little, defaulted, width, offset, data.len()])
}

pure case_module_crypto(n: Int, text: Str) -> List[Bool] {
  let seed = b"0123456789abcdef0123456789abcdef"
  let message = bytes.from_text(text)
  let public = crypto.ed25519_public(seed) ?? b""
  let signature = crypto.ed25519_sign(seed, message) ?? b""
  let verified = crypto.ed25519_verify(message, public, signature) ?? false
  let tampered = crypto.ed25519_verify(bytes.concat([message, b"!"]), public, signature) ?? false
  let invalid = crypto.ed25519_verify(message, b"short", signature) ?? false
  let xpublic = crypto.x25519_public(seed) ?? b""
  let key = bytes.from_ints([11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11]) ?? b""
  let tag = bytes.from_ints([176, 52, 76, 97, 216, 219, 56, 83, 92, 168, 175, 206, 175, 11, 241, 43, 136, 29, 194, 0, 201, 131, 61, 167, 38, 233, 55, 108, 46, 50, 207, 247]) ?? b""
  let hmac_ok = crypto.hmac_sha256_verify(key, b"Hi There", tag) ?? false
  let hmac_bad = crypto.hmac_sha256_verify(key, b"Hi There!", tag) ?? false
  [verified, tampered, invalid, xpublic.len() == 32, hmac_ok, hmac_bad, n < 0]
}

pure case_module_hmac(n: Int, text: Str) -> Result[List[Bool], Error] {
  let key = bytes.from_ints([11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11])?
  let digest = crypto.hmac_sha256(key, bytes.from_text(text))?
  let _ = digest
  let tag = bytes.from_ints([176, 52, 76, 97, 216, 219, 56, 83, 92, 168, 175, 206, 175, 11, 241, 43, 136, 29, 194, 0, 201, 131, 61, 167, 38, 233, 55, 108, 46, 50, 207, 247])?
  let hmac_ok = crypto.hmac_sha256_verify(key, b"Hi There", tag)?
  let hmac_bad = crypto.hmac_sha256_verify(key, bytes.from_text(text), tag)?
  Ok([hmac_ok, hmac_bad, text == "Hi There", n < 0])
}

pure case_module_json(n: Int, text: Str) -> Result[List[Str], Error] {
  let value = {count: n, text: text, empty: text == "", flags: [n > 0, n < 3]}
  let plain = json.encode(value)?
  let pretty = json.encode(value, pretty: true)?
  let ascii = json.encode(value, pretty: true, ensure_ascii: true)?
  let spaced = json.encode(value, spaced: true)?
  let ordered = json.encode(value, field_order: ["text", "count"])?
  Ok([plain, pretty, ascii, spaced, ordered])
}

pure case_module_hash(n: Int, text: Str) -> List[Int] {
  let data = bytes.from_text(text)
  let _ = hash.sha256(data)
  let crc = hash.crc32(data)
  [crc, data.len(), n]
}

pure case_module_net_constants(n: Int, text: Str) -> List[Int] {
  let constants = linux.net_constants()
  [constants.AF_INET, constants.AF_INET6, constants.SOCK_STREAM, constants.SOCK_DGRAM,
   constants.SOL_SOCKET, constants.SO_RCVTIMEO, constants.NETLINK_ROUTE, constants.NETLINK_NETFILTER,
   if n < 0 { 0 } else { n }, text.byte_len()]
}

pure case_module_path(n: Int, text: Str) -> Result[List[Int], Error] {
  let raw = bytes.from_text(text)
  var out = []
  match Path.parse_bytes(raw) {
    Ok(path) => { out += [1, path.display().byte_len()] }
    Err(error) => { out += [0, error.message.byte_len()] }
  }
  let nul = bytes.from_ints([97, 0, 98])?
  if let Ok(path) = Path.parse_bytes(nul) {
    out += [2, path.display().byte_len()]
  } else {
    out += [3]
  }
  let empty = b"" as Path
  out += [empty.display().byte_len(), if n < 0 { 0 } else { n }]
  Ok(out)
}

# Effectful module calls are admitted in hybrid translation when the caller's effect contract allows them.
proc case_hybrid_module_time(n: Int, text: Str) [time, error] -> Result[List[Int], Error] {
  let zero = n - n
  time.sleep(time.millis(zero))
  Ok([n, text.byte_len()])
}

proc case_hybrid_module_path_kind(n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let cwd = fs.cwd()?
  let kind = cwd.kind() ?? "none"
  Ok([if kind == "dir" { 1 } else { 0 }, n, text.byte_len()])
}

proc case_hybrid_module_io(n: Int, text: Str) [io, error] -> Result[List[Int], Error] {
  io.flush_stdout()
  Ok([n, text.byte_len()])
}

proc case_hybrid_module_process(n: Int, text: Str) [process, error] -> Result[List[Int], Error] {
  let pid = process.current_pid()?
  Ok([if pid > 0 { 1 } else { 0 }, n, text.byte_len()])
}

# Recursive functions compile with direct compiled calls; deep recursion falls back to the
# interpreted implementation once compiled frames have used their stack budget.
pure recursive_countdown(k: Int) -> Int {
  if k < 1 { 0 } else { recursive_countdown(k - 1) + 1 }
}

# A default that is not a constant is passed as an omitted argument and evaluated by the
# callee in its own frame.
type Options = {count: Int}

pure default_options() -> Options {
  Options(3)
}

pure defaulted_options(n: Int, options: Options = default_options()) -> Int {
  n + options.count
}

pure case_computed_default(n: Int, text: Str) -> Int {
  defaulted_options(n) + defaulted_options(n, Options(text.byte_len()))
}

pure defaulted_lines_row() -> NamedRow {
  NamedRow("kept", 2)
}

pure hybrid_lines_with_default(text: Str, row: NamedRow = defaulted_lines_row()) -> Int {
  text.lines().len() + row.at
}

pure case_hybrid_computed_default(n: Int, text: Str) -> Int {
  hybrid_lines_with_default(text) + n
}

pure case_recursive_countdown(n: Int, text: Str) -> Int {
  let k = if n > 17 { 17 } else if n < 1 { 0 } else { n }
  recursive_countdown(k) + text.byte_len()
}

pure recursive_even(k: Int) -> Bool {
  if k < 1 { true } else { recursive_odd(k - 1) }
}

pure recursive_odd(k: Int) -> Bool {
  if k < 1 { false } else { recursive_even(k - 1) }
}

pure case_recursive_mutual(n: Int, text: Str) -> Int {
  let k = if n > 17 { 17 } else if n < 1 { 0 } else { n }
  if recursive_even(k) { k + text.byte_len() } else { k - text.byte_len() }
}

pure case_recursive_deep(n: Int, text: Str) -> Int {
  let depth = if n < 0 { 3 } else if n == 0 { 0 } else { 12000 }
  recursive_countdown(depth) + text.byte_len()
}

# Pattern conditions over enum variants and record destructuring in a let compile directly.
pure case_pattern_if(n: Int, text: Str) -> Int {
  let frame: Frame = if n < 0 { .Idle } else if n < 2 { .Payload(n) } else { .Note(n, text) }
  var total = 0
  if let .Payload(value) = frame { total += value } else { total += 5 }
  if let .Note(amount, label) = frame { total += amount + label.byte_len() } else { total += 20 }
  if let .Idle = frame { total += 40 }
  total
}

pure push_item(items: List[Int], value: Int) -> List[Int] {
  items.push(value)
}

pure push_word(words: List[Str], value: Str) -> List[Str] {
  words.push(value)
}

pure extend_items(items: List[Int], more: List[Int]) -> List[Int] {
  items.extend(more)
}

pure case_list_push(n: Int, text: Str) -> Int {
  var items = push_item([], n)
  items = push_item(items, text.byte_len())
  var words = push_word([], text)
  let grown = extend_items(items, [7, 8])
  grown.len() + words.len() + (grown.get(0) ?? 0)
}

pure case_list_pattern(n: Int, text: Str) -> Int {
  let items = [n, text.byte_len()]
  var total = 0
  if let [first, second] = items { total += first + second } else { total += 100 }
  let size: Size = if n < 0 { .Empty } else if n < 2 { .Short } else { .Long }
  let small: List[Size] = [.Empty, .Short]
  if size in small { total += 3 } else { total += 4 }
  total + items.len()
}

pure increment_map(source: Map[Int]) -> Map[Int] {
  {key: value + 1 for {key, value} in source}
}

pure case_map_comp(n: Int, text: Str) -> Int {
  var source: Map[Int] = {}
  source["a"] = 1
  source["b"] = n
  let derived = increment_map(source)
  var total = 0
  for {key: name, value} in derived {
    total += value + name.byte_len() + text.byte_len()
  }
  total + (derived.get("a") ?? -1)
}

type Destructured = {start: Int, name: Str, nested: NamedRow}

pure case_record_let(n: Int, text: Str) -> Int {
  let row = Destructured(n, text, NamedRow(text, n + 1))
  let {start: begin, nested: {at, ..}, ..} = row
  let {name, ..} = row
  begin + at + name.byte_len()
}

# Float values: literals, parameters, results, arithmetic, comparisons, methods and records.
type Weighted = {name: Str, weight: Float}

type FloatRow = {name: Str, weight: Float, bias: Float?}

pure float_weighted(text: Str) -> Weighted {
  Weighted(text, 1.5)
}

pure weighted_name(row: Weighted) -> Str {
  row.name
}

pure case_hybrid_float_record(_: Int, text: Str) -> Weighted {
  let row = float_weighted(text)
  let name = weighted_name(row)
  Weighted(name, row.weight)
}

pure float_scaled(value: Float, by: Float) -> Float {
  value * by + 0.25
}

pure float_math(a: Float) -> Float {
  (a.abs() + a.sqrt()).pow(2.0) / 3.0
}

pure float_compare(a: Float, b: Float) -> Bool {
  a < b or (a <= b * 2.0 and a != b)
}

pure float_pair(values: List[Float]) -> List[Float] {
  [values[0] * 2.0, values[1] - 0.5]
}

pure float_row_total(row: FloatRow) -> Float {
  row.weight + (row.bias ?? 0.25)
}

pure float_round(a: Float) -> Result[Int, Error] {
  a.round()
}

pure float_pack(a: Float) -> Result[Bytes, Error] {
  bytes.pack_float(a, "binary64", "little")
}

pure float_unpack(data: Bytes) -> Result[Float, Error] {
  bytes.unpack_float(data, 0, "binary64", "little")
}

pure case_float(n: Int, _: Str) -> Float {
  let base = n.float() + 0.5
  let scaled = float_scaled(base, 2.0)
  let row = FloatRow(name: "f", weight: scaled, bias: if n > 0 { base } else { null })
  let pair = float_pair([row.weight, float_math(base.abs() + 1.0)])
  let total = float_row_total(FloatRow(name: "g", weight: pair[0], bias: pair[1]))
  if float_compare(base, total) { total } else { total * -1.0 }
}

pure case_float_round(n: Int, text: Str) -> Int {
  let value = n.float() * 0.5 + 1.25
  (float_round(value) ?? -99) + text.byte_len()
}

pure case_float_bytes(n: Int, text: Str) -> Bytes {
  let packed = float_pack(n.float() * 0.5 - 1.5) ?? b"none"
  let unpacked = float_unpack(packed) ?? -1.0
  bytes.pack_float(unpacked + text.byte_len().float(), "binary64", "big") ?? b"fail"
}

# A refused callee (`lines`) crosses a hybrid boundary with a Float parameter and result.
pure hybrid_float_scale(value: Float, text: Str) -> Result[Float, Error] {
  let lines = text.lines().len()
  Ok(value * lines.float() + 0.5)
}

pure case_hybrid_float_boundary(n: Int, text: Str) -> Result[Float, Error] {
  let scaled = hybrid_float_scale(n.float() + 0.5, text) ?? -2.5
  Ok(scaled + 1.25)
}

test test_module_calls {
  let unpacked = case_module_unpack(0, "ab") ?? [-1]
  assert unpacked == [24930, 25185, 24930, 2, 0, 2]
  let crypto_bits = case_module_crypto(0, "")
  assert crypto_bits[0] and !crypto_bits[1] and !crypto_bits[2] and crypto_bits[3] and crypto_bits[4] and !crypto_bits[5]
  let hmac = case_module_hmac(0, "Hi There") ?? [false]
  assert hmac[0] and !hmac[1] and hmac[2]
  let encoded = case_module_json(0, "ab") ?? []
  assert encoded.len() == 5 and !encoded[0].is_empty()
  assert case_module_hash(0, "ab").len() == 3
  let constants = case_module_net_constants(0, "ab")
  assert constants[0] == 2 and constants[1] == 10 and constants[4] == 1 and constants[7] == 12
  let paths = case_module_path(0, "ab") ?? [-1]
  assert paths == [1, 2, 3, 0, 0]
  assert case_hybrid_module_time(0, "ab")? == [0, 2]
  let kind = case_hybrid_module_path_kind(1, "ab")?
  assert kind.len() == 3 and kind[1] == 1 and kind[2] == 2
  assert case_hybrid_module_io(2, "ab")? == [2, 2]
  let process_values = case_hybrid_module_process(3, "ab")?
  assert process_values.len() == 3 and process_values[0] == 1 and process_values[1] == 3 and process_values[2] == 2
}

test test_generic_constructs {
  assert case_list_build(2, "ab") == [2, 2, 9, 3, 4, 2, 2]
  assert case_list_build_shared(2, "ab") == ["ab", "2", "b", "ab", "2", "c"]
  assert case_list_build_alias(2, "ab") == [1, 21, 99, 21, 2, 2]
  assert case_path_format(2, "ab").starts_with("/var/run/ab.sock|")
  assert case_error_param(2, "ab").starts_with("2:ab|boom|")
  assert case_print(1, "a") == 2
  assert case_abort(3, "a") == 4
  assert case_defer(1, "a")? == [10, 1, 1]
  assert case_defer_taken(2, "a")? == 4
  assert case_defer_loop(1, "ab")? == [101, 1, 2]
  assert case_defer_flow(3, "ab")? == [3, 2, 1, 5]
  assert case_defer_flow(-1, "ab")? == [4, 1]
  assert case_try(3, "ab")? == [6, 3]
  assert case_try(-1, "ab")? == [-1, 2]
  assert case_defer_failure(-1, "ab") == Err(Case.Failed(message: "ab", code: -1))
  assert case_defer_block_failure(-1, "ab") == Err(Case.Failed(message: "ab", code: -1))
  assert case_defer_block_failure(1, "ab")? == 2
  assert case_defer_return(1, "ab")? == 2
}

test test_recursive_and_float_cases {
  assert case_recursive_countdown(3, "ab") == 5
  assert case_recursive_countdown(-2, "") == 0
  assert case_recursive_countdown(20, "abcd") == 21
  assert case_recursive_mutual(3, "ab") == 5
  assert case_recursive_mutual(2, "ab") == 0
  assert case_recursive_deep(1, "ab") == 12002
  assert weighted_name(float_weighted("ab")) == "ab"
  let row = case_hybrid_float_record(1, "ab")
  assert row.name == "ab" and row.weight == 1.5
  let value = case_float(2, "ab")
  assert value > 19.615 and value < 19.616
  let near_zero = case_float(-3, "ab")
  assert near_zero > -0.385 and near_zero < -0.384
  assert case_float_round(2, "ab") == 4
  assert case_float_round(-1, "ab") == 3
  assert case_float_bytes(1, "a") == (bytes.pack_float(0.0, "binary64", "big") ?? b"")
  assert case_hybrid_float_boundary(2, "a\nb")? == 6.75
  assert case_pattern_if(1, "ab") == 1 + 20
  assert case_pattern_if(3, "ab") == 5 + 3 + 2
  assert case_pattern_if(-1, "") == 5 + 20 + 40
  assert case_record_let(2, "ab") == 2 + 3 + 2
  assert case_list_push(2, "ab") == 4 + 1 + 2
  assert case_list_pattern(1, "ab") == 1 + 2 + 3 + 2
  assert case_list_pattern(3, "ab") == 3 + 2 + 4 + 2
  assert case_list_pattern(-1, "") == -1 + 0 + 3 + 2
  assert case_map_comp(2, "ab") == 2 + 2 + 1 + 3 + 2 + 1 + 2
  assert case_computed_default(2, "ab") == 2 + 3 + 2 + 2
  assert case_hybrid_computed_default(2, "a\nb") == 2 + 2 + 2
}

test test_hybrid_cases_keep_their_results {
  assert case_hybrid_recursive(3, "ab") == 5
  assert case_hybrid_recursive(-2, "") == 0
  assert case_hybrid_recursive(20, "abcd") == 21
  assert case_hybrid_construct(3, "abc") == 13
  assert case_hybrid_construct(1, "a\nb") == 21
  assert case_hybrid_transitive(2, "a\nb") == 8
  assert case_hybrid_result(3, "abc")? == 8
  assert case_hybrid_result(-1, "abc") == Err(Case.Failed(message: "kept", code: -1))
  assert case_hybrid_result(3, "") == Err(Case.Failed(message: "kept", code: 3))
  assert case_hybrid_propagate(3, "abc")? == 5
  assert case_hybrid_propagate(-1, "abc") == Err(Case.Failed(message: "hybrid", code: -1))
  assert case_hybrid_nested(3, "abc")? == 5
  assert case_hybrid_nested(-1, "abc") == Err(Case.Failed(message: "hybrid", code: -1))
  assert case_hybrid_handled(3, "abc")? == 6
  assert case_hybrid_handled(-1, "abc") == Err(Case.Failed(message: "later", code: 12))
  assert case_hybrid_defer(3, "abc")? == 5
  assert case_hybrid_defer(-1, "abc") == Err(Case.Failed(message: "deferred", code: -1))
  assert case_hybrid_defer(7, "abc") == Err(Case.Failed(message: "body", code: 7))
}

test test_cases_keep_their_results {
  let result = case_copies(0, "abc")?
  assert result.before == [0, 1, 2]
  assert result.after == [100, 200, 2, 200]
  assert (result.kept.get(1) ?? 0) == 1
  assert (result.counts.get(1) ?? 0) == 2
  assert case_kept_result(1, "ab")? == 2
  assert case_result_items(1, "")? == 42
  assert case_result_choice(1, "")? == 101
  assert (case_result_record(1, "").first ?? 9) == 9
  assert case_unsigned_let(3, "a") == 2
  assert case_unsigned_assign(3, "") == 2
  assert case_parts(2, "a,b") == 7
  assert case_call_order(2, "abc")? == 4
  assert case_written_list(1, "a") == [9, 2, 2, 3]
  assert case_kept_items(0, "a,b") == ["a", "b", "a,b"]
  assert case_guard(1, "a,b") == "b"
  assert case_find(9, "ab") == 2
  assert case_edges(0, "ab") == 3
  assert case_edges(1, "ba") == 1
  assert case_path_returned(3, "abc")? == 6
  assert case_path_kept(2, "ab")? == 6
  assert case_path_stated(3, "abc")? == 3
  assert case_path_handled(3, "ab")? == 5
  assert case_path_unpropagated(2, "")? == 2
  assert case_spin(2, "") == 2
  assert case_variants(1, "ab") == "shortsamelong"
  assert case_variants(1, "abcd") == "long!other"
  assert [state.start for state in case_record_stores(5, "ab")?] == [1, 5, 10, 11]
  let handed = case_record_handed(4, "a")
  assert [state.name for state in handed] == ["a", "24a22", "3324a22moved1moved2", "4a9"]
  assert [state.seen.len() for state in handed] == [1, 3, 7, 2]
  assert case_bytes(1, "ab") == [98, -2, 1, 2, 3, 97, 0]
  assert case_byte_overflow(0, "") == 0
  assert case_division(3, "a,b,,é") == 12
  assert case_regex(0, "ab")
  assert case_numbers(2, "40") == 42
  assert case_optional_binding(1, "ab") == "second."
  assert case_optional_binding(1, "x") == "x."
  assert case_optional_binding(1, "") == "none"
  assert case_from_end(2, "a,b,c") == "ca"
  assert case_decode(1, "ab") == "ab"
  assert case_decode_error(3, "\"x\"")? == "x"
  assert case_ranges(2, "aébcde") == [1, 2, 20, 10, 0, 100, 102, 103]
  assert case_range_ends(2, "ab") == 13
  assert case_map_index(2, "a,éb") == 8
  assert case_join(2, "a,b") == "a+bab2a,ba,b"
  assert [token.at.len() for token in case_constant_records(5, "ab")] == [2, 3, 0, 2]
  assert case_method_results(1, "banana")? == [1, 0, 1, 2, -1, -1, -2, 20, 30, 30, 20, 1, -4, 1, -5, 6, 1, 3, 12, 9]
  assert case_method_results(5, "aa")? == [1, 0, 1, 2, -1, -1, -2, -1, 30, 20, 1, -4, 5, -5, 6, -6, -6, 12, 4]
}

test test_new_translator_leaves {
  assert case_let_discard(1, "ab") == Err(Case.Failed(message: "low", code: 1))
  assert case_let_discard(3, "ab")? == 5
  assert default_total() == 14
  assert case_defaults(2, "ab")[0] == 14
  assert case_str_map_index(5, "ab")[4] == 2
  assert case_partial_targets(1, "a").len() == 12
  assert case_membership_calls(1, "a,b")[2] == 1
  assert case_nested_stores(4, "ab")[0] == 4 and case_nested_stores(4, "ab")[4] == 14
  assert case_unit_returns(2, "b") == Ok(())
  assert case_unit_returns(1, "b")? == ()
  assert case_str_match_result(0, "ab")? == ["short", "long"]
  assert case_str_match_result(0, "Short")? == ["empty", "short"]
  assert case_bytes_predicates(1, "ab") == [0, 1, 1, 0, 1, 1, 7, 8, 9, 10, 5]
  assert case_field_list_store(7, "ab")? == 263
  assert case_field_list_store(0, "")? == 0
  assert case_bytes_patch_handover(1, "ab")? == "6162|5a5a|5859|5859|6151|6e6f6e65"
  assert case_bytes_patch_handover(0, "")? == "|||||6e6f6e65"
}

test test_record_semantic_controls {
  assert record_argument_snapshot(2, "abc") == 3
  let ordered = case_record_field_order(2, "abc")
  assert ordered.left == 7 and ordered.right == 3
  let boxed = case_record_direct_list(2, "abc")?
  assert boxed.len() == 2 and boxed[0].left == 4 and boxed[0].right == 3 and !boxed[0].flag and boxed[0].word == "abc"
  assert boxed[1].left == 2 and boxed[1].right == 1 and boxed[1].flag
  let both = case_record_mixed_consumer(2, "abc")?
  assert both.first == 4 and both.rows[0] == boxed[1] and both.rows[1] == boxed[0]
  let narrowed = case_record_width(1, "kept")
  assert narrowed.left == 1 and "extra" in narrowed
}

test test_long_list_emission_semantic_controls {
  for position in range(5) {
    assert case_long_list(position - 1, "x") == Err(Case.Failed(message: "long list item", code: position))
  }
  let rows = case_long_list(7, "x")?
  assert [row.left for row in rows] == [1, 2, 3, 4, 5]
  assert [row.right for row in rows] == [0, 1, 2, 3, 4]
  assert [row.word for row in rows] == ["x", "x", "x", "x", "x"]
  assert [row.flag for row in rows] == [true, false, false, false, false]
  assert case_long_nested(9, "abc") == [[9, 0, 1, 2, 3], [1, 9, 2, 3, 4], [2, 3, 9, 4, 5],
                                      [3, 4, 5, 9, 6], [0, 1, 2]]
  let snapshots = case_long_record_snapshots(4, "a")
  assert [row.start for row in snapshots] == [4, 2, 3, 9, 10, 11]
  assert [row.seen.len() for row in snapshots] == [1, 2, 3, 2, 3, 4]
  assert [row.name for row in snapshots] == ["a", "4a2", "24a23", "4a9", "24a210", "324a2311"]
  assert case_list_shapes(8, "ab") == [[], [8, 2, 0, 1], [1, 2, 3, 4, 5, 6]]
  assert case_long_checks_defaults(1, "ab")? == ["2default", "1default", "1ab", "first", "text", "ab"]
  assert case_word_ops(-3, "") == 11
  assert case_word_ops(0, "abc") == 9223372036854775795
  assert case_word_ops(1, "ab") == -1
  assert case_word_ops(2, "ab") == 11
  assert case_word_ops(7, "a,b,,\u{e9}") == 20
  assert case_word_shift_count(0, "ab") == 0
  assert case_word_shift_count(1, "ab") == 12
  assert case_word_shift_count(3, "") == 72
  assert case_word_shift_count(7, "ab") == 86
  assert case_bytes_reads(0, "ab") == [36, 97, -2, -3, 1684234849, 1633837924, 7595434461045744482, 7089620625083820137, 25699, -9, -10, 1717920867, 25444, 1, 2]
  assert case_bytes_reads(40, "ab") == [36, -1, -2, -3, -4, -5, 7595434461045744482, 7089620625083820137, 25699, -9, -10, -11, 25444, 1, 2]
  assert case_bytes_sum(3, "ab") == 628 and case_bytes_sum(100, "a,b,,é") == 56560
  assert case_bytes_pack(1, "ab")? == [8, 4, 8, 4, 1, 0, 0, 1, 1, 1]
  assert case_bytes_pack(1, "")? == [8, 4, 8, 4, 1, 0, 0, 0, 1, 1]
  assert case_bytes_pack_errors(0, "") == [4, 4, 0, -2, 3, 111]
  assert case_bytes_pack_errors(-5, "ab") == [4, 8, 102, 107, 3, 111]
  assert case_error_raised(2, "x") == Err(Case.Failed(message: "x", code: 3))
  assert case_error_branch(-4, "y") == Err(Case.Failed(message: "y", code: -4))
  assert case_error_branch(4, "y")? == 8
  assert case_error_fallback(0, "z") == -16
  assert error_make(5, "w") == Case.Failed(message: "w", code: 5)
  assert case_discard_comp(3, "ab") == [[3, 3, 3, 3, 3, 3], [2 for _ in bytes_digits], [1, 3, 5, 7, 9], [5, 6, 7]]
  assert case_bytes_module(3, "ab")? == [2, 5, 5, 4, 5, 4, 97, 90, 90, 3]
  assert case_bytes_module_errors(1, "ab") == [1, 1, 1, 0]
  assert case_bytes_module_errors(-1, "ab") == [1, 1, 1, 0]
  assert case_bytes_module_errors(2, "ab") == [0, 1, 1, 0]
  assert case_for_enumerate(1, "a") == [1, 1, 3, 7, 13, 2, 3]
  assert case_for_enumerate(0, "abc") == [0, 3, 4, 7, 12, 2, 3]
  assert case_for_enumerate_break(3, "ab") == 29
  assert case_for_enumerate_break(0, "") == 15
  assert case_for_map(2, "q") == [2, 1, 103, 104, 105, 9001, 7002, 1, 1, 1, 9, 7]
  assert case_for_map(0, "qq") == [0, 2, 101, 102, 103, 9001, 7002, 1, 1, 1, 9, 7]
  assert case_const_tags(1, "ab") == ["short", "short", "same"]
  assert case_const_tags(0, "abc") == ["short", "long", "diff"]
  assert case_const_tags(0, "ab") == ["short", "empty", "diff"]
  assert case_const_tags(-1, "a") == ["short", "long", "diff"]
  assert case_bytes_computed(3, "ab")? == [4, 4, 3, 4, 4, 2, 3, 1]
  assert case_bytes_computed(-1, "ab")? == [4, 3, 2, 3, 0, 1, 255, 0]
  assert case_variant_fields(3, "ab") == [true, false, false, true, true, false]
  assert case_variant_call(3, "ab") == [1, 1, 1]
  assert case_bytes_slice(2, "héllo") == [5, 0, 4, 34, 2, 2, 99, 100]
  assert case_bytes_slice(-3, "") == [0, 0, 4, 36, 2, 2, 97, 98]
  assert case_result_patterns(7, "42")? == [42, 2, -8, 2, 88]
  assert case_result_patterns(-2, "x")? == [-1, 2, -8, -9, 88]
  assert case_result_propagate(7, "xy")? == [2, 2]
  assert (case_result_propagate(300, "xy") ?? [-1])[0] == -1
  assert case_result_statements(7, "42") == [2, 7, 84, 307]
  assert case_result_statements(0, "x") == [2, 0, -2, 100]
  assert case_result_statements(1, "x") == [2, 1, -2, 200]
  assert [row.start for row in case_record_spread(3, "ab")] == [1, 3, 3, 5]
  assert [row.name for row in case_record_spread(3, "ab")] == ["ab", "ab", "ab!", "ab"]
  assert case_record_spread(3, "ab")[2].seen == [3]
  assert [row.text for row in case_const_spread(7, "z")] == ["z", "z"]
  assert case_const_spread(7, "z")[0].next == null
  assert case_const_spread(7, "z")[1].next == 7
  assert case_list_slice(1, "héllo") == [28, 2, 2, 2, 5, 2, 2, 2, 28, 2]
  assert case_list_slice(-5, "x") == [2, 2, 2, 2, 0, 2, 2, 2, 2, 25]
  assert case_bytes_loop_slice(2, "x") == [3048642, 2, 603, 34407]
  assert case_bytes_loop_slice(6, "y") == [0, 2, 201, 34407]
  assert case_str_map(1, "ab") == [1, 0, 1, 1, 1, 2, 2, 2, 0, 1]
  assert case_str_map(4, "xy") == [1, 0, 1, 1, 4, 5, 2, 2, 0, 1]
  assert case_method_call_args(1, "ab")? == [20, -1, 6, -3, 1, 0, 12, 2, -4]
  assert case_method_call_args(0, "ab")? == [10, -1, -2, 0, 1, 0, 12, 2, -4]
  assert case_compound_stores(1, "ab") == [-1, 6, 4, 3, 2, 3, 1, 9, 2]
  assert case_compound_stores(2, "abcde") == [-1, 5, 7, 3, 3, 2, 9, 13, 5]
  assert case_str_methods(2, "a b")? == [3, 3, 3, 3, 4, 3, 3, 1, 0, 3, 1, 99, 100, 1, -1, 42, 4, 2, 2, 2]
  assert case_str_methods(0, "zz")? == [2, 2, 2, 2, 3, 3, 3, 1, 0, 3, 1, 99, 100, 1, -1, 42, 0, 0, 0, 0]
  assert case_utf8_nullmatch(1, "héllo")? == [6, 5, -2, 4, 7, 10, 20]
  assert case_utf8_nullmatch(6, "héllo")? == [6, 5, -2, 4, 7, -3, 20]
  assert case_variant_patterns(5, "abc") == [0, 6, 8, 0, 6, 11, 5, 20]
  assert case_variant_patterns(1, "x") == [0, 2, 2, 0, 2, 11, 1, 20]
  assert case_pipelines(5, "x") == [1, 5, 1, 5, 1, 3, 2, 1, 1, 0, 2, 2, 2, 1]
  assert case_list_concat(2, "ab") == [5, 4, 2, 1, 2, 6, 2, 99]
  assert case_list_concat(5, "xyz") == [5, 10, 5, 1, 3, 6, 5, 99]
  assert case_loops(5, "a b") == [11, 203, 14]
  assert case_loops(12, "hello") == [26, 505, 14]
  assert case_loops(0, "") == [2, 0, 16]
  assert case_str_match(2, "ab") == [0, 1, 100, 20, -5, -1, 0]
  assert case_str_match(3, "xyz") == [3, 2, 100, 30, -5, -1, 3]
  assert case_str_match(4, "a,b,z") == [0, 3, 112, 40, -5, -1, 0]
  assert case_path_stores(5, "ab") == [2, 15, 3, 1, 0, 4, 1, 0]
  assert case_path_stores(2, "xyz") == [2, 12, 4, 1, 1, 3, 1, 0]
  assert case_error_patterns(1, "ab") == [4, 11, -1, 2, 202, -7, 1, 9, 5, 2]
  assert case_error_patterns(7, "xy") == [10, 71, -1, 14, 214, -7, 7, 27, 5, 2]
  assert case_error_patterns(11, "z") == [13, 111, -1, 22, 222, -7, 11, 39, 3, 2]
  assert case_error_patterns(13, "wxyz") == [18, 131, -1, 26, 226, -7, 13, 45, 9, 2]
}

test test_sqlite_handles {
  assert case_sqlite_execute(sqlite_fixture()?, 2, "ab")? == [0, 1, 1, 1, 1]
  assert case_sqlite_query(sqlite_fixture()?, 2, "ab")? == [2, 2, 2, 2, 1, 2, 0]
  assert case_sqlite_transaction(sqlite_fixture()?, 2, "ab")? == [0, 1, 0, 0]
  assert case_sqlite_close(sqlite_fixture()?, 2, "ab")? == [-1, 1, 1]
  assert case_sqlite_defer(sqlite_fixture()?, 2, "ab")? == [0, 2]
  assert case_sqlite_identity(sqlite_fixture()?, 2, "ab")? == [1, 1]
  assert case_hybrid_sqlite_boundary(sqlite_fixture()?, 2, "ab")? == [2, 1, 1, 1, 2, 2]
}

# Width-compatible record spreads must keep the complete boxed record.
type SpreadNarrow = {a: Int}
type SpreadWidened = {a: Int, b: Int}
type SpreadChanged = {a: Str, b: Int, z: Str}

pure spread_narrow(row: SpreadNarrow) -> SpreadNarrow { row }
pure spread_widen(row: SpreadNarrow) -> SpreadWidened { {...row, b: 3} }
pure spread_change(row: SpreadNarrow, text: Str) -> SpreadChanged {
  {...row, a: text, z: "new", b: 4}
}

pure case_spread_width_parameter(n: Int, text: Str) -> SpreadWidened {
  let wide = {a: n, z: text, extra: [1, 2]}
  spread_widen(wide)
}

pure case_spread_hidden_override(n: Int, text: Str) -> SpreadChanged {
  let wide = {a: n, z: 9, extra: [1, 2]}
  spread_change(wide, text)
}

pure case_spread_width_join(n: Int, text: Str) -> SpreadWidened {
  let row = if n > 0 {
    let wide = {a: n, left: text}
    spread_narrow(wide)
  } else {
    let wide = {a: n, right: [1, 2]}
    spread_narrow(wide)
  }
  {...row, b: 3}
}

pure spread_fault_base(n: Int) -> SpreadNarrow {
  let wide = {a: 10 / n, hidden: 11}
  wide
}

pure case_spread_fault_order(n: Int, _: Str) -> SpreadNarrow {
  {...spread_fault_base(n), a: 20 / (n - 1), a: 30 / (n - 2), a: 7}
}

test test_spread_width_controls {
  assert json.encode(case_spread_width_parameter(5, "witness"))? == "{\"a\":5,\"b\":3,\"extra\":[1,2],\"z\":\"witness\"}"
  assert json.encode(case_spread_hidden_override(5, "witness"))? == "{\"a\":\"witness\",\"b\":4,\"extra\":[1,2],\"z\":\"new\"}"
  assert json.encode(case_spread_width_join(5, "witness"))? == "{\"a\":5,\"b\":3,\"left\":\"witness\"}"
  assert json.encode(case_spread_width_join(0, "witness"))? == "{\"a\":0,\"b\":3,\"right\":[1,2]}"
  assert json.encode(case_spread_fault_order(3, "witness"))? == "{\"a\":7,\"hidden\":11}"
}


# A VM whose one-page guest runs `movz x0, #42; hvc #0`, from the interpreted
# fixture. The compiled case below drives the vCPU and tears the VM down; off
# Apple Silicon the fixture fails closed and both engines see the same failure.
type HvHandles = {vm: Int, vcpu: Int}

# Adds a one-page guest stub (movz x0, #42; hvc #0) to the VM and creates its
# vCPU.
proc hv_guest_vcpu(vm: Int) [process, fs, error] -> Result[Int, Error] {
  let dir = fs.tempdir()?
  let file = fs.open_file(fp"{dir.host_path()?}/guest", create: true)?
  file.resize(16384)
  let memory = fs.map_shared(file, 16384)?
  file.close()
  memory.write_at(0, b"\x40\x05\x80\xd2\x02\x00\x00\xd4")
  darwin.hv_vm_map(vm, memory, 0, 16384, 1075838976, {read: true, write: true, exec: true})
  let vcpu = darwin.hv_vcpu_create(vm)?
  darwin.hv_set_reg(vcpu, .PC, 1075838976)
  darwin.hv_set_reg(vcpu, .CPSR, 965)
  Ok(vcpu)
}

# A VM from the interpreted fixture; a failure after the VM exists destroys it
# so the process keeps its one VM.
proc hv_guest_fixture() [process, fs, error] -> Result[HvHandles, Error] {
  let vm = darwin.hv_vm_create()?
  match hv_guest_vcpu(vm) {
    Ok(vcpu) => Ok({vm, vcpu})
    Err(failure) => {
      let _ = darwin.hv_vm_destroy(vm)
      Err(failure)
    }
  }
}

# A vCPU handle from the interpreted fixture is driven by compiled code:
# set a register, resume, wait on the exit descriptor, take the exception,
# read the registers and tear the VM down.
proc case_hybrid_hv_vcpu(vm: Int, vcpu: Int, n: Int, text: Str) [process, net, error] -> Result[List[Int], Error] {
  darwin.hv_set_reg(vcpu, .X1, n)
  let exited = darwin.hv_exited(vcpu)?
  darwin.hv_resume(vcpu)
  let timeout_ms = 10000
  let ready = unix.poll_fds([{fd: exited, events: ["readable"]}], timeout: time.millis(timeout_ms))?
  let exit = darwin.hv_take_exit(vcpu)?
  let canceled = if exit == .Canceled { 1 } else { 0 }
  let x0 = darwin.hv_get_reg(vcpu, .X0)?
  let x1 = darwin.hv_get_reg(vcpu, .X1)?
  let pc = darwin.hv_get_reg(vcpu, .PC)?
  darwin.hv_vcpu_destroy(vcpu)
  darwin.hv_vm_destroy(vm)
  let _ = unix.close_fd(exited)
  Ok([ready.len(), canceled, x0, x1, pc - 1075838976, n + text.byte_len()])
}

test test_hv_vcpu_handle {
  match darwin.hv_vm_create() {
    Ok(vm) => darwin.hv_vm_destroy(vm)
    Err(.Denied {..}) | Err(.Unsupported {..}) => {
      test.skip("darwin.hv is unavailable on this host or binary")
      return
    }
    Err(other) => {
      test.fail(f"hv_vm_create failed: {other.message}")
      return
    }
  }
  match hv_guest_fixture() {
    Ok(handles) => {
      assert case_hybrid_hv_vcpu(handles.vm, handles.vcpu, 2, "ab")? == [1, 0, 42, 2, 8, 4]
    }
    Err(other) => {
      test.fail(f"hv_guest_fixture failed: {other.message}")
    }
  }
}

# Captured top-level state: compiled code reads and writes the binding that
# interpreted code shares at entry and around calls.
var captured_state = 0

proc captured_add(n: Int) -> Int { captured_state = captured_state + n; captured_state }

proc probe_capture_read(n: Int) -> Int { captured_state + n }

proc probe_capture_write(n: Int) -> Int { captured_state = n; captured_state }

proc probe_capture_step(n: Int) -> Int { captured_state = captured_state + n; captured_state }

proc probe_capture_roundtrip(n: Int) -> Int {
  let before = captured_state
  let _ = probe_capture_step(n)
  captured_state - before
}

var captured_row = {count: 0}
var captured_items: List[Int] = []

proc probe_capture_row_read(n: Int) -> Int { captured_row.count + n }

proc probe_capture_row_store(n: Int) -> Int { captured_row.count = n; captured_row.count }

proc probe_capture_items_add(n: Int) -> Int { captured_items += [n]; captured_items.len() }

proc probe_capture_items_sum(n: Int) -> Int { captured_items.len() + n }

# The differential probes are called by `compare` and `compare-cases`; this test
# keeps them reachable from the module and pins their interpreted results.
test test_captured_top_level_state_round_trips {
  captured_state = 0
  assert captured_add(2) == 2
  assert probe_capture_read(1) == 3
  assert probe_capture_write(5) == 5
  assert probe_capture_step(2) == 7
  assert probe_capture_roundtrip(3) == 3
  captured_row = {count: 0}
  captured_items = []
  assert probe_capture_row_read(1) == 1
  assert probe_capture_row_store(4) == 4
  assert probe_capture_items_add(7) == 1
  assert probe_capture_items_sum(1) == 2
}

# --- module handles ---------------------------------------------------------

# A fresh rooted temporary directory for the handle cases; the driver opens one
# per engine run.
proc handle_fixture() [fs, error] -> Result[FsRoot, Error] {
  fs.tempdir()
}

# A handle parameter passes through a compiled callee and back to its caller.
pure handle_root_identity(root: FsRoot) -> FsRoot {
  root
}

# Refused by the translator (`bit_and`), so a caller reaches it through a
# verified boundary with the handle it was given.
proc hybrid_handle_read(root: FsRoot, name: RelPath) [fs, error] -> Result[Int, Error] {
  let one = 1
  let _ = one.bit_and(one)
  Ok(root.read_bytes(name)?.len())
}

proc hybrid_handle_pick(root: FsRoot) [fs, error] -> Result[FsRoot, Error] {
  let one = 1
  let _ = one.bit_and(one)
  Ok(root)
}

proc hybrid_handle_present(found: FsRoot?, name: RelPath) [fs, error] -> Result[Int, Error] {
  let one = 1
  let _ = one.bit_and(one)
  if let root = found {
    Ok(root.read_bytes(name)?.len() + 100)
  } else {
    Ok(-1)
  }
}

# A handle value crosses compiled -> interpreted and interpreted -> compiled
# boundaries, and both sides observe the same reads and writes.
proc case_hybrid_handle_boundary(root: FsRoot, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let name: RelPath = fp"probe.bin".require()?
  let alias = hybrid_handle_pick(root)?
  let same = handle_root_identity(alias)
  let _ = same.write(name, bytes.from_text(text))?
  let direct = root.read_bytes(name)?
  let seen_before = hybrid_handle_read(root, name)?
  let _ = alias.write(name, bytes.from_text(text + "!"))?
  let seen_after = hybrid_handle_read(same, name)?
  let _ = root.write(name, bytes.from_text(f"{n}:"))?
  let final_len = alias.read_text(name)?.byte_len()
  let _ = root.close()
  Ok([direct.len(), seen_before, seen_after, final_len, n, text.byte_len()])
}

# An optional handle parameter crosses the boundary as null and as a handle.
proc case_hybrid_handle_optional(root: FsRoot, n: Int, text: Str) [fs, error] -> Result[List[Int], Error] {
  let name: RelPath = fp"optional.bin".require()?
  let _ = root.write(name, bytes.from_text(text))?
  let row = {present: root, missing: null}
  let present = hybrid_handle_present(row.present, name)?
  let absent = hybrid_handle_present(null, name)?
  let _ = root.close()
  Ok([present, absent, n, text.byte_len()])
}

# The differential helper probes are called by `compare` and `compare-cases`;
# this test keeps them reachable from the module and pins their interpreted
# results.
test test_module_handle_round_trips {
  let root = handle_fixture()?
  let alias = handle_root_identity(root)
  let name: RelPath = fp"probe.bin".require()?
  let _ = alias.write(name, bytes.from_text("hello"))?
  assert hybrid_handle_read(root, name)? == 5
  let picked = hybrid_handle_pick(root)?
  let _ = picked.write(name, bytes.from_text("worlds"))?
  assert root.read_text(name)? == "worlds"
  assert hybrid_handle_present(root, name)? == 106
  assert hybrid_handle_present(null, name)? == -1
  let _ = root.close()
  assert case_hybrid_handle_boundary(handle_fixture()?, 2, "ab")? == [2, 2, 3, 2, 2, 2]
  assert case_hybrid_handle_optional(handle_fixture()?, 2, "ab")? == [102, -1, 2, 2]
}

# --- plain-return propagated errors -----------------------------------------

# A Result error propagated inside a plain-returning function fails the call;
# it unwinds through callers until a `try` or the program boundary reports it.
pure plain_escape_leaf(n: Int, text: Str) -> Result[Int] {
  return Err(Case.Failed(message: f"plain {text.byte_len()}", code: n)) when n < 0
  Ok(n + text.byte_len())
}

proc plain_escape_mid(n: Int, text: Str) [error] -> Int {
  defer { print f"mid cleanup {n} {text.byte_len()}" }
  let value = plain_escape_leaf(n, text)?
  value + text.byte_len()
}

proc case_plain_escape(n: Int, text: Str) [error] -> Int {
  defer { print f"case cleanup {n} {text.byte_len()}" }
  plain_escape_mid(n, text) + 1
}

proc plain_escape_holder(n: Int, text: Str) [error] -> Result[Int] {
  Ok(plain_escape_mid(n, text) + 2)
}

# A Result-returning caller does not capture an error that left a plain function.
proc case_plain_escape_result(n: Int, text: Str) [error] -> Result[Int] {
  Ok(plain_escape_holder(n, text)?)
}

proc case_plain_escape_cleanup(n: Int, text: Str) [error] -> Result[Int] {
  defer { print f"result cleanup {n} {text.byte_len()}" }
  Ok(plain_escape_mid(n, text) + 6)
}

proc case_plain_escape_try(n: Int, text: Str) [error] -> Result[Int] {
  let caught = try { plain_escape_mid(n, text) }
  match caught {
    Ok(value) => Ok(value + 3)
    Err(problem) => Err(problem)
  }
}

proc case_plain_escape_caught(n: Int, text: Str) [error] -> List[Int] {
  let caught = try { plain_escape_mid(n, text) }
  match caught {
    Ok(value) => [0, value]
    Err(problem) => [1, problem.message.byte_len(), n]
  }
}

proc case_plain_escape_try_question(n: Int, text: Str) [error] -> Result[Int] {
  Ok(try { plain_escape_mid(n, text) }? + 4)
}

# `??` on a Result value handles the Result's Err, not a fatal unwind from inside the callee.
proc case_plain_escape_fallback(n: Int, text: Str) [error] -> Int {
  plain_escape_holder(n, text) ?? 11
}

proc plain_escape_step(n: Int, text: Str) [error] {
  fail f"step {text.byte_len()}" when n < 0
}

# A statement-position Result[Unit] call propagates out of a plain function.
proc case_plain_escape_statement(n: Int, text: Str) [error] -> Int {
  plain_escape_step(n, text)
  n + text.byte_len()
}

test test_plain_return_propagation {
  assert plain_escape_leaf(1, "ab")? == 3
  assert plain_escape_mid(1, "ab") == 5
  assert case_plain_escape(1, "ab") == 6
  assert case_plain_escape_result(1, "ab")? == 7
  assert case_plain_escape_cleanup(1, "ab")? == 11
  assert case_plain_escape_try(1, "ab")? == 8
  assert case_plain_escape_caught(1, "ab") == [0, 5]
  assert case_plain_escape_try_question(1, "ab")? == 9
  assert case_plain_escape_fallback(1, "ab") == 7
  assert case_plain_escape_statement(1, "ab") == 3
  let caught = try { plain_escape_mid(-1, "ab") }
  match caught {
    Ok(_) => assert false
    Err(problem) => {
      if let Case.Failed { code, .. } = problem {
        assert code == -1
      } else {
        assert false
      }
    }
  }
  let result = try { case_plain_escape_result(-1, "ab")? }
  match result {
    Ok(_) => assert false
    Err(problem) => {
      if let Case.Failed { code, .. } = problem {
        assert code == -1
      } else {
        assert false
      }
    }
  }
  let statement = try { case_plain_escape_fallback(-1, "ab") }
  match statement {
    Ok(_) => assert false
    Err(problem) => {
      if let Case.Failed { code, .. } = problem {
        assert code == -1
      } else {
        assert false
      }
    }
  }
}

# --- calls and comprehensions inside operands ------------------------------

type OperandRecord = {value: Int, label: Str}

pure operand_record(n: Int, text: Str) -> OperandRecord {
  {value: n + text.byte_len(), label: text}
}

pure operand_text(n: Int, text: Str) -> Str {
  if n == 0 { text.lower() } else { text + f"!{n}" }
}

pure operand_list(n: Int, text: Str) -> List[Int] {
  [n, text.byte_len(), n * 2]
}

# A call in an index operand, a call as an indexed base, a call in a field
# operand and a call as a method receiver.
pure case_operand_call(n: Int, text: Str) -> List[Int] {
  let list = operand_list(n, text)
  let indexed = list[operand_list(0, text)[0] + text.byte_len() % 3]
  let from_call = operand_list(n, text)[1]
  let record = operand_record(n, text)
  let field = operand_record(n, text).value
  [indexed, from_call, record.value, field]
}

# A call receiver of a method, a call argument, and a list with a spliced
# comprehension as a join receiver.
pure case_operand_method(n: Int, text: Str) -> List[Str] {
  let parts = [text, @[piece for piece in ["a", "b"] if piece != text]]
  let joined = parts.join(".")
  let lowered = operand_text(n, text).lower()
  let split = operand_text(n, text).split(",").join("|")
  let cut = operand_text(n, text).byte_slice(0, text.byte_len())
  [lowered, joined, split, cut]
}

# --- index into a computed temporary ---------------------------------------

pure temporary_list_result(n: Int) -> Result[List[Int]] {
  return Err(Case.Failed(message: "none", code: n)) when n > 0
  Ok([n, n + 1])
}

# A coalesce temporary is not a place: its index and from-end base read from
# the materialized value, with the interpreter's range and key errors.
pure case_index_temporary(n: Int, text: Str) -> List[Int] {
  let maybe: List[Int]? = if n > 0 { [n, n + 1, n + 2] } else { null }
  let fallback = [10, 20, 30]
  let position = if n >= 0 and n < 3 { n } else { 0 }
  let picked = (maybe ?? fallback)[position]
  let last = (maybe ?? fallback)[-1]
  let earlier = (maybe ?? fallback)[-2]
  let block_last = (if n > 0 { [n, n + 1] } else { [7, 8] })[-1]
  var text_map: Map[Int] = {}
  text_map["a"] = if n > 0 { n } else { 10 }
  let keyed: Map[Int]? = if n > 0 { text_map } else { null }
  let mapped = (keyed ?? text_map)["a"]
  var int_map: Map[Int, Int] = {}
  let map_key = if n > 0 { n } else { 5 }
  int_map[map_key] = if n > 0 { n } else { 15 }
  let indexed: Map[Int, Int]? = if n > 0 { int_map } else { null }
  let int_mapped = (indexed ?? int_map)[map_key]
  let empty: List[Int]? = if n > 0 { [text.byte_len()] } else { null }
  let filled = (empty ?? [0])[0]
  let from_result = (temporary_list_result(n) ?? [10, 20])[if n > 0 { 0 } else { 1 }]
  let result_last = (temporary_list_result(n) ?? [10, 20])[-1]
  let maybe_words: List[Str]? = if n > 0 { ["ab", text] } else { null }
  let word = (maybe_words ?? ["xy", "z"])[0].byte_len()
  let last_word = (maybe_words ?? ["xy", "z"])[-1].byte_len()
  let maybe_flags: List[Bool]? = if n > 0 { [true] } else { null }
  let flag = if (maybe_flags ?? [false])[0] { 1 } else { 0 }
  let matrix: List[List[Int]]? = if n > 0 { [[n], [n + 1]] } else { null }
  let cell = (matrix ?? [[7], [8]])[position][0]
  let cell_last = (matrix ?? [[7], [8]])[-1][0]
  [picked, last, earlier, block_last, mapped, int_mapped, filled, from_result, result_last, word, last_word, flag, cell, cell_last]
}

# An empty fallback or an out-of-range temporary index fails with the
# interpreter's index-out-of-range error at the same span.
pure case_index_temporary_fault(n: Int, text: Str) -> Int {
  let optional: List[Int]? = if n == 0 { null } else { [n] }
  let index = if n > 0 { text.byte_len() } else { n }
  (optional ?? [])[index]
}

pure case_index_temporary_result_fault(n: Int, text: Str) -> Int {
  let _ = text
  (temporary_list_result(n) ?? [])[0]
}

# --- Set operations ---------------------------------------------------------

pure case_set_ops(n: Int, text: Str) -> List[Int] {
  var seen: Set[Str] = set.empty()
  seen = seen.add(text)
  seen = seen.add("shared")
  seen = seen.add("shared")
  let trimmed = seen.remove("shared")
  let values = trimmed.to_list()
  let _ = n
  [
    seen.len(),
    trimmed.len(),
    if text in seen { 1 } else { 0 },
    if "shared" in seen { 1 } else { 0 },
    if "shared" in trimmed { 1 } else { 0 },
    if text not in trimmed { 1 } else { 0 },
    if seen.is_empty() { 1 } else { 0 },
    if trimmed.is_empty() { 1 } else { 0 },
    values.len(),
  ]
}

pure case_set_binary(n: Int, text: Str) -> List[Int] {
  let left: Set[Int] = set.from([n, 1, 2])
  let right: Set[Int] = set.from([2, 3, text.byte_len()])
  let union = left | right
  let inter = left & right
  let diff = left - right
  [
    union.len(),
    inter.len(),
    diff.len(),
    if n in union { 1 } else { 0 },
    if n in diff { 1 } else { 0 },
  ]
}

# A refused callee returns a Set through a hybrid boundary.
pure hybrid_set_leaf(k: Int, text: Str) -> Set[Str] {
  let extra = text.lines().len()
  set.from([text, f"{k}", f"{extra}"])
}

pure case_hybrid_set(n: Int, text: Str) -> List[Int] {
  let values = hybrid_set_leaf(n, text)
  let added = values.add("x")
  [values.len(), added.len(), if text in added { 1 } else { 0 }]
}

# --- match alternations and enum error payloads -----------------------------

pure case_alternation_match(n: Int, text: Str) -> Int {
  let size: Size = if n < 0 { Empty } else if n == 0 { Short } else { Long }
  match size {
    Empty | Short => text.byte_len()
    Long => n
  }
}

enum OutcomeError { Unsupported, Other }

pure outcome_fetch(n: Int) -> Result[Int, OutcomeError] {
  return Err(Unsupported) when n < 0
  Ok(n + 1)
}

pure outcome_relay(n: Int) -> Result[Int, OutcomeError] {
  Ok(outcome_fetch(n)? + 2)
}

pure case_enum_error(n: Int, text: Str) -> Result[List[Int], OutcomeError] {
  let value = outcome_relay(n)?
  Ok([value, text.byte_len()])
}

test test_index_temporary_admission {
  assert case_index_temporary(1, "ab") == [2, 3, 2, 2, 1, 1, 2, 10, 20, 2, 2, 1, 2, 2]
  assert case_index_temporary(-1, "ab") == [10, 30, 20, 8, 10, 15, 0, 0, 0, 2, 1, 0, 7, 8]
  assert case_index_temporary_fault(1, "") == 1
  assert case_index_temporary_fault(3, "") == 3
  assert case_index_temporary_fault(7, "") == 7
  assert case_index_temporary_result_fault(0, "") == 0
  assert case_index_temporary_result_fault(-3, "") == -3
}

test test_operand_and_set_admission {
  assert case_operand_call(1, "ab") == [2, 2, 3, 3]
  assert case_operand_method(1, "ab") == ["ab!1", "ab.a.b", "ab!1", "ab"]
  assert case_set_ops(1, "x") == [2, 1, 1, 1, 0, 0, 0, 0, 1]
  assert case_set_binary(1, "ab") == [3, 1, 1, 1, 1]
  assert case_hybrid_set(1, "ab") == [2, 3, 1]
  assert case_alternation_match(-1, "ab") == 2
  assert case_alternation_match(0, "ab") == 2
  assert case_alternation_match(7, "ab") == 7
  match case_enum_error(-1, "ab") {
    Ok(_) => assert false
    Err(.Unsupported) => {}
    Err(.Other) => assert false
  }
  if let Ok(values) = case_enum_error(2, "ab") {
    assert values == [5, 2]
  } else {
    assert false
  }
}
