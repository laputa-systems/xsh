type ExecutionStats = {alloc_bytes: Int, peak_bytes: Int}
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

proc loop_allocation(ctx: TestContext, name: Str, body: Str, size: Int, setup = "", verify = "") [fs, process, error] -> Result[LoopCost] {
  let root = test.temp_dir(ctx, name: f"{name}-{size}")?
  let script = fp"{root}/main.xsh"
  script.write(LOOP_PRELUDE + setup + "\n" + f"while index < {size} " + "{\n" + body + "\n  index += 1\n}\n" + LOOP_REPORT + verify)
  measure_loop(script, fp"{root}/report.json")
}

proc measure_loop(script: Path, report: Path) [fs, process, error] -> Result[LoopCost] {
  let output = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert output.status.exited_with(0), f"{script}: {output.stderr}"
  let parsed = json.decode(report.read_text()?)?.require(RuntimeReport)?
  Ok({bytes: parsed.execution.alloc_bytes, output: output.stdout})
}

pure expected_loop_output(name: Str, size: Int) -> Str {
  return f"0 0 {size} 0 0\n" when name == "record"
  return f"0 0 0 0 {size}\n" when name == "map"
  return f"0 {size} 0 0 0\n" when name == "call" or name == "reader" or name == "branch"
  let counts = f"{size} 0 0 0 0\n"
  return [f"{i} {i}" for i in range(size)].join("\n") + "\n" + counts when name == "print"
  counts
}

test test_top_level_loops_that_publish_bindings_allocate_linearly { |ctx|
  for form in LOOP_BODIES {
    let small = loop_allocation(ctx, form.name, form.body, 4000)?
    let large = loop_allocation(ctx, form.name, form.body, 16000)?
    assert small.output == expected_loop_output(form.name, 4000), form.name
    assert large.output == expected_loop_output(form.name, 16000), form.name
    assert large.bytes < small.bytes * 8, f"{form.name}: 4x the iterations allocated {large.bytes} bytes against {small.bytes}"
  }
}

test test_top_level_collections_built_in_a_loop_reach_their_readers { |ctx|
  let output = test.expect(ctx, LOOP_PRELUDE + r"""var copies: List[List[Int]] = []
while index < 1024 {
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
print f"{items[1023]} {nums[3]} {nums[6]} {nums[10]} {rows[1023].n} {table["k1023"]} {maps[1023]["row 1023"]} {count()}"
print f"{copies.len()} {copies[1].len()} {copies[1][4]} {copies[2].len()} {copies[255].len()} {copies[255][1020]}"
""" + LOOP_REPORT, status: 0)?
  assert output.stdout == """row 1023 3 6 21 1024 1024 1024 1024
256 5 9 9 1021 1020
1024 1024 1024 1024 1024
""", output.stdout
}

proc check_live_append(ctx: TestContext, setup: Str, verify: Str) [fs, process, error] {
  let body = "  nums = nums.push(index)"
  let small = loop_allocation(ctx, "small", body, 1000, setup, verify)?
  let large = loop_allocation(ctx, "large", body, 4000, setup, verify)?
  assert small.output == "0 1000 0 0 0\n", small.output
  assert large.output == "0 4000 0 0 0\n", large.output
  assert large.bytes < small.bytes * 8, f"4x the appends allocated {large.bytes} vs {small.bytes}"
}

test test_append_with_live_root { |ctx|
  check_live_append(ctx, "let root = fs.tempdir()?", r"""root.write(p"done", f"{nums.len()}")?
assert root.read_text(p"done")? == f"{nums.len()}"
""")
}

test test_append_with_live_stream { |ctx|
  check_live_append(ctx, r"""stream values() [] -> Stream[Int] { yield 17 }
let s = values()""", "for n in s { assert n == 17 }\n")
}

test test_append_with_live_module_callback { |ctx|
  let root = test.temp_dir(ctx, name: "factory")?
  let plugin = fp"{root}/factory.xsh"
  plugin.write(r"""##! Callback factory.
let extra = 17
pure value() -> Int { extra }
## Return the callback.
export pure make() -> Pure { return value }
""")
  let setup = "type Plugin = module { export pure make() -> Pure }\nlet callback = module.load(p\"" + plugin.display() + "\")?.require(Plugin)?.make()"
  check_live_append(ctx, setup, r"""var callbacks: List[Pure] = []
if true {
  callbacks = callbacks.push(callback)
  let snapshot = callbacks
  callbacks += [callback]
  assert snapshot.len() == 1
  assert snapshot[0].call().require(Int)? == 17
}
assert callbacks[1].call().require(Int)? == 17
""")
}

test test_append_transfers_capability_suffix_out_of_block { |ctx|
  test.expect(ctx, r"""var roots: List[FsRoot] = []
if true {
  let root = fs.tempdir()?
  roots = roots.push(root)
}
roots[0].write(p"done", "first")?
let snapshot = roots
if true {
  let root = fs.tempdir()?
  roots += [root]
}
roots[1].write(p"done", "second")?
assert snapshot.len() == 1
assert snapshot[0].read_text(p"done")? == "first"
assert roots[1].read_text(p"done")? == "second"
""", status: 0)?
}

test test_captured_root_append_inside_module_callback { |ctx|
  let root = test.temp_dir(ctx, name: "callback-loop")?
  let plugin = fp"{root}/factory.xsh"
  plugin.write(r"""##! Invoke a callback under a module lease.
let offset = 1
proc invoke(f: Proc, size: Int) -> Int { return f.call(size)?.require(Int)? + offset - 1 }
## Return the leased callback.
export pure factory() -> Proc { return invoke }
""")
  var costs = []
  for size in [1000, 4000] {
    let script = fp"{root}/loop.xsh"
    script.write(r"""type Plugin = module { export pure factory() -> Proc }
var nums: List[Int] = []
proc fill(size: Int) -> Int {
  var index = 0
  while index < size {
    nums = nums.push(index)
    index += 1
  }
  return nums.len()
}
let callback = module.load(p"PLUGIN")?.require(Plugin)?.factory()
let count = callback.call(fill, SIZE)?.require(Int)?
assert nums == [i for i in range(SIZE)]
print $count
""".replace("PLUGIN", with: plugin.display()).replace("SIZE", with: f"{size}"))
    let cost = measure_loop(script, fp"{root}/report.json")?
    assert cost.output == f"{size}\n", cost.output
    costs += [cost.bytes]
  }
  assert costs[1] < costs[0] * 8, f"4x the callback appends allocated {costs[1]} vs {costs[0]}"
}

proc check_publication_growth(ctx: TestContext, source: Str) [fs, process, error] {
  let root = test.temp_dir(ctx, name: "publication-growth")?
  let allocated = collect {
    for size in [1000, 4000] {
      let script = fp"{root}/loop.xsh"
      script.write(source.replace("SIZE", with: f"{size}"))
      let cost = measure_loop(script, fp"{root}/report.json")?
      assert cost.output == f"{size}\n", cost.output
      yield cost.bytes
    }
  }
  assert allocated[1] < allocated[0] * 8, f"4x the iterations allocated {allocated[1]} vs {allocated[0]} bytes"
}

test test_reading_an_inline_enum_list_scales_linearly { |ctx|
  check_publication_growth(ctx, r"""enum Rows { Empty, Loaded(List[Int]) }
type State = {rows: Rows}
pure read(state: State, index: Int) -> Result[Int] {
  match state.rows {
    Empty => Ok(-1)
    Loaded(items) => items.get(index)
  }
}
let n = SIZE
var state = State(.Empty)
state.rows = .Loaded([i for i in range(n)])
var count = 0
for i in range(n) {
  if read(state, i)? == i { count += 1 }
}
print $count
""")
}

test test_published_slices_share_large_backing { |ctx|
  for expr in ["blob.slice(1, n - 1)", "blob[1..]"] {
    check_publication_growth(ctx, r"""let n = SIZE
let blob = bytes.zero(n)?
var xs: List[Bytes] = []
for i in range(n) { xs += [EXPR] }
assert xs[0].len() == n - 1
assert xs[n - 1] == blob[1..]
print ${xs.len()}
""".replace("EXPR", with: expr))
  }
}

test test_published_text_slices_share_large_backing { |ctx|
  check_publication_growth(ctx, r"""let n = SIZE
let text = bytes.zero(n)?.utf8()?
var xs: List[Str] = []
for i in range(n) { xs += [text[1..]] }
assert xs[0].byte_len() == n - 1
assert xs[n - 1] == text[1..]
print ${xs.len()}
""")
}

test test_published_view_preserves_sibling_buffer { |ctx|
  for expr in ["blob.slice(1, 1)", "blob[1..2]"] {
    check_publication_growth(ctx, r"""type Row = {blob: Bytes, marker: Bytes}
let n = SIZE
let blob = bytes.zero(n)?
var rows: List[Row] = []
for i in range(n) { rows += [{blob: blob, marker: EXPR}] }
assert rows[0].blob == blob
assert rows[n - 1].marker == b"\x00"
print ${rows.len()}
""".replace("EXPR", with: expr))
  }
}

test test_appends_with_a_callback_in_the_published_prefix { |ctx|
  let root = test.temp_dir(ctx, name: "leased-prefix")?
  let plugin = fp"{root}/factory.xsh"
  plugin.write(r"""##! Callback fixture.
let answer = 17
pure value() -> Int { answer }
## Return the leased callable.
export pure make() -> Pure { return value }
""")
  for suffix in [{items: "[i]", width: 1}, {items: "[i, callback]", width: 2}] {
    check_publication_growth(ctx, r"""type Plugin = module { export pure make() -> Pure }
let callback = module.load(p"PLUGIN")?.require(Plugin)?.make()
let n = SIZE
var xs: List[Any] = [callback]
let snapshot = xs
for i in range(n) { xs += SUFFIX }
assert xs[0].require(Pure)?.call().require(Int)? == 17
assert snapshot.len() == 1
assert snapshot[0].require(Pure)?.call().require(Int)? == 17
assert xs.len() == WIDTH * n + 1
if WIDTH == 2 {
  assert xs[-1].require(Pure)?.call().require(Int)? == 17
  print ${xs[-2].require(Int)? + 1}
} else {
  print ${xs[-1].require(Int)? + 1}
}
""".replace("PLUGIN", with: plugin.display()).replace("SUFFIX", with: suffix.items).replace("WIDTH", with: f"{suffix.width}"))
  }
}

proc check_small_published_views(ctx: TestContext, kind: Str, chunk: Str, selection: Str) [fs, process, error] {
  let dir = test.temp_dir(ctx, name: "slice-retention")?
  let script = fp"{dir}/headers.xsh"
  script.write(r"""var headers: List[KIND] = []
for i in range(300) {
  let chunk = CHUNK
  headers += [SELECTION]
}
assert headers.len() == 300
for header in headers { assert header == EXPECTED }
""".replace("KIND", with: kind).replace("CHUNK", with: chunk).replace("SELECTION", with: selection).replace("EXPECTED", with: chunk.replace("1048576", with: "16")))
  let report = fp"{dir}/stats.json"
  let result = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert result.status.exited_with(0), result.stderr
  let peak = json.decode(report.read_text()?)?.require(RuntimeReport)?.execution.peak_bytes
  assert peak < 8 * 1048576, f"300 sixteen-byte selections kept {peak} bytes live"
}

test test_published_byte_method_headers_release_backing { |ctx|
  check_small_published_views(ctx, "Bytes", "bytes.zero(1048576)?", "chunk.slice(0, 16)")
}

test test_published_byte_bracket_headers_release_backing { |ctx|
  check_small_published_views(ctx, "Bytes", "bytes.zero(1048576)?", "chunk[0..16]")
}

test test_published_byte_split_pieces_release_backing { |ctx|
  let dir = test.temp_dir(ctx, name: "split-retention")?
  let script = fp"{dir}/pieces.xsh"
  script.write(r"""var heads: List[Bytes] = []
for i in range(300) {
  let chunk = bytes.concat([b"0123456789abcdef,", bytes.zero(1048576)?])
  heads += chunk.split(b",")[..1]
}
assert heads.len() == 300
for head in heads { assert head == b"0123456789abcdef" }
""")
  let report = fp"{dir}/stats.json"
  let result = run.capture --text "xsht" "runtime-stats" "--json" $report $script
  assert result.status.exited_with(0), result.stderr
  let peak = json.decode(report.read_text()?)?.require(RuntimeReport)?.execution.peak_bytes
  assert peak < 8 * 1048576, f"300 sixteen-byte split pieces kept {peak} bytes live"
}

test test_published_byte_split_pieces_copy_linearly { |ctx|
  var costs = []
  for size in [16384, 65536] {
    let dir = test.temp_dir(ctx, name: f"split-{size}")?
    let script = fp"{dir}/pieces.xsh"
    script.write(r"""let data = bytes.from_text(["0123456789abcde" for _ in range(SIZE)].join("\n"))
let pieces = data.split(b"\n")
assert pieces.len() == SIZE
assert pieces[SIZE - 1] == b"0123456789abcde"
print ${pieces.len()}
""".replace("SIZE", with: f"{size}"))
    let cost = measure_loop(script, fp"{dir}/report.json")?
    assert cost.output == f"{size}\n"
    costs += [cost.bytes]
  }
  assert costs[1] < costs[0] * 8, f"4x the pieces allocated {costs[1]} bytes against {costs[0]}"
}

test test_published_text_headers_release_backing { |ctx|
  check_small_published_views(ctx, "Str", "bytes.zero(1048576)?.utf8()?", "chunk[0..16]")
}

test test_lease_in_prefix_across_append_forms_and_truncation { |ctx|
  let root = test.temp_dir(ctx, name: "leased-forms")?
  let factory = r"""##! A module-private callback.
let n = NUMBER
pure read() -> Int { n }
## Return a callable using the private binding.
export pure make() -> Pure { return read }
"""
  let a = fp"{root}/a.xsh"
  let b = fp"{root}/b.xsh"
  a.write(factory.replace("NUMBER", with: "17"))
  b.write(factory.replace("NUMBER", with: "31"))
  for update in ["xs = xs.push(row)", "xs = xs.extend([row])", "xs = xs + [row]"] {
    check_publication_growth(ctx, r"""type Plugin = module { export pure make() -> Pure }
type Row = {callbacks: List[Map[Str, Pure]]}
proc load(p: Path) -> Row {
  let f = module.load(p)?.require(Plugin)?.make()
  return {callbacks: [{["read"]: f}]}
}
proc read(row: Row) -> Int { row.callbacks[0]["read"].call().require(Int)? }
var xs = [load(p"FIRST")]
let row = load(p"SECOND")
for i in range(SIZE) { UPDATE }
let snap = xs
xs = xs[..1]
assert read(xs[0]) == 17
xs = [row]
assert read(xs[0]) == 31
assert snap.len() == SIZE + 1
assert read(snap[0]) == 17
assert read(snap[-1]) == 31
print ${snap.len() - 1}
""".replace("FIRST", with: a.display()).replace("SECOND", with: b.display()).replace("UPDATE", with: update))
  }
}

test test_top_level_growth_with_an_armed_signal_hook { |ctx|
  for form in [
    {declare: "var xs: List[Int] = []", update: "xs += [i]", size: "xs.len()"},
    {declare: "var xs: List[Int] = []", update: "xs = xs.push(i)", size: "xs.len()"},
    {declare: "var table: Map[Str, Int] = {}", update: "table[f\"k{i}\"] = i", size: "table.len()"},
    {declare: "var table: Map[Str, Int] = {}", update: "table = table.set(f\"k{i}\", i)", size: "table.len()"},
    {declare: "var seen: Set[Int] = set.empty()", update: "seen = seen.add(i)", size: "seen.len()"},
  ] {
    check_publication_growth(ctx, r"""on USR1 [] {}
DECLARE
for i in range(SIZE) { UPDATE }
print ${COUNT}
""".replace("DECLARE", with: form.declare).replace("UPDATE", with: form.update).replace("COUNT", with: form.size))
  }
}
