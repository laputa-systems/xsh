type CpuTime = {execution_exclusive: Int}
type GrowthReport = {cpu_time_ns: CpuTime}
type PeakExecution = {peak_bytes: Int}
type PeakReport = {execution: PeakExecution}
type Element = {name: Str, ty: Str, item: Str, head: Str}

const ELEMENTS: List[Element] = [
  {name: "int", ty: "List[Int]", item: "i", head: ""},
  {name: "str", ty: "List[Str]", item: "\"s\"", head: ""},
  {name: "record", ty: "List[Item]", item: "{k: i, name: \"n\"}", head: "type Item = {k: Int, name: Str}\n"},
]

const ERASED_PRELUDE = r"""proc count(xs: List[Int]) [] -> Int { xs.len() }
let f: Proc = count
"""

const HIDDEN_ROOT = r"""type Item = {k: Int, name: Str}
proc hold() [fs, error] -> Result[Bool] {
  let rows: List[Item] = [{k: j, name: "n"} for j in range(100)]
  var holder = {rows: rows, n: 0}
  for i in range(3) { holder = {...holder, n: i} }
  var kept_at = p"."
  {
    let root = fs.tempdir()?
    kept_at = root.host_path()?
    WIDEN
    var local = holder.rows
    local[3] = item
    holder = {...holder, rows: local}
  }
  assert holder.rows[3].k == -1
  Ok(kept_at.exists()?)
}
assert hold()?
print "kept"
"""

proc execution_cpu(ctx: TestContext, name: Str, source: Str, size: Int) [fs, process, error] -> Result[Int] {
  let root = test.temp_dir(ctx, name: f"{name}-{size}")?
  let script = fp"{root}/main.xsh"
  script.write(source.replace("SIZE", with: f"{size}"))
  let report = fp"{root}/report.json"
  let output = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert output.status.exited_with(0), f"{name}: {output.stderr}"
  assert output.stdout == f"{size}\n", f"{name}: {output.stdout}"
  Ok(json.decode(report.read_text()?)?.require(GrowthReport)?.cpu_time_ns.execution_exclusive)
}

proc fastest_cpu(ctx: TestContext, name: Str, source: Str, size: Int) [fs, process, error] -> Result[Int] {
  let runs = [execution_cpu(ctx, f"{name}-{attempt}", source, size)? for attempt in range(3)]
  Ok((runs |> min()) ?? 0)
}

proc check_linear(ctx: TestContext, name: Str, source: Str) [fs, process, error] {
  let small = fastest_cpu(ctx, name, source, 1500)?
  let large = fastest_cpu(ctx, name, source, 6000)?
  assert large < small * 8, f"{name}: 4x the iterations took {large} ns against {small} ns"
}

pure in_procedure(head: Str, body: Str) -> Str {
  head + "proc body() -> Int {\n" + body + "}\nprint (body())\n"
}

test test_a_list_argument_that_grows_between_calls_is_checked_linearly { |ctx|
  for element in ELEMENTS {
    let head = element.head + f"pure count(xs: {element.ty}) -> Int " + "{ xs.len() }\n"
    let body = f"var xs: {element.ty} = []\nvar total = 0\nfor i in range(SIZE) " + "{\n  total += count(xs)\n" + f"  xs += [{element.item}]\n" + "}\nassert total == SIZE * (SIZE - 1) / 2\n"
    check_linear(ctx, f"{element.name}-top", head + body + "print (xs.len())\n")
    check_linear(ctx, f"{element.name}-proc", in_procedure(head, body + "xs.len()\n"))
  }
}

test test_reassigning_a_holder_of_a_record_list_is_linear { |ctx|
  let head = "type Item = {k: Int, name: Str}\n"
  let body = r"""let rs: List[Item] = [{k: j, name: "n"} for j in range(SIZE)]
var o = {items: rs, n: 0}
for i in range(SIZE) { o = {...o, n: i} }
assert o.n == SIZE - 1
"""
  check_linear(ctx, "reassign-top", head + body + "print (o.items.len())\n")
  check_linear(ctx, "reassign-proc", in_procedure(head, body + "o.items.len()\n"))
  let nested = r"""let rs = [[j, j + 1] for j in range(SIZE)]
var o = {items: rs, n: 0}
for i in range(SIZE) { o = {...o, n: i} }
assert o.items[SIZE - 1] == [SIZE - 1, SIZE]
"""
  check_linear(ctx, "nested-top", nested + "print (o.items.len())\n")
  check_linear(ctx, "nested-proc", in_procedure("", nested + "o.items.len()\n"))
}

test test_appending_to_a_record_list_binding_is_linear { |ctx|
  let head = "type Item = {k: Int, name: Str}\n"
  let body = r"""var rs: List[Item] = []
var o = {items: rs, n: 0}
for i in range(SIZE) {
  rs += [{k: i, name: "n"}]
  o = {...o, n: i}
}
assert rs[SIZE - 1].k == SIZE - 1
"""
  check_linear(ctx, "append-top", head + body + "print (rs.len())\n")
  check_linear(ctx, "append-proc", in_procedure(head, body + "rs.len()\n"))
}

proc expect_refused(ctx: TestContext, head: Str, body: Str, column: Int, end: Int) [fs, process, error] {
  let top = head + ERASED_PRELUDE + body + "print \"unreachable\"\n"
  let nested = head + ERASED_PRELUDE + "proc body() -> Result[Int] {\n" + body + "Ok(0)\n}\nlet _ = body()?\nprint \"unreachable\"\n"
  for program in [top, nested] {
    let output = test.expect(ctx, program, status: 3)?
    let lines = program.split("\n")
    let line = [index for index in range(lines.len()) if "REFUSED" in lines[index]][0] + 1
    assert output.stdout == "", output.stdout
    assert "type-error: lowered call expected List[Int], found List" in output.stderr, output.stderr
    assert f":{line}:{column}-{line}:{end}" in output.stderr, output.stderr
  }
}

test test_an_erased_call_refuses_an_item_appended_after_acceptance { |ctx|
  expect_refused(ctx, "", r"""var xs: List[Any] = []
var total = 0
for i in range(80) {
  total += f.call(xs)?.require(Int)? # REFUSED
  xs += [if i == 70 { "s" } else { i }]
}
""", 12, 22)
}

test test_an_erased_call_refuses_a_list_rewritten_after_acceptance { |ctx|
  expect_refused(ctx, "", r"""var xs: List[Any] = [i for i in range(80)]
assert f.call(xs)?.require(Int)? == 80
xs[3] = "s"
xs += [1]
let n = f.call(xs)?.require(Int)? # REFUSED
""", 9, 19)
}

test test_an_erased_call_refuses_an_alias_rewritten_after_acceptance { |ctx|
  expect_refused(ctx, "", r"""var xs: List[Any] = [i for i in range(80)]
assert f.call(xs)?.require(Int)? == 80
var ys = xs
ys += [2]
assert f.call(ys)?.require(Int)? == 81
ys[0] = "s"
ys += [3]
assert f.call(xs)?.require(Int)? == 80
let n = f.call(ys)?.require(Int)? # REFUSED
""", 9, 19)
}

test test_an_erased_call_refuses_a_list_replaced_through_any { |ctx|
  expect_refused(ctx, "", r"""var xs: List[Any] = [i for i in range(80)]
assert f.call(xs)?.require(Int)? == 80
var built: List[Any] = [i for i in range(80)]
built += ["s"]
let raw: Any = built
xs = raw.require(List[Any])?
xs += [1]
let n = f.call(xs)?.require(Int)? # REFUSED
""", 9, 19)
}

test test_an_erased_call_refuses_a_list_grown_by_a_module { |ctx|
  let root = test.temp_dir(ctx, name: "grown-lists")?
  fp"{root}/lists.xsh".write(r"""##! Grow fixture.

## Append a string to a copy of the list.
export pure grow(items: List[Any]) -> List[Any] {
  var grown = items
  grown += ["s"]
  grown
}
""")
  expect_refused(ctx, "type Lists = module { export pure grow(items: List[Any]) -> List[Any] }\n", r"""let lists = module.load(p"ROOT/lists.xsh")?.require(Lists)?
var xs: List[Any] = [i for i in range(80)]
assert f.call(xs)?.require(Int)? == 80
xs = lists.grow(xs)
let n = f.call(xs)?.require(Int)? # REFUSED
""".replace("ROOT", with: root.display()), 9, 19)
}

test test_a_record_list_keeps_a_resource_in_a_wider_record { |ctx|
  for widen in [
    "let wide = {k: -1, name: \"wide\", root: root}\n    let item: Item = wide",
    "let raw: Any = {k: -1, name: \"wide\", root: root}\n    let item = raw.require(Item)?",
  ] {
    let output = test.expect(ctx, HIDDEN_ROOT.replace("WIDEN", with: widen), status: 0)?
    assert output.stdout == "kept\n", output.stdout
  }
}

test test_a_record_list_publishes_its_views_detached { |ctx|
  let dir = test.temp_dir(ctx, name: "record-view-retention")?
  let script = fp"{dir}/rows.xsh"
  script.write(r"""type Row = {name: Str, n: Int}
var rows: List[Row] = [{name: "seed", n: j} for j in range(100)]
var o = {rows: rows, n: 0}
for i in range(300) {
  let chunk = bytes.zero(1048576)?.utf8()?
  rows += [{name: chunk[0..16], n: i}]
  o = {...o, rows: rows, n: i}
}
assert o.rows.len() == 400
""")
  let report = fp"{dir}/stats.json"
  let result = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert result.status.exited_with(0), result.stderr
  let peak = json.decode(report.read_text()?)?.require(PeakReport)?.execution.peak_bytes
  assert peak < 8 * 1048576, f"300 sixteen-byte names kept {peak} bytes live"
}
