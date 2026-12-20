test test_top_level_list_appends_reach_every_reader_and_keep_copies { |ctx|
  let output = test.expect(
    ctx,
    r"""var items: List[Int] = []
pure count() -> Int { items.len() }
proc grow(value: Int) { items = items.push(value) }
defer { print f"defer {items.len()} {count()}" }
let reader = count
let empty = items
var index = 0
while index < 20 {
  items = items.push(index)
  index += 1
}
let copy = items
print f"push {items.len()} {count()} {reader()} {copy.len()} {empty.len()}"
while index < 40 {
  items = items.extend([index])
  items = items + [index]
  items += [index]
  index += 1
}
print f"forms {items.len()} {count()} {copy.len()} {copy[19]} {items[79]}"
let piped = [1, 2] |> map { |n| items.len() + n } |> collect()
let comprehended = [items.len() + n for n in [1, 2]]
print f"readers {piped[0]} {piped[1]} {comprehended[0]} {comprehended[1]}"
while index < 50 {
  items = items.push(index)
  grow(index)
  items += [count()]
  index += 1
}
print f"interleaved {items.len()} {count()} {items[items.len() - 1]}"
run echo ${items.len()}
""",
    status: 0,
  )?
  assert output.stdout == """push 20 20 20 20 0
forms 80 80 20 19 39
readers 81 82 81 82
interleaved 110 110 109
110
defer 110 110
""", output.stdout
}

test test_top_level_list_appends_keep_a_sibling_copy_taken_mid_loop { |ctx|
  let output = test.expect(
    ctx,
    r"""var items: List[Int] = []
var sibling: List[Int] = []
var index = 0
while index < 40 {
  items = items.push(index)
  if index == 30 {
    sibling = items
  }
  index += 1
}
sibling = sibling + [99]
items += [100]
print f"{items.len()} {sibling.len()} {sibling[30]} {sibling[31]} {items[40]}"
""",
    status: 0,
  )?
  assert output.stdout == "41 32 30 99 100\n", output.stdout
}

test test_top_level_list_appends_are_visible_to_loop_conditions_and_stream_pulls { |ctx|
  let output = test.expect(
    ctx,
    r"""var items: List[Int] = []
pure count() -> Int { items.len() }
while count() < 30 {
  items = items.push(count())
}
stream sizes() [] -> Stream[Int] {
  var pulled = 0
  while pulled < 5 {
    yield items.len()
    pulled += 1
  }
}
for size in sizes() {
  items = items.push(size)
}
print f"{items.len()} {items[29]} {items[30]} {items[34]}"
""",
    status: 0,
  )?
  assert output.stdout == "35 29 30 34\n", output.stdout
}

test test_top_level_list_append_failure_publishes_the_appends_before_it { |ctx|
  let output = test.expect(
    ctx,
    r"""var items: List[Int] = []
defer { print f"defer {items.len()} {items[items.len() - 1]}" }
var index = 0
while index < 40 {
  items = items.push(index)
  index += 1
}
while index < 60 {
  items = items + [index]
  items += [index / (50 - index)]
  index += 1
}
""",
    status: 3,
    stderr: ["division-by-zero"],
  )?
  assert output.stdout == "defer 61 50\n", output.stdout
}

test test_top_level_list_appends_are_published_before_a_signal_hook_registers { |ctx|
  let output = test.expect(
    ctx,
    r"""var items: List[Int] = []
var index = 0
while index < 40 {
  items = items.push(index)
  items += [index]
  index += 1
}
on USR1 [process] {
  print f"hook {items.len()}"
  exit 0
}
while index < 60 {
  items = items.push(index)
  if index == 50 {
    run sh -c r"kill -USR1 $PPID; sleep 5"
  }
  index += 1
}
print "unreachable"
""",
    status: 0,
  )?
  assert output.stdout == "hook 80\n", output.stdout
}

test test_top_level_list_append_that_escapes_a_context_scope_keeps_the_list { |ctx|
  for append in ["items = items.push(live)", "items = items.extend([live])", "items = items + [live]", "items += [live]"] {
    let output = test.expect(
      ctx,
      r"""stream rows() [] -> Stream[Int] { yield 1 }
var items: List[Any] = []
defer { print f"defer {items.len()}" }
var index = 0
while index < 80 {
  items = items.push(index)
  index += 1
}
let ignored = env ({XSH_LIST_APPEND_SCOPE: "inner"}) {
  items = items.push(index)
  let live: Any = rows()
  """ + append + r"""
  7
}
""",
      status: 3,
      stderr: ["context-scope-escape"],
    )?
    assert output.stdout == "defer 81\n", f"{append}: {output.stdout}"
  }
}

test test_top_level_list_appends_under_conditions_reach_readers { |ctx|
  let output = test.expect(
    ctx,
    r"""var evens: List[Int] = []
pure count() -> Int { evens.len() }
let snapshot = evens
var index = 0
while index < 40 {
  let doubled = index * 2
  let label = f"{doubled}"
  if index % 2 == 0 {
    evens = evens.push(index)
  } else if index % 3 == 0 {
    evens += [label.byte_len()]
  }
  if index == 30 {
    print f"mid {evens.len()} {count()} {evens[evens.len() - 1]}"
  }
  if count() > 25 {
    evens = evens + [count()]
  }
  index += 1
}
print f"end {evens.len()} {count()} {evens[evens.len() - 1]} {snapshot.len()}"
""",
    status: 0,
  )?
  assert output.stdout == "mid 21 21 30\nend 29 29 28 0\n", output.stdout
}

test test_scope_root_list_updates_keep_snapshot_and_restore_environment { |ctx|
  let output = test.expect(ctx, r"""
type Row = {id: Int, label: Str, value: Int}
pure twice(n: Int) -> Int { n * 2 }
let original = env.get_or("XSH_COLLECTION_CONTROL", "absent")?
var rows: List[Row] = []
var snapshot: List[Row] = []
var i = 0
env ({XSH_COLLECTION_CONTROL: "scope"}) {
  while i < 144 {
    let label = f"  row {i}  ".trim()
    let row = {id: i, label: label, value: twice(i) + i % 2}
    match i % 4 {
      0 => { rows = rows.push(row) }
      1 => { rows = rows.extend([row]) }
      2 => { rows = rows + [row] }
      else => { rows += [row] }
    }
    i += 1
    if i == 72 { snapshot = rows }
  }
  assert env.get_or("XSH_COLLECTION_CONTROL", "absent")? == "scope"
}
assert env.get_or("XSH_COLLECTION_CONTROL", "absent")? == original
assert rows.len() == 144
assert snapshot.len() == 72
for j in range(144) {
  let row = rows[j]
  assert row.id == j
  assert row.label == f"row {j}"
  assert row.value == j * 2 + j % 2
  if j < 72 { assert snapshot[j] == row }
}
print f"{rows.len()} {snapshot.len()}"
""", status: 0)?
  assert output.stdout == "144 72\n"
}

test test_root_list_append_checks_retained_items_before_scoped_commit { |ctx|
  for append in ["items = items.push(fresh)", "items = items.extend([fresh])", "items = items + [fresh]"] {
    let output = test.expect(
      ctx,
      r"""stream rows() [] -> Stream[Int] { yield 1 }
let old: Any = rows()
var items: List[Any] = [old]
defer { print f"defer {items.len()}" }
let ignored = env ({XSH_LIST_APPEND_SCOPE: "inner"}) {
  let fresh: Any = 7
  """ + append + r"""
  0
}
""",
      status: 3,
      stderr: ["context-scope-escape"],
    )?
    assert output.stdout == "defer 1\n", f"{append}: {output.stdout}"
  }
}

test test_scope_list_view_prefix_is_checked_again_after_replacement { |ctx|
  let output = test.expect(
    ctx,
    r"""stream rows() [] -> Stream[Int] { yield 1 }
var items: List[Any] = []
var index = 0
while index < 80 {
  let label: Any = f"  row {index}  ".trim()
  items = items.push(label)
  index += 1
}
let scoped = env ({XSH_LIST_APPEND_SCOPE: "first"}) {
  let extra: Any = f"  row {index}  ".trim()
  items = items.push(extra)
  7
}?
assert scoped == 7
let live: Any = rows()
items[0] = live
defer { print f"retained {items.len()}" }
let ignored = env ({XSH_LIST_APPEND_SCOPE: "second"}) {
  let extra: Any = "would append"
  items = items.push(extra)
  7
}
""",
    status: 3,
    stderr: ["context-scope-escape"],
  )?
  assert output.stdout == "retained 81\n", output.stdout
}

test test_scope_record_append_keeps_readers_snapshot_and_rhs_writes { |ctx|
  let output = test.expect(ctx, r"""
type Inventory = {rows: List[Int], stamp: Int}
var inventory: Inventory = {rows: [], stamp: 0}
let outer = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")?
pure captured_count() -> Int { inventory.rows.len() }
proc make_incoming(value: Int) [] -> Int {
  inventory.stamp += 1
  value
}
env ({XSH_FIELD_APPEND_SCOPE: "inner"}) {
  inventory.rows += [make_incoming(10)]
  let snapshot = inventory
  inventory.rows += [make_incoming(20)]
  let via_callback = [0] |> map { |offset| inventory.rows.len() + offset }
  assert snapshot.rows == [10] and snapshot.stamp == 1
  assert via_callback == [2] and captured_count() == 2
  assert inventory.rows == [10, 20] and inventory.stamp == 2
  assert env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")? == "inner"
}
assert env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")? == outer
assert inventory.rows == [10, 20] and captured_count() == 2 and inventory.stamp == 2
print f"{inventory.rows.len()} {inventory.stamp}"
""", status: 0)?
  assert output.stdout == "2 2\n", output.stdout
}

test test_scope_record_append_does_not_write_after_rhs_failure { |ctx|
  let output = test.expect(ctx, r"""
type Inventory = {rows: List[Int], stamp: Int}
var inventory: Inventory = {rows: [10], stamp: 0}
let outer = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")?
pure captured_count() -> Int { inventory.rows.len() }
proc fail_after_sibling_write(divisor: Int) [] -> Int {
  inventory.stamp += 1
  21 / divisor
}
defer {
  let restored = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")? == outer
  print f"{inventory.rows.len()} {captured_count()} {inventory.stamp} {restored}"
}
env ({XSH_FIELD_APPEND_SCOPE: "inner"}) {
  inventory.rows += [fail_after_sibling_write(1)]
  inventory.rows += [fail_after_sibling_write(0)]
}
""", status: 3, stderr: ["division-by-zero"])?
  assert output.stdout == "2 2 2 true\n", output.stdout
}

test test_scope_record_append_validates_failing_path_after_rhs { |ctx|
  let output = test.expect(ctx, r"""
type Bucket = {rows: List[Int]}
type Inventory = {groups: List[Bucket], stamp: Int}
var inventory: Inventory = {groups: [{rows: [10]}], stamp: 0}
let outer = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")?
let index = 1 + inventory.groups.len()
proc make_incoming() [] -> Int {
  inventory.stamp += 1
  20
}
defer {
  let restored = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")? == outer
  print f"{inventory.groups[0].rows.len()} {inventory.groups[0].rows[0]} {inventory.stamp} {restored}"
}
env ({XSH_FIELD_APPEND_SCOPE: "inner"}) {
  inventory.groups[index].rows += [make_incoming()]
}
""", status: 3, stderr: ["index-out-of-range"])?
  assert output.stdout == "1 10 1 true\n", output.stdout
}

test test_scope_record_append_refuses_live_incoming_before_commit { |ctx|
  let output = test.expect(ctx, r"""
type Inventory = {rows: List[Any], stamp: Int}
stream rows() [] -> Stream[Int] { yield 99 }
var inventory: Inventory = {rows: [], stamp: 10}
let outer = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")?
pure captured_count() -> Int { inventory.rows.len() }
defer {
  let restored = env.get_or("XSH_FIELD_APPEND_SCOPE", "absent")? == outer
  print f"{inventory.rows.len()} {captured_count()} {inventory.stamp} {restored}"
}
env ({XSH_FIELD_APPEND_SCOPE: "inner"}) {
  inventory.rows += [inventory.stamp]
  let live: Any = rows()
  inventory.rows += [live]
}
""", status: 3, stderr: ["context-scope-escape"])?
  assert output.stdout == "1 1 10 true\n", output.stdout
}

test test_scope_record_append_reaches_whole_record_reader_on_producer_cleanup { |ctx|
  let output = test.expect(ctx, r"""
type Inventory = {rows: List[Int], stamp: Int}
var inventory: Inventory = {rows: [10], stamp: 7}
let outer = env.get_or("XSH_CANONICAL_SLOT_CLEANUP", "absent")?
pure summarized(value: Inventory) -> Int { value.rows.len() * 10 + value.stamp }
stream watcher() [io] -> Stream[Int] {
  defer { print f"cleanup {summarized(inventory)}" }
  yield 20
  yield 100
}
env ({XSH_CANONICAL_SLOT_CLEANUP: "inner"}) {
  let snapshot = inventory
  for incoming in watcher() {
    inventory.rows += [incoming]
    assert summarized(inventory) == 27
    break
  }
  assert snapshot.rows == [10] and inventory.rows == [10, 20]
}
assert env.get_or("XSH_CANONICAL_SLOT_CLEANUP", "absent")? == outer
print f"final {summarized(inventory)}"
""", status: 0)?
  assert output.stdout == "cleanup 27\nfinal 27\n", output.stdout
}

test test_scope_root_indexes_read_current_values_without_reordering_effectful_keys { |ctx|
  let output = test.expect(ctx, r"""
var items: List[Int] = [10, 20]
var table: Map[Str, Int] = {}
var index = 1
var key = "value"
proc replacing_key() -> Int {
  items[1] = 99
  index
}
let outer = env.get_or("XSH_CANONICAL_SLOT_INDEX", "absent")?
env ({XSH_CANONICAL_SLOT_INDEX: "inner"}) {
  items += [30]
  table["value"] = 29
  assert items[index] == 20 and table[key] == 29
  assert items[replacing_key()] == 20
  assert items[index] == 99
}
assert env.get_or("XSH_CANONICAL_SLOT_INDEX", "absent")? == outer
print f"{items[index]} {table[key]}"
""", status: 0)?
  assert output.stdout == "99 29\n", output.stdout
}
