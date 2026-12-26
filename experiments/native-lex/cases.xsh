error Case = Failed(message: Str, code: Int)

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
}

# Native layout controls: preserve exact record values and source evaluation order.
type LayoutPair = {left: Int, right: Int}

pure layout_step(row: LayoutPair) -> LayoutPair {
  {right: row.right + 1, left: row.left + 2}
}

pure case_layout_pair(n: Int, text: Str) -> LayoutPair {
  var row = {right: text.byte_len(), left: n}
  var index = 0
  while index < 3 { row = layout_step(row); index += 1 }
  row
}

pure layout_argument(row: LayoutPair, offset: Int) -> Int {
  row.left + offset
}

pure layout_argument_snapshot(n: Int, text: Str) -> Int {
  var row = {left: n, right: text.byte_len()}
  let observed = layout_argument(row, { row = {left: 0, right: 0}; 1 })
  observed + row.left
}

type LayoutTriple = {left: Int, middle: Int, right: Int}

pure layout_triple(row: LayoutTriple) -> LayoutTriple {
  {right: row.right + 1, left: row.left + 1, middle: row.middle + 1}
}

pure case_layout_triple(n: Int, text: Str) -> LayoutTriple {
  layout_triple({right: text.byte_len(), middle: n, left: n})
}

# At MAX both operands fail. The error belongs to the first source field,
# although the physical layout sorts field names in the opposite order.
pure case_layout_field_order(n: Int, text: Str) -> LayoutPair {
  {right: n + 1, left: n + text.byte_len() + 2}
}

type LayoutMixed = {left: Int, flag: Bool, word: Str, right: Int}

pure layout_mixed(row: LayoutMixed) -> LayoutMixed {
  {word: row.word, flag: row.left == row.right, right: row.right, left: row.left}
}

pure case_layout_mixed(n: Int, text: Str) -> LayoutMixed {
  let row = {word: text, right: text.byte_len(), left: n, flag: false}
  layout_mixed(row)
}

pure case_layout_boxed_field(n: Int, text: Str) -> Int {
  let row = layout_step({right: text.byte_len(), left: n})
  let rows = [row]
  rows[0].left + rows[0].right
}

# These helpers have the same output shape but different consumers. The
# first never needs a native record result; the second also has a typed use.
pure layout_list_item(n: Int, text: Str) -> Result[LayoutMixed] {
  fail "negative item" when n < 0
  Ok({word: text, flag: n == 0, right: n + 1, left: n + 2})
}

pure case_layout_direct_boxed(n: Int, text: Str) -> Result[List[LayoutMixed]] {
  Ok([layout_list_item(i, text)? for i in [n, 0]])
}

pure layout_mixed_item(n: Int, text: Str) -> Result[LayoutMixed] {
  fail "negative item" when n < 0
  Ok({word: text, flag: n == 0, right: n + 1, left: n + 2})
}

type LayoutConsumers = {first: Int, rows: List[LayoutMixed]}

pure case_layout_mixed_consumer(n: Int, text: Str) -> Result[LayoutConsumers] {
  let native = layout_mixed_item(n, text)?
  let rows = [layout_mixed_item(i, text)? for i in [0, n]]
  Ok({first: native.left, rows})
}

type LayoutNarrow = {left: Int}

pure layout_narrow(row: LayoutNarrow) -> LayoutNarrow { row }

test test_native_layout_controls {
  let pair = case_layout_pair(2, "abc")
  assert pair.left == 8 and pair.right == 6
  assert layout_argument_snapshot(2, "abc") == 3
  let triple = case_layout_triple(2, "abc")
  assert triple.left == 3 and triple.middle == 3 and triple.right == 4
  let ordered = case_layout_field_order(2, "abc")
  assert ordered.left == 7 and ordered.right == 3
  let mixed = case_layout_mixed(3, "abc")
  assert mixed.left == 3 and mixed.right == 3 and mixed.flag and mixed.word == "abc"
  assert case_layout_boxed_field(2, "a") == 6
  let boxed = case_layout_direct_boxed(2, "abc")?
  assert boxed.len() == 2 and boxed[0].left == 4 and boxed[0].right == 3 and !boxed[0].flag and boxed[0].word == "abc"
  assert boxed[1].left == 2 and boxed[1].right == 1 and boxed[1].flag
  let both = case_layout_mixed_consumer(2, "abc")?
  assert both.first == 4 and both.rows[0] == boxed[1] and both.rows[1] == boxed[0]
  let wider = {left: 1, extra: "kept"}
  let narrowed = layout_narrow(wider)
  assert "extra" in narrowed
}
