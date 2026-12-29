proc singleton(value: Int) [] -> List[Int] {
  [value]
}

proc extended(items: List[Int], extra: Int) [] -> List[Int] {
  var local = items
  local = local.extend([extra])
  local = local + [extra]
  local = local.push(extra)
  local += [extra]
  local
}

test test_list_append_forms_preserve_copies_taken_before_the_loop {
  var by_push: List[Int] = [0]
  var by_plus: List[Int] = [0]
  var by_extend: List[Int] = [0]
  var by_compound: List[Int] = [0]
  let push_copy = by_push
  let plus_copy = by_plus
  let extend_copy = by_extend
  let compound_copy = by_compound
  var index = 1
  while index < 50 {
    by_push = by_push.push(index)
    by_plus = by_plus + [index]
    by_extend = by_extend.extend([index, index])
    by_compound += [index]
    index += 1
  }
  assert push_copy == [0]
  assert plus_copy == [0]
  assert extend_copy == [0]
  assert compound_copy == [0]
  assert by_push.len() == 50
  assert by_plus == by_push
  assert by_extend.len() == 99
  assert by_compound == by_push
}

test test_list_append_does_not_change_a_list_passed_to_a_procedure {
  let original = [1, 2]
  let result = extended(original, 9)
  assert original == [1, 2]
  assert result == [1, 2, 9, 9, 9, 9]
}

enum Batch { Rows(Int, List[Int]) }

test test_list_append_preserves_inline_enum_payloads {
  for size in [0, 1, 15, 16, 64] {
    let batch: Batch = .Rows(size, [i for i in range(size)])
    let copy = batch
    match batch {
      Rows(count, items) => {
        let result = extended(items, count)
        assert result.len() == size + 4
        assert result[size] == size
      }
    }
    assert copy == Rows(size, [i for i in range(size)])
  }
}

test test_list_append_does_not_change_lists_stored_in_records_and_maps {
  var items: List[Int] = [1]
  let record = {items: items}
  let table: Map[List[Int]] = {entry: items}
  items = items + [2]
  items = items.push(3)
  items = items.extend([4])
  assert record.items == [1]
  assert table.get("entry")? == [1]
  assert items == [1, 2, 3, 4]
  let again = {items: items}
  items = items + [5]
  assert again.items == [1, 2, 3, 4]
  assert items == [1, 2, 3, 4, 5]
}

test test_list_append_does_not_change_a_stored_sibling_of_the_same_list {
  var items: List[Int] = [1]
  var sibling = items
  items = items + [2]
  assert sibling == [1]
  sibling = sibling.extend([7])
  assert items == [1, 2]
  assert sibling == [1, 7]
  items = items + items
  assert items == [1, 2, 1, 2]
  items = items.extend(items)
  assert items == [1, 2, 1, 2, 1, 2, 1, 2]
}

proc rebuild(items: List[Int]) [] -> List[Int] {
  var local = items
  local = local + [local.len()]
  local = local + local.push(0)
  local
}

test test_list_append_reads_the_right_side_before_replacing_the_list {
  assert rebuild([5]) == [5, 1, 5, 1, 0]
}

test test_list_append_in_a_callback_does_not_change_the_captured_list {
  var items: List[Int] = [1]
  let snapshot = items
  let grown = [2, 3] |> map { |extra| items.push(extra) } |> collect()
  items = items + [4]
  items = items.extend([5])
  assert snapshot == [1]
  assert grown == [[1, 2], [1, 3]]
  assert items == [1, 4, 5]
}

test test_list_append_in_a_par_map_callback_leaves_the_input_list {
  let base = [10]
  let results = [1, 2, 3] |> par-map(jobs: 2) { |n|
    var local = base
    local = local + [n]
    local = local.push(n)
    local = local.extend([n])
    local
  } |> collect()
  assert base == [10]
  assert results == [[10, 1, 1, 1], [10, 2, 2, 2], [10, 3, 3, 3]]
}

test test_list_append_keeps_a_copy_taken_after_the_list_grew_past_the_sharing_threshold {
  var by_push = []
  var by_plus = []
  var by_call = []
  var by_extend = []
  var by_compound = []
  var index = 0
  while index < 40 {
    by_push = by_push.push(index)
    by_plus = by_plus + [index]
    by_call = by_call + singleton(index)
    by_extend = by_extend.extend([index])
    by_compound += [index]
    index += 1
  }
  let push_copy = by_push
  let plus_copy = by_plus
  let call_copy = by_call
  let extend_copy = by_extend
  let compound_copy = by_compound
  while index < 60 {
    by_push = by_push.push(index)
    by_plus = by_plus + [index]
    by_call = by_call + singleton(index)
    by_extend = by_extend.extend([index])
    by_compound += [index]
    index += 1
  }
  for copy in [push_copy, plus_copy, call_copy, extend_copy, compound_copy] {
    assert copy.len() == 40
    assert copy.get(39)? == 39
  }
  for grown in [by_push, by_plus, by_call, by_extend, by_compound] {
    assert grown.len() == 60
    assert grown.get(59)? == 59
  }
}

test test_list_append_reads_a_large_right_side_before_replacing_the_list {
  var items = []
  var index = 0
  while index < 20 {
    items = items + [index]
    index += 1
  }
  items = items + items
  assert items.len() == 40
  items = items.extend(items)
  assert items.len() == 80
  assert items[20] == 0
  assert items[79] == 19
}

test test_list_append_that_escapes_a_context_scope_keeps_the_local_list { |ctx|
  for append in [
    "items = items.push(live)",
    "items = items.extend([live])",
    "items = items + [live]",
    "items += [live]",
    "groups = groups.push(\"live\", live)",
  ] {
    let output = test.expect(
      ctx,
      r"""stream rows() [] -> Stream[Int] { yield 1 }
proc local() [env, error, io] {
  var items: List[Any] = []
  var groups: Map[List[Any]] = {}
  defer { print f"defer {items.len()} {groups.keys().len()}" }
  var index = 0
  while index < 40 {
    items = items.push(index)
    groups = groups.push(f"{index}", index)
    index += 1
  }
  let ignored = env ({XSH_LIST_APPEND_SCOPE: "inner"}) {
    let live: Any = rows()
    """ + append + r"""
    7
  }
}
local()
""",
      status: 3,
      stderr: ["context-scope-escape"],
    )?
    assert output.stdout == "defer 40 40\n", f"{append}: {output.stdout}"
  }
}

test test_list_append_inside_a_context_scope_keeps_appending_to_its_own_list {
  let counts = env ({XSH_LIST_APPEND_SCOPE: "inner"}) {
    var inner = []
    var index = 0
    while index < 40 {
      inner = inner.push(index)
      inner = inner + [index]
      index += 1
    }
    [inner.len(), inner.get(79)?]
  }?
  assert counts == [80, 39]
}

test test_list_append_rejected_in_a_par_map_callback_keeps_the_captured_list { |ctx|
  for append in [
    "items = items.push(value)",
    "items = items.extend([value])",
    "items = items + [value]",
    "items += [value]",
  ] {
    let output = test.expect(
      ctx,
      r"""var items: List[Int] = []
defer { print f"defer {items.len()}" }
var index = 0
while index < 40 {
  items = items.push(index)
  index += 1
}
proc add(value: Int) -> Int {
  """ + append + r"""
  return value
}
let ignored = [1] |> par-map(jobs: 1) { |item| add(item) }
""",
      status: 3,
      stderr: ["par-map-captured-write"],
    )?
    assert output.stdout == "defer 40\n", f"{append}: {output.stdout}"
  }
}
