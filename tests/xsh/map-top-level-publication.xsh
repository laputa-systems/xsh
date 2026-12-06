# Maps and sets held in top-level variables and grown in a loop keep value
# semantics at every reader, and their growth stays linear like a procedure's.
# A set grown with `add` in a procedure is linear too.

type ExecutionStats = {alloc_bytes: Int, peak_bytes: Int}
type RuntimeReport = {execution: ExecutionStats}

test test_top_level_map_growth_reaches_every_reader_and_keeps_copies { |ctx|
  for form in ["table = table.set(f\"k{index}\", index)", "table[f\"k{index}\"] = index"] {
    let output = test.expect(
      ctx,
      r"""var table: Map[Str, Int] = {}
pure count() -> Int { table.len() }
proc grow(value: Int) { table = table.set(f"g{value}", value) }
defer { print f"defer {table.len()} {count()}" }
let reader = count
let empty = table
var before: Map[Str, Int] = {}
var index = 0
while index < 40 {
  FORM
  if index == 30 {
    before = table
  }
  index += 1
}
let copy = table
print f"grow {table.len()} {count()} {reader()} {copy.len()} {empty.len()} {before.len()} {"k31" in before}"
before = before.set("only-before", 1)
table = table.set("only-table", 2)
print f"split {table.len()} {before.len()} {"only-before" in table} {"only-table" in before} {copy.len()}"
let piped = [1, 2] |> map { |n| table.len() + n } |> collect()
let comprehended = [table.len() + n for n in [1, 2]]
print f"readers {piped[0]} {piped[1]} {comprehended[0]} {comprehended[1]}"
while index < 50 {
  FORM
  grow(index)
  table = table.set(f"c{index}", count())
  index += 1
}
print f"interleaved {table.len()} {count()} {table.get("c49")?} {table.get("g49")?}"
run echo ${table.len()}
""".replace("FORM", with: form),
      status: 0,
    )?
    assert output.stdout == """grow 40 40 40 40 0 31 false
split 41 32 false false 40
readers 42 43 42 43
interleaved 71 71 70 49
71
defer 71 71
""", f"{form}: {output.stdout}"
  }
}

test test_top_level_map_alias_then_mutate_either_side { |ctx|
  let output = test.expect(
    ctx,
    r"""var table: Map[Str, Int] = {}
var alias: Map[Str, Int] = {}
var index = 0
while index < 20 {
  table[f"k{index}"] = index
  if index == 9 {
    alias = table
    alias["k0"] = 100
    alias = alias.set("a", 1)
  }
  if index == 14 {
    alias = table
    table["k0"] = 200
    table = table.set("t", 2)
  }
  index += 1
}
print f"{table.len()} {table.get("k0")?} {"a" in table} {alias.len()} {alias.get("k0")?} {"t" in alias}"
""",
    status: 0,
  )?
  assert output.stdout == "21 200 false 15 0 false\n", output.stdout
}

test test_top_level_map_growth_is_visible_to_conditions_callees_and_stream_pulls { |ctx|
  let output = test.expect(
    ctx,
    r"""var table: Map[Int, Int] = {}
pure count() -> Int { table.len() }
pure has(key: Int) -> Bool { key in table }
while count() < 30 {
  table = table.set(count(), count() * 2)
  if !has(count() - 1) {
    print "missing"
  }
}
stream sizes() [] -> Stream[Int] {
  var pulled = 0
  while pulled < 5 {
    yield table.len()
    pulled += 1
  }
}
for size in sizes() {
  table[size] = size
}
print f"{table.len()} {table.get(29)?} {table.get(34)?}"
""",
    status: 0,
  )?
  assert output.stdout == "35 58 34\n", output.stdout
}

test test_top_level_map_failed_assignment_keeps_the_entries_before_it { |ctx|
  for form in ["table = table.set(f\"k{index}\", index / (50 - index))", "table[f\"k{index}\"] = index / (50 - index)"] {
    let output = test.expect(
      ctx,
      r"""var table: Map[Str, Int] = {}
defer { print f"defer {table.len()} {"k49" in table} {"k50" in table}" }
var index = 0
while index < 60 {
  FORM
  index += 1
}
""".replace("FORM", with: form),
      status: 3,
      stderr: ["division-by-zero"],
    )?
    assert output.stdout == "defer 50 true false\n", f"{form}: {output.stdout}"
  }
}

test test_top_level_map_growth_is_published_before_a_signal_hook_runs { |ctx|
  let output = test.expect(
    ctx,
    r"""var table: Map[Str, Int] = {}
var index = 0
while index < 40 {
  table = table.set(f"k{index}", index)
  index += 1
}
on USR1 [process] {
  print f"hook {table.len()}"
  exit 0
}
while index < 60 {
  table[f"k{index}"] = index
  if index == 50 {
    run sh -c r"kill -USR1 $PPID; sleep 5"
  }
  index += 1
}
print "unreachable"
""",
    status: 0,
  )?
  assert output.stdout == "hook 40\n", output.stdout
}

test test_top_level_map_assignment_that_escapes_a_context_scope_keeps_the_map { |ctx|
  for form in ["table = table.set(\"live\", live)", "table[\"live\"] = live"] {
    let output = test.expect(
      ctx,
      r"""stream rows() [] -> Stream[Int] { yield 1 }
var table: Map[Str, Any] = {}
defer { print f"defer {table.len()}" }
var index = 0
while index < 40 {
  table = table.set(f"k{index}", index)
  index += 1
}
let ignored = env ({XSH_MAP_SCOPE: "inner"}) {
  let live: Any = rows()
  FORM
  7
}
""".replace("FORM", with: form),
      status: 3,
      stderr: ["context-scope-escape"],
    )?
    assert output.stdout == "defer 40\n", f"{form}: {output.stdout}"
  }
}

test test_top_level_map_keeps_one_owner_for_resources { |ctx|
  test.expect(ctx, r"""var roots: Map[Str, FsRoot] = {}
var streams: Map[Str, Stream[Int]] = {}
stream values() [] -> Stream[Int] { yield 17 }
var index = 0
while index < 20 {
  if true {
    let root = fs.tempdir()?
    roots = roots.set(f"r{index}", root)
  }
  if true {
    let s = values()
    streams[f"s{index}"] = s
  }
  index += 1
}
let snapshot = roots
if true {
  let root = fs.tempdir()?
  roots["late"] = root
}
roots.get("r0")?.write(p"done", "first")?
roots.get("late")?.write(p"done", "late")?
assert snapshot.len() == 20
assert snapshot.get("r0")?.read_text(p"done")? == "first"
assert roots.get("late")?.read_text(p"done")? == "late"
for n in streams.get("s19")? { assert n == 17 }
assert streams.len() == 20
""", status: 0)?
}

test test_top_level_nested_maps_and_records { |ctx|
  let output = test.expect(
    ctx,
    r"""type Row = {name: Str, n: Int}
type State = {seen: Map[Str, Int], total: Int}
var rows: Map[Str, Row] = {}
var state: State = {seen: {}, total: 0}
var index = 0
var before: Map[Str, Row] = {}
while index < 20 {
  rows[f"r{index}"] = {name: f"row {index}", n: index}
  rows = rows.set(f"s{index}", {name: "set", n: index * 2})
  state.seen[f"k{index}"] = index
  state.total += index
  if index == 10 {
    before = rows
    rows["r0"].n = 99
  }
  index += 1
}
print f"{rows.len()} {rows.get("r0")?.n} {before.get("r0")?.n} {before.len()} {rows.get("s19")?.n} {state.seen.len()} {state.total}"
""",
    status: 0,
  )?
  assert output.stdout == "40 99 0 22 38 20 190\n", output.stdout
}

test test_top_level_set_growth_keeps_copies { |ctx|
  let output = test.expect(
    ctx,
    r"""var seen: Set[Str] = set.empty()
pure count() -> Int { seen.len() }
var before: Set[Str] = set.empty()
var index = 0
while index < 40 {
  seen = seen.add(f"w{index % 30}")
  if index == 20 {
    before = seen
  }
  index += 1
}
before = before.add("only-before")
print f"{seen.len()} {count()} {before.len()} {"only-before" in seen} {"w25" in before}"
""",
    status: 0,
  )?
  assert output.stdout == "30 30 22 false false\n", output.stdout
}

proc measure_growth(ctx: TestContext, name: Str, source: Str) [fs, process, error] {
  let root = test.temp_dir(ctx, name: name)?
  let allocated = collect {
    for size in [1000, 4000] {
      let script = fp"{root}/loop.xsh"
      script.write(source.replace("SIZE", with: f"{size}"))
      let report = fp"{root}/report.json"
      let output = run.capture --text "xsht" "runtime-stats" "--json" $report $script
      assert output.status.exited_with(0), f"{name}: {output.stderr}"
      assert output.stdout == f"{size}\n", f"{name}: {output.stdout}"
      let parsed = json.decode(report.read_text()?)?.require(RuntimeReport)?
      yield parsed.execution.alloc_bytes
    }
  }
  assert allocated[1] < allocated[0] * 8, f"{name}: 4x the iterations allocated {allocated[1]} vs {allocated[0]} bytes"
}

const GROWTH_PRELUDE = r"""enum Kind { Small, Large }
pure label(n: Int) -> Str { f"  key {n}  " }
pure kind(n: Int) -> Kind { if n % 2 == 0 { .Small } else { .Large } }
var table: Map[Str, Int] = {}
var seen: Set[Str] = set.empty()
var hits = 0
"""

test test_top_level_map_and_set_growth_is_linear { |ctx|
  for form in [
    {name: "set", body: "  table = table.set(f\"k{i}\", i)", report: "table.len()"},
    {name: "index", body: "  table[f\"k{i}\"] = i", report: "table.len()"},
    {name: "add", body: "  seen = seen.add(f\"k{i}\")", report: "seen.len()"},
    {name: "mixed", body: r"""  let key = label(i).trim()
  match kind(i) {
    Small => { table = table.set(key, i) }
    Large => { table[key] = i * 2 }
  }
  if key in table and table.get(key)? >= i {
    hits += 1
  }""", report: "hits"},
  ] {
    measure_growth(ctx, form.name, GROWTH_PRELUDE + "for i in range(SIZE) {\n" + form.body + "\n}\nprint (" + form.report + ")\n")
  }
  measure_growth(ctx, "procedure-add", r"""proc build(n: Int) -> Int {
  var seen: Set[Str] = set.empty()
  for i in range(n) {
    seen = seen.add(f"k{i}")
  }
  seen.len()
}
print (build(SIZE))
""")
}

test test_top_level_map_and_set_writes_from_arguments_keep_their_order { |ctx|
  let output = test.expect(
    ctx,
    r"""var table: Map[Str, Int] = {}
var seen: Set[Int] = set.empty()
proc bump(value: Int) -> Int {
  table = table.set(f"side{value}", value)
  seen = seen.add(value + 1000)
  value
}
var index = 0
while index < 10 {
  table = table.set(f"x{index}", bump(index))
  seen = seen.add(bump(index))
  table[f"y{index}"] = bump(index)
  index += 1
}
print f"{table.len()} {"side9" in table} {"x9" in table} {seen.len()} {1009 in seen}"
""",
    status: 0,
  )?
  assert output.stdout == "30 true true 20 true\n", output.stdout
}
