const FIELD_ALIASING = r"""let base = [1, 2, 3]
var o = {items: base, n: 0}
var read = o.items
read += [4]
read[0] = 9
assert o.items == [1, 2, 3]
assert base == [1, 2, 3]
let kept = o.items
o.items += [5]
o.items[1] = 7
assert kept == [1, 2, 3]
assert o.items == [1, 7, 3, 5]
assert read == [9, 2, 3, 4]
var copy = o
copy.items[0] = 0
assert o.items[0] == 1
assert copy.items == [0, 7, 3, 5]
print ${o.items.len()}
"""

const NESTED_ALIASING = r"""type Inner = {items: List[Int]}
type Holder = {inner: Inner, rows: List[Inner], table: Map[List[Int]], maybe: List[Int]?}
let xs = [1, 2]
var h: Holder = {inner: {items: xs}, rows: [{items: xs}, {items: [3]}], table: {a: xs}, maybe: xs}
var deep = h.inner.items
deep += [10]
var row = h.rows[0].items
row[0] = 11
var entry = h.table.get("a") ?? []
entry += [12]
var maybe = h.maybe ?? []
maybe[1] = 13
assert h.inner.items == [1, 2]
assert h.rows[0].items == [1, 2]
assert (h.table.get("a") ?? []) == [1, 2]
assert (h.maybe ?? []) == [1, 2]
h.inner.items += [4]
h.rows[1].items[0] = 5
assert xs == [1, 2]
assert deep == [1, 2, 10]
assert row == [11, 2]
assert entry == [1, 2, 12]
assert maybe == [1, 13]
assert h.inner.items == [1, 2, 4]
assert h.rows[1].items == [5]
let wrapped: Result[List[Int], Str] = Ok(h.inner.items)
var unwrapped = match wrapped { Ok(v) => v, Err(_) => [] }
unwrapped += [6]
assert h.inner.items == [1, 2, 4]
print ${unwrapped.len()}
"""

const SPREAD_LOOP = r"""let xs = [i for i in range(64)]
var o = {items: xs, n: 0}
var seen: List[Int] = []
for i in range(5) {
  o = {...o, n: i}
  seen += [o.items[i]]
  var local = o.items
  local[i] = -1
}
o.items[0] = 100
assert seen == [0, 1, 2, 3, 4]
assert xs[0] == 0
assert o.items[0] == 100
assert o.items[1] == 1
print ${o.n}
"""

const APPEND_AFTER_READ = r"""var o = {items: [0], n: 0}
var total = 0
for i in range(1, 200) {
  let before = o.items
  o.items += [i]
  total += before.len()
}
assert o.items.len() == 200
assert total == 19900
print ${total}
"""

const PAR_MAP_WORKERS = r"""let o = {items: [i for i in range(32)], n: 0}
let sums = [1, 2, 3, 4] |> par-map(jobs: 2) { |k|
  var mine = o.items
  mine += [k]
  mine[0] = k
  mine[0] + mine[mine.len() - 1] + o.items.len()
}
assert sums == [34, 36, 38, 40]
assert o.items.len() == 32
assert o.items[0] == 0
print ${sums.len()}
"""

const MODULE_MAIN = r"""type Lists = module {
  export pure grow(items: List[Int]) -> List[Int]
  export pure total(xs: List[Int]) -> Int
}
let lists = module.load(p"@ROOT@/lists.xsh")?.require(Lists)?
let box = {items: [1, 2, 3]}
let grown = {items: lists.grow(box.items)}
assert box.items == [1, 2, 3]
assert grown.items == [1, 2, 3, 4]
assert lists.total(box.items) == 6
assert lists.total(grown.items) == 10
print ${lists.total(grown.items)}
"""

const MODULE_LISTS = r"""##! Shared list fixture.

## Append one item to a copy of the list.
export pure grow(items: List[Int]) -> List[Int] {
  var grown = items
  grown += [items.len() + 1]
  grown
}

## Sum the list.
export pure total(xs: List[Int]) -> Int { xs |> fold(0) { |acc, x| acc + x } }
"""

const REPEATED_ARGUMENTS = r"""pure total(xs: List[Int]) -> Int { xs |> fold(0) { |acc, x| acc + x } }
pure positive(xs: List[UInt]) -> Int { xs.len() }
var xs = [1, 2, 3]
var seen: List[Int] = []
for i in range(4) {
  seen += [total(xs)]
  xs += [i]
  seen += [total(xs)]
  xs[0] = i
}
let o = {items: xs}
seen += [total(o.items), total(o.items)]
seen += [positive([1, 2]), positive([1, 2])]
assert seen == [6, 6, 5, 6, 7, 9, 10, 13, 14, 14, 2, 2], json.encode(seen)?
print ${seen.len()}
"""

const COMPREHENSION_ALIASING = r"""var rows = [[i for i in range(64)] for _ in range(3)]
var row = rows[1]
row[0] = -1
rows[2][1] = -2
var copy = rows
copy[0][2] = -3
assert rows[0][2] == 2
assert rows[1][0] == 0
assert rows[2][1] == -2
assert row[0] == -1
assert copy[0][2] == -3
let flat = [i for i in range(64)]
var alias = flat
alias[0] = 9
assert flat[0] == 0
var holder = {items: [i for i in range(64)], rows: [[i for i in range(8)] for _ in range(4)]}
holder.items[1] = 7
holder.rows[2][3] = 5
let kept = holder.rows[2]
holder.rows[2][3] = 6
assert kept[3] == 5
assert holder.rows[0][3] == 3
print ${rows[2][1] + alias[0] + holder.items[1] + kept[3]}
"""

const LIST_THRESHOLDS = r"""var small = [i for i in range(4)]
var small_alias = small
small_alias[0] = 9
assert small[0] == 0
assert small_alias[0] == 9
var fifteen = [i for i in range(15)]
var fifteen_alias = fifteen
fifteen_alias[0] = 7
fifteen_alias[14] = 8
assert fifteen[0] == 0
assert fifteen[14] == 14
var sixteen = [i for i in range(16)]
var sixteen_alias = sixteen
sixteen_alias[0] = 7
sixteen_alias[15] = 8
assert sixteen[0] == 0
assert sixteen[15] == 15
assert sixteen_alias[0] == 7
var literal_fifteen = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
var literal_fifteen_alias = literal_fifteen
literal_fifteen_alias[0] = 7
assert literal_fifteen[0] == 0
var literal_sixteen = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
var literal_sixteen_alias = literal_sixteen
literal_sixteen_alias[0] = 7
literal_sixteen_alias[15] = 8
assert literal_sixteen[0] == 0
assert literal_sixteen[15] == 15
let empty_list = [i for i in range(0)]
let empty_literal: List[Int] = []
assert empty_list.len() == 0
assert empty_literal.len() == 0
var empty_var = [i for i in range(0)]
empty_var += [3]
assert empty_list.len() == 0
assert empty_var == [3]
print ${small[0] + fifteen[14] + sixteen[15] + literal_fifteen[0] + literal_sixteen[15] + empty_list.len() + empty_var[0]}
"""

const COMPREHENSION_VALUE_FLOW = r"""pure build(count: Int) -> List[Int] { [i for i in range(count)] }
pure grown(xs: List[Int]) -> List[Int] {
  var local = xs
  local[0] = -1
  local += [999]
  local
}
pure read(xs: List[Int], at: Int) -> Int { xs[at] }
let xs = build(64)
let kept = xs
var copy = xs
copy[0] = 7
copy[63] = 8
assert xs[0] == 0
assert xs[63] == 63
assert kept[63] == 63
let out = grown(xs)
assert out[0] == -1
assert out[64] == 999
assert out.len() == 65
assert xs[0] == 0
assert xs.len() == 64
assert read(xs, 5) == 5
let template = build(32)
var rows = [template for _ in range(3)]
rows[1][0] = -5
rows[2] += [100]
assert rows[0][0] == 0
assert rows[1][0] == -5
assert rows[2].len() == 33
assert template[0] == 0
assert template.len() == 32
let pushed = xs.push(-9)
assert xs.len() == 64
assert pushed.len() == 65
assert pushed[64] == -9
var matrix = [[i for i in range(32)] for _ in range(2)]
var matrix_copy = matrix
matrix_copy[0][1] = -1
matrix_copy[1] += [100]
assert matrix[0][1] == 1
assert matrix[1].len() == 32
assert matrix_copy[0][1] == -1
assert matrix_copy[1].len() == 33
print ${xs[63] + template[31] + matrix[1].len() + rows[2].len() + pushed.len()}
"""

const COMPREHENSION_CONTAINERS = r"""let rows = {[f"r{i}"]: [i + j for j in range(32)] for i in range(3)}
var local = rows.get("r1") ?? []
local[0] = -1
local += [77]
assert local[0] == -1
assert local.len() == 33
assert (rows.get("r1") ?? [])[0] == 1
assert (rows.get("r1") ?? []).len() == 32
assert (rows.get("r2") ?? [])[0] == 2
let table = {first: [i for i in range(32)], second: [i for i in range(4)]}
var first = table.first
first[1] = -2
assert table.first[1] == 1
assert first[1] == -2
var second = table.second
second[1] = -3
assert table.second[1] == 1
let values = rows.values()
assert values.len() == 3
assert values[1][0] == 1
var by_name = {[f"k{i}"]: [i + j for j in range(32)] for i in range(2)}
let saved = by_name.get("k0") ?? []
by_name["k0"][0] = -9
by_name["k0"] += [99]
assert saved[0] == 0
assert saved.len() == 32
assert (by_name.get("k0") ?? [])[0] == -9
assert (by_name.get("k0") ?? []).len() == 33
assert (by_name.get("k1") ?? [])[0] == 1
print ${values.len() + table.first.len() + table.second.len() + local.len() + (rows.get("r0") ?? [])[0]}
"""

const COMPREHENSION_OBSERVERS = r"""let xs = [i for i in range(32)]
let selected = if let [first, ..rest] = xs { f"{first}:{rest.len()}" } else { "none" }
assert selected == "0:31"
let nested = match [[i for i in range(16)], [i + 100 for i in range(16)]] {
  [[head, ..tail], [second, ..]] => head + tail.len() + second,
  else => -1,
}
assert nested == 115
let want = [f"{i}" for i in range(32)].join(",")
assert json.encode(xs)? == "[" + want + "]"
var slice = xs[8..16]
slice[0] = -1
assert xs[8] == 8
assert slice.len() == 8
assert slice[0] == -1
var total = 0
for value in xs { total += value }
assert total == 496
let fetched = xs.get(7)?
assert fetched == 7
print ${total + nested + slice.len() + fetched}
"""

const RECORD_UPDATE_REPLACEMENTS = r"""var row = {items: [0], name: "a"}
row = {...row, items: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]}
let kept = row.items
var copy = row
copy.items[0] = -7
assert row.items[0] == 1
assert kept[0] == 1
assert copy.items[0] == -7
row.items = [21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36]
let second = row.items
row.items[0] = -8
assert kept[0] == 1
assert second[0] == 21
assert row.items[0] == -8
var small = {items: [1, 2, 3]}
var small_alias = small
small_alias.items[0] = 9
assert small.items[0] == 1
print ${kept[15] + second[15] + small.items[0]}
"""

const PAR_MAP_COMPREHENSION = r"""let rows = [[i for i in range(32)] for _ in range(4)]
let sums = [0, 1, 2, 3] |> par-map(jobs: 2) { |k|
  var mine = rows[k]
  mine += [k]
  mine[0] = k
  mine[0] + mine[mine.len() - 1] + rows[k].len()
}
assert sums == [32, 34, 36, 38]
assert rows[0].len() == 32
assert rows[0][0] == 0
assert rows[3][0] == 0
print ${sums.len()}
"""

const ITERATION_ALIASING = r"""let rows = [[i for i in range(64)] for _ in range(3)]
var visited = 0
for row in rows {
  var local = row
  local[0] = -1
  visited += local[0]
}
assert visited == -3
assert rows[0][0] == 0
assert rows[1][0] == 0
assert rows[2][0] == 0
let doubled = [row[1] * 2 for row in rows]
assert doubled == [2, 2, 2]
let filtered = [x for x in rows[0] if x % 8 == 0]
assert filtered == [0, 8, 16, 24, 32, 40, 48, 56]
var seen: List[Int] = []
for x in [i for i in range(32)] {
  if x % 3 == 0 { continue }
  if x > 10 { break }
  seen += [x]
}
assert seen == [1, 2, 4, 5, 7, 8, 10]
var snapshot = [i for i in range(32)]
let expected = [i for i in range(32)]
var before: List[Int] = []
for x in snapshot {
  before += [x]
  snapshot = snapshot.push(-1)
}
assert before == expected
assert snapshot.len() == 64
print ${rows[0][0] + doubled[0] + filtered.len() + seen.len() + before.len()}
"""

const ITERATION_RESOURCES = r"""proc hold() [fs, process, error] -> Result[Bool] {
  let first = spawn run sleep 30 ?
  var children: List[ProcessHandle] = [first]
  for _ in range(19) { children += [spawn run sleep 30 ?] }
  var count = 0
  for child in children {
    if child.pid > 0 { count += 1 }
  }
  {
    let root = fs.tempdir()?
    let kept = root.host_path()?
    let mark = {rows: children, n: count}
    for child in mark.rows {
      assert child.pid > 0
    }
    assert process.list()? |> any { .pid == children[0].pid }
    for child in children { child.cancel(kill_after: 0ms) }
    assert kept.exists()?
  }
  defer { for child in children { child.cancel(kill_after: 0ms) } }
  Ok(count == 20)
}
assert hold()?
print "kept"
"""

test test_iteration_over_shared_lists_keeps_value_semantics { |ctx|
  for source in [ITERATION_ALIASING, in_procedure(ITERATION_ALIASING)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "49\n", output.stdout
  }
}

test test_iteration_over_shared_lists_retains_children { |ctx|
  let output = test.expect(ctx, ITERATION_RESOURCES, status: 0)?
  assert output.stdout == "kept\n", output.stdout
}

pure in_procedure(source: Str) -> Str {
  let lines = source.trim().split("\n")
  let types = [line for line in lines if line.starts_with("type ")]
  let body = [line for line in lines[0..lines.len() - 1] if !line.starts_with("type ")]
  let result = lines[-1].replace(r"print ${", with: "").replace("}", with: "")
  let header = if types.is_empty() { "" } else { types.join("\n") + "\n" }
  header + "proc body() -> Int {\n  " + body.join("\n  ") + "\n  " + result + "\n}\n" + r"print ${body()}" + "\n"
}


test test_comprehension_lists_share_until_written { |ctx|
  for source in [COMPREHENSION_ALIASING, in_procedure(COMPREHENSION_ALIASING)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "19\n", output.stdout
  }
}

test test_comprehension_and_literal_list_thresholds { |ctx|
  for source in [LIST_THRESHOLDS, in_procedure(LIST_THRESHOLDS)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "47\n", output.stdout
  }
}

test test_comprehension_list_values_flow_through_calls { |ctx|
  let output = test.expect(ctx, COMPREHENSION_VALUE_FLOW, status: 0)?
  assert output.stdout == "224\n", output.stdout
}

test test_comprehension_list_containers_keep_value_semantics { |ctx|
  for source in [COMPREHENSION_CONTAINERS, in_procedure(COMPREHENSION_CONTAINERS)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "72\n", output.stdout
  }
}

test test_comprehension_list_observers_agree { |ctx|
  for source in [COMPREHENSION_OBSERVERS, in_procedure(COMPREHENSION_OBSERVERS)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "626\n", output.stdout
  }
}

test test_record_update_freezes_large_list_replacements { |ctx|
  for source in [RECORD_UPDATE_REPLACEMENTS, in_procedure(RECORD_UPDATE_REPLACEMENTS)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "53\n", output.stdout
  }
}

test test_par_map_workers_copy_comprehension_rows { |ctx|
  let output = test.expect(ctx, PAR_MAP_COMPREHENSION, status: 0)?
  assert output.stdout == "4\n", output.stdout
}

test test_shared_comprehension_lists_keep_assignment_and_index_rules { |ctx|
  for source in [
    "let xs = [i for i in range(32)]\nxs[0] = 1\n",
    "let xs = [i for i in range(32)]\nxs += [1]\n",
    "let row = [[i for i in range(32)] for _ in range(2)]\nrow[0][0] = 1\n",
  ] {
    let output = test.run_script(ctx, source)?
    assert ! output.success
    assert "err[" in output.stderr
  }
  for source in [
    r"""let xs = [i for i in range(32)]
print ${xs[32]}
""",
    r"""let xs = [[i for i in range(32)] for _ in range(2)]
print ${xs[1][32]}
""",
  ] {
    let output = test.run_script(ctx, source)?
    assert ! output.success
    assert "index-out-of-range" in output.stderr
  }
}

test test_field_reads_share_until_written { |ctx|
  for source in [FIELD_ALIASING, in_procedure(FIELD_ALIASING)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "4\n", output.stdout
  }
}

test test_nested_list_reads_share_until_written { |ctx|
  for source in [NESTED_ALIASING, in_procedure(NESTED_ALIASING)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "4\n", output.stdout
  }
}

test test_record_spread_keeps_list_values { |ctx|
  for source in [SPREAD_LOOP, in_procedure(SPREAD_LOOP)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "4\n", output.stdout
  }
}

test test_append_after_field_read_keeps_the_read { |ctx|
  for source in [APPEND_AFTER_READ, in_procedure(APPEND_AFTER_READ)] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "19900\n", output.stdout
  }
}

test test_splicing_a_shared_field_preserves_its_items_and_order {
  let items = [i for i in range(64)]
  let holder = {items}
  let copy = [-1, @holder.items, 64, @holder.items]
  assert copy.len() == 130
  assert copy[..66] == [-1, @items, 64]
  assert copy[66..] == holder.items
  assert holder.items == [i for i in range(64)]
}

test test_par_map_workers_copy_shared_field_lists { |ctx|
  let output = test.expect(ctx, PAR_MAP_WORKERS, status: 0)?
  assert output.stdout == "4\n", output.stdout
}

test test_module_exports_receive_shared_lists { |ctx|
  let root = test.temp_dir(ctx, name: "shared-lists")?
  fp"{root}/lists.xsh".write(MODULE_LISTS)
  let output = test.expect(ctx, MODULE_MAIN.replace("@ROOT@", with: root.display()), status: 0)?
  assert output.stdout == "10\n", output.stdout
}

type SharedListHolder = {items: List[Any], n: Int}

test test_outward_list_assignment_keeps_a_child_among_scalars {
  var holder: SharedListHolder = SharedListHolder([], 0)
  {
    let child = spawn run sleep 30 ?
    { holder = {...holder, items: [1, "two", 3.0, child, p"five"]} }
  }
  let child = holder.items[3].require(ProcessHandle)?
  defer child.cancel(kill_after: 0ms)
  assert holder.items.len() == 5
  assert process.list()? |> any .pid == child.pid, "an outward list assignment retains a child among scalars"
}

test test_repeated_list_arguments_see_each_change { |ctx|
  let output = test.expect(ctx, REPEATED_ARGUMENTS, status: 0)?
  assert output.stdout == "12\n", output.stdout
}
