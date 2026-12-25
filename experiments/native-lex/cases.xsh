type Copies = {before: List[Int], after: List[Int], kept: Map[Int, Int], counts: Map[Int, Int], total: Int}

# Two failing operands show which one is evaluated first; copies taken before a write keep their values.
proc copies(case: Str, text: Str) [] -> Result[Copies] {
  let chars = text.split("")
  var items = []
  var cursor = 0
  while cursor < chars.len() { items += [cursor]; cursor += 1 }
  if case == "value first" { items[cursor + 1] = 9223372036854775807 + cursor }
  if case == "key first" { items[9223372036854775807 + cursor] = items[cursor + 1] }
  if case == "left first" { cursor = items[cursor + 1] - items[cursor + 2] }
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

test test_copies_keep_their_values {
  let result = copies("", "abc")?
  assert result.before == [0, 1, 2]
  assert result.after == [100, 200, 2, 200]
  assert (result.kept.get(1) ?? 0) == 1
  assert (result.counts.get(1) ?? 0) == 2
}
