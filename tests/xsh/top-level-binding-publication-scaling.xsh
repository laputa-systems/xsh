type ExecutionStats = {alloc_bytes: Int}
type RuntimeReport = {execution: ExecutionStats}
type LoopBody = {name: Str, body: Str}
type LoopCost = {bytes: Int, output: Str}

const LOOP_PRELUDE = r"""type Row = {name: Str, n: Int}
pure double(n: Int) -> Int { n * 2 + 1 }
var items: List[Str] = []
var nums: List[Int] = []
var rows: List[Row] = []
var table: Map[Str, Int] = {}
var maps: List[Map[Str, Int]] = []
pure count() -> Int { nums.len() }
var index = 0
"""

const LOOP_REPORT = r"""print f"{items.len()} {nums.len()} {rows.len()} {table.len()} {maps.len()}"
"""

const LOOP_BODIES: List[LoopBody] = [
  {name: "transformation", body: r"""  let line = f"  row {index}  "
  items = items.push(line.trim())"""},
  {name: "call", body: r"""  nums += [double(index)]"""},
  {name: "branch", body: r"""  if index % 2 == 0 {
    nums = nums.push(double(index))
  } else {
    nums = nums + [index]
  }"""},
  {name: "match", body: r"""  match index % 3 {
    0 => { items = items.push("zero") }
    1 => { items = items.push("one") }
    else => { items = items.push("two") }
  }"""},
  {name: "print", body: r"""  print f"{index} {items.len()}"
  items = items.push(f"p{index}")"""},
  {name: "record", body: r"""  rows = rows.push({name: f"r{index}", n: double(index)})"""},
  {name: "map", body: r"""  maps = maps.push({[f"k{index}"]: double(index)})"""},
  {name: "reader", body: r"""  nums = nums.push(count())"""},
]

proc loop_allocation(ctx: TestContext, name: Str, body: Str, size: Int) [fs, process, error] -> Result[LoopCost] {
  let root = test.temp_dir(ctx, name: f"{name}-{size}")?
  let script = fp"{root}/main.xsh"
  script.write(LOOP_PRELUDE + f"while index < {size} " + "{\n" + body + "\n  index += 1\n}\n" + LOOP_REPORT)
  let report = fp"{root}/report.json"
  let output = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert output.status.exited_with(0), f"{name}: {output.stderr}"
  let parsed = json.decode(report.read_text()?)?.require(RuntimeReport)?
  Ok({bytes: parsed.execution.alloc_bytes, output: output.stdout})
}

test test_top_level_loops_that_publish_bindings_allocate_linearly { |ctx|
  for form in LOOP_BODIES {
    let small = loop_allocation(ctx, form.name, form.body, 4000)?
    let large = loop_allocation(ctx, form.name, form.body, 16000)?
    assert small.output != large.output, f"{form.name}: {small.output}"
    assert large.bytes < small.bytes * 8, f"{form.name}: 4x the iterations allocated {large.bytes} bytes against {small.bytes}"
  }
}

test test_top_level_collections_built_in_a_loop_reach_their_readers { |ctx|
  let output = test.expect(ctx, LOOP_PRELUDE + r"""var copies: List[List[Int]] = []
while index < 12 {
  let line = f"  row {index}  "
  items = items.push(line.trim())
  match index % 3 {
    0 => { nums = nums.push(count()) }
    1 => { nums += [double(index)] }
    else => { nums = nums + [index] }
  }
  rows = rows.push({name: line.trim(), n: count()})
  table = table.set(f"k{index}", count())
  maps = maps.push({[line.trim()]: count()})
  if index % 4 == 0 {
    copies = copies.push(nums)
  }
  index += 1
}
print f"{items[11]} {nums[3]} {nums[6]} {nums[10]} {rows[11].n} {table["k11"]} {maps[11]["row 11"]} {count()}"
print f"{copies.len()} {copies[1].len()} {copies[1][4]} {copies[2].len()}"
""" + LOOP_REPORT, status: 0)?
  assert output.stdout == """row 11 3 6 21 12 12 12 12
3 5 9 9
12 12 12 12 12
""", output.stdout
}
