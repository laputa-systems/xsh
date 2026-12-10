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

pure in_procedure(source: Str) -> Str {
  let lines = source.trim().split("\n")
  let types = [line for line in lines if line.starts_with("type ")]
  let body = [line for line in lines[0..lines.len() - 1] if !line.starts_with("type ")]
  let result = lines[-1].replace(r"print ${", with: "").replace("}", with: "")
  let header = if types.is_empty() { "" } else { types.join("\n") + "\n" }
  header + "proc body() -> Int {\n  " + body.join("\n  ") + "\n  " + result + "\n}\n" + r"print ${body()}" + "\n"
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
