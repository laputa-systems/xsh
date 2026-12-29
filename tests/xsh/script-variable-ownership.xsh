# A script variable has one value, which its binding owns: collections grown or
# threaded through calls are changed in place, wherever the code that does it
# runs, and every earlier holder keeps what it had. The forced frame route
# never changes a value in place, so allocation is measured on the default one.

type ExecutionStats = {alloc_bytes: Int}
type RuntimeReport = {execution: ExecutionStats}
type Sample = {bytes: Int, output: Str}

const INVENTORY = r"""type Row = {id: Int, kind: Str, label: Str, value: Int}
type Item = {id: Int, kind: Str, label: Str, score: Int}

pure score(kind: Str, value: Int) -> Int {
  match kind {
    "alpha" => value * 2
    "beta" => value + 100
    else => value
  }
}

pure digest(items: List[Item]) -> Str {
  hash.sha256(bytes.from_text([f"{item.id}:{item.kind}:{item.label}:{item.score}" for item in items].join("\n"))).hex()
}

let kinds = ["alpha", "beta", "gamma"]
let rows = [Row(id: i, kind: kinds[i % 3], label: f"  row {i}  ", value: i * 7 % 101) for i in range(SIZE)]
var items: List[Item] = []
var midway: List[Item] = []

proc add(row: Row) {
  let label = row.label.trim()
  let points = score(row.kind, row.value)
  match row.kind {
    "alpha" => { items = items.push({id: row.id, kind: row.kind, label: label, score: points}) }
    "beta" => { items += [{id: row.id, kind: row.kind, label: label, score: points}] }
    else => { items = items + [{id: row.id, kind: row.kind, label: label, score: points}] }
  }
  if row.id == SIZE / 2 { midway = items }
}
"""

const INVENTORY_LOOP = r"""for row in rows {
  let label = row.label.trim()
  let points = score(row.kind, row.value)
  if points % 2 == 0 {
    items = items.push({id: row.id, kind: row.kind, label: label, score: points})
  } else {
    match row.kind {
      "alpha" => { items = items.push({id: row.id, kind: row.kind, label: label, score: points}) }
      else => { items += [{id: row.id, kind: row.kind, label: label, score: points}] }
    }
  }
  if row.id == SIZE / 2 { midway = items }
}
"""

const INVENTORY_REPORT = r"""
print f"{items.len()} {midway.len()} {digest(items)} {digest(midway)}"
"""

const THREADED = r"""type State = {n: Int, items: List[Int], names: Map[Int]}

pure add(state: State, i: Int) -> State {
  var next = state
  next.items += [i]
  next.n += 1
  next
}

pure add_name(state: State, i: Int) -> State {
  var next = state
  next.names[f"k{i}"] = i
  next.n += 1
  next
}

pure inner(state: State, i: Int) -> State {
  add(state, i)
}

var state = State(n: 0, items: [], names: {})
for i in range(SIZE) { state = STEP(state, i) }
print f"{state.n} {state.items.len()} {state.names.len()}"
"""

const APPENDED = r"""pure appended(xs: List[Int], n: Int) -> List[Int] {
  var ys = xs
  ys += [n]
  ys
}
pure checked(xs: List[Int], n: Int) -> Result[List[Int]] {
  var ys = xs
  ys += [n]
  return Err(error.failure("refused")) when n == 3
  Ok(ys)
}
var xs = [i for i in range(20)]
"""

proc sample(ctx: TestContext, name: Str, source: Str, size: Int) [fs, process, error] -> Result[Sample] {
  let root = test.temp_dir(ctx, name: f"{name}-{size}")?
  let script = fp"{root}/main.xsh"
  let report = fp"{root}/report.json"
  script.write(source.replace("SIZE", with: f"{size}"))
  let output = run.capture --text env -u XSH_INTERNAL_TEST_FORCE_FRAMES xsht runtime-stats --json $report $script
  assert output.status.exited_with(0), f"{name}: {output.stderr}"
  let parsed = json.decode(report.read_text()?)?.require(RuntimeReport)?
  Ok({bytes: parsed.execution.alloc_bytes, output: output.stdout})
}

pure points(i: Int) -> Int {
  let value = i * 7 % 101
  return value * 2 when i % 3 == 0
  return value + 100 when i % 3 == 1
  value
}

pure inventory_digest(count: Int) -> Str {
  let kinds = ["alpha", "beta", "gamma"]
  let lines = [f"{i}:{kinds[i % 3]}:row {i}:{points(i)}" for i in range(count)]
  hash.sha256(bytes.from_text(lines.join("\n"))).hex()
}

# Twice the rows may add at most two and a half times what the step before
# them added; copying on every row adds four times.
proc check_linear(name: Str, samples: List[Sample]) {
  let first = samples[1].bytes - samples[0].bytes
  let second = samples[2].bytes - samples[1].bytes
  assert second * 2 <= first * 5, f"{name}: 2000 to 4000 rows allocated {first} more bytes, 4000 to 8000 rows {second}"
}

test test_inventory_building_allocates_linearly_in_every_form { |ctx|
  let forms = [
    {name: "top-level", body: INVENTORY_LOOP},
    {name: "procedure", body: "proc build() {\n" + INVENTORY_LOOP + "}\nbuild()\n"},
    {name: "procedure-per-row", body: "for row in rows { add(row) }\n"},
    {name: "callback", body: "rows |> each { |row| add(row) }\n"},
    {
      name: "stream",
      body: r"""stream produce() [] -> Stream[Row] { for row in rows { yield row } }
for row in produce() { add(row) }
""",
    },
    {
      name: "producer",
      body: r"""stream produce() [error] -> Stream[Int] {
  for row in rows {
    add(row)
    yield items.len()
  }
}
var sizes: List[Int] = []
for size in produce() { sizes = sizes.push(size) }
assert sizes == [n + 1 for n in range(SIZE)]
""",
    },
  ]
  for form in forms {
    let source = INVENTORY + form.body + INVENTORY_REPORT
    let samples = [sample(ctx, form.name, source, size)? for size in [2000, 4000, 8000]]
    for entry in [{size: 2000, at: 0}, {size: 4000, at: 1}, {size: 8000, at: 2}] {
      let midway = entry.size / 2 + 1
      let expected = f"{entry.size} {midway} {inventory_digest(entry.size)} {inventory_digest(midway)}\n"
      assert samples[entry.at].output == expected, f"{form.name}: {samples[entry.at].output}"
    }
    check_linear(form.name, samples)
  }
}

test test_a_script_state_threaded_through_a_function_allocates_linearly { |ctx|
  for step in ["add", "add_name", "inner"] {
    let samples = [sample(ctx, step, THREADED.replace("STEP", with: step), size)? for size in [2000, 4000, 8000]]
    let named = step == "add_name"
    for entry in [{size: 2000, at: 0}, {size: 4000, at: 1}, {size: 8000, at: 2}] {
      let expected = f"{entry.size} {if named { 0 } else { entry.size }} {if named { entry.size } else { 0 }}\n"
      assert samples[entry.at].output == expected, f"{step}: {samples[entry.at].output}"
    }
    check_linear(step, samples)
  }
}

test test_earlier_holders_of_a_threaded_script_value_keep_theirs { |ctx|
  let output = test.expect(ctx, APPENDED + r"""let before = xs
var held = [xs]
for n in range(30) {
  xs = appended(xs, n)
  if n == 9 { held += [xs] }
  xs = appended(xs, xs.len())
}
var other = xs
other = appended(other, 1)
for n in range(3) {
  var local = [n]
  let first = local
  local = appended(local, n + 1)
  print f"local {json.encode(first)?} {json.encode(local)?}"
}
print f"{before.len()} {held[0].len()} {held[1].len()} {xs.len()} {other.len()} {json.encode(xs[20..24])?}"
""", status: 0)
  assert output.stdout == """local [0] [0,1]
local [1] [1,2]
local [2] [2,3]
20 20 39 80 81 [0,21,1,23]
""", output.stdout
}

test test_a_failed_call_leaves_the_script_value_to_its_readers { |ctx|
  let readers = [
    {
      body: r"""defer { print f"defer {xs.len()} {xs[-1]}" }
for n in range(5) { xs = checked(xs, n)? }
""",
      status: 3,
      stdout: "defer 23 2\n",
    },
    {
      body: r"""proc report() { print f"report {xs.len()}" }
defer { report() }
for n in range(5) { xs = checked(xs, n)? }
""",
      status: 3,
      stdout: "report 23\n",
    },
    {
      body: r"""for n in range(5) {
  let result: Result[Unit] = try { xs = checked(xs, n)? }
  print f"{result is Err(_)} {xs.len()}"
}
""",
      status: 0,
      stdout: "false 21\nfalse 22\nfalse 23\ntrue 23\nfalse 24\n",
    },
    {
      body: r"""for n in range(5) { xs = appended(xs, if n == 2 { break } else { n }) }
print f"{xs.len()}"
""",
      status: 0,
      stdout: "22\n",
    },
    {
      body: r"""for n in range(5) { xs = checked(xs, n) ?? xs }
print f"{xs.len()}"
""",
      status: 0,
      stdout: "24\n",
    },
  ]
  for reader in readers {
    let output = test.expect(ctx, APPENDED + reader.body, status: reader.status)
    assert output.stdout == reader.stdout, f"{reader.body}: {output.stdout}"
  }
}

test test_a_callee_reads_the_script_value_it_is_handed { |ctx|
  let output = test.expect(ctx, r"""var xs: List[Int] = [7]
pure seen() -> Int { xs.len() }
pure appended(ys: List[Int], n: Int) -> List[Int] {
  var next = ys
  next += [n * 100 + seen()]
  next
}
for n in range(3) { xs = appended(xs, n) }
print json.encode(xs)?
""", status: 0)
  assert output.stdout == "[7,1,102,203]\n", output.stdout
}

test test_captured_growth_reaches_every_caller_and_keeps_copies { |ctx|
  let output = test.expect(ctx, r"""var items: List[Int] = []
var table: Map[Str, Int] = {}
var copies: List[List[Int]] = []
pure count() -> Int { items.len() }
proc grow(n: Int) {
  let before = items
  items = items.push(n)
  table[f"k{n}"] = count()
  assert before.len() + 1 == items.len()
}
proc nested(depth: Int) {
  items += [depth]
  if depth > 0 { nested(depth - 1) }
  items += [-depth]
}
proc failing() [error] -> Result[Unit] {
  items += [500]
  Err(error.failure("late"))
}
for n in range(4) {
  grow(n)
  items = items.push(n * 10)
  if n == 1 { copies += [items] }
}
nested(2)
let failed = failing()
print f"{json.encode(items)?} {json.encode(table)?} {json.encode(copies)?} {failed is Err(_)} {count()}"
""", status: 0)
  assert output.stdout == r"""[0,0,1,10,2,20,3,30,2,1,0,0,-1,-2,500] {"k0":1,"k1":3,"k2":5,"k3":7} [[0,0,1,10]] true 15
""", output.stdout
}

test test_a_cancelled_stream_reads_what_its_consumer_just_captured { |ctx|
  let output = test.expect(ctx, r"""var log: List[Str] = []
stream numbers() [] -> Stream[Int] {
  defer { log += [f"closed after {log.len()}"] }
  for n in range(10) {
    log += [f"make {n}"]
    yield n
  }
}
proc take_two() {
  for n in numbers() {
    log += [f"use {n}"]
    if n == 1 { break }
  }
  log += ["left"]
}
take_two()
print log.join(", ")
""", status: 0)
  assert output.stdout == "make 0, use 0, make 1, use 1, closed after 4, left\n", output.stdout
}

test test_a_cancelled_inner_stream_keeps_its_deferred_write { |ctx|
  let output = test.expect(ctx, r"""pure ln(v: List[Int]) -> Int { v.len() }
var fuel = 13
var la: List[Int] = [5, 0, 8]
var lb: List[Int] = [5]
var cn: Int = 1
stream nested(a: List[Int], k: Int) -> Stream[Int] {
  fuel -= 1
  return when fuel < 0
  defer { la += [706] }
  for item in nested(la, 0) {
    yield item
    break when item in a
  }
  yield k
}
cn = ln(nested(lb, 2) |> collect())
print json.encode(la)?
""", status: 0)
  assert output.stdout == "[5,0,8,706,706,706,706,706,706,706,706,706,706,706,706,706]\n", output.stdout
}
