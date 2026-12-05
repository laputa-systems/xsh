type ReaderRun = {status: Int, stdout: Str, stderr: Str}

type StoredImage = {path: Path, ino: Int, mtime_ns: Int}

pure field_name(index: Int) -> Str {
  if index < 10 { f"lane63_f0{index}" } else { f"lane63_f{index}" }
}

pure row_type() -> Str {
  let fields = [f"{field_name(i)}: Int" for i in range(41)]
  "type Row = {" + fields.join(", ") + "}\n"
}

pure row_literal(base: Str) -> Str {
  let fields = [f"{field_name(i)}: {base} + {i}" for i in range(41)]
  "{" + fields.join(", ") + "}"
}

pure row_json(base: Int) -> Str {
  let fields = ["\"" + field_name(i) + "\":" + f"{base + i}" for i in range(41)]
  "{" + fields.join(",") + "}"
}

pure child_module(generation: Int) -> Str {
  "##! Records built in a loaded child program.\n" + row_type() + f"""
## A 41-field record whose spellings are dynamic symbols.
export pure make(n: Int) -> Row {{ {row_literal(f"n + {generation * 1000}")} }}

## A record whose only field the parent never names.
export pure secret(n: Int) -> Record {{ {{lane63_child_secret_{generation}: n}} }}

## The same row held by an exported binding.
export let row: Row = make(1)

## Read a parent record by its static fields.
export pure edges(r: Row) -> Int {{ r.lane63_f00 + r.lane63_f40 }}

## Read a parent record by a spelling only the parent program names.
export pure parent_only(r: Record) -> Result[Any, Error] {{ r.get(["lane63", "parent", "only"].join("_")) }}
"""
}

pure reader_prelude() -> Str {
  row_type() + """type Child = module {
  export pure make(n: Int) -> Row
  export pure secret(n: Int) -> Record
  export let row: Row
  export pure edges(r: Row) -> Int
  export pure parent_only(r: Record) -> Result[Any, Error]
}

pure key(index: Int) -> Str {
  if index < 10 { ["lane63", f"f0{index}"].join("_") } else { ["lane63", f"f{index}"].join("_") }
}

proc read_in_procedure(r: Row) -> Int { r.lane63_f00 + r.lane63_f40 }

proc describe(label: Str, r: Row) [io, error] {
  print f"{label} {r.lane63_f00} {r.lane63_f40} {r.get(key(0))?.require(Int)?} {r.get(key(40))?.require(Int)?} {read_in_procedure(r)}"
}
"""
}

proc run_reader(ctx: TestContext, root: Path, script: Path, args: List[Str], cache: Str, frames: Bool) [fs, process, error] -> Result[ReaderRun] {
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let marker = if frames { ["XSH_INTERNAL_TEST_FORCE_FRAMES=1"] } else { ["-u", "XSH_INTERNAL_TEST_FORCE_FRAMES"] }
  let argv = ["/usr/bin/env"] + marker + [ctx.xsh_bin.display(), script.display()] + args
  let status = process.run(process.command_argv(
    p"/usr/bin/env", argv, root,
    env: {XSH_MODULE_PATH: root.display(), XSH_PREPARED_CACHE: cache}, stdout:, stderr:, timeout: 120s,
  ))?
  let code = if status.exited_with(0) { 0 } else { 1 }
  {status: code, stdout: stdout.read_text()?, stderr: stderr.read_text()?}
}

proc cached_images(cache: Path) [fs, error] -> Result[List[StoredImage]] {
  var images: List[StoredImage] = []
  if !cache.exists()? { return images }
  for image in cache.glob("*.xshprep")? {
    let stat = fs.stat(image)?
    images = images.push({path: image, ino: stat.ino, mtime_ns: stat.mtime_ns})
  }
  images
}

proc expect_run(label: Str, outcome: ReaderRun, expected: Str) {
  assert outcome.status == 0, f"{label}: {outcome.stderr}"
  assert outcome.stdout == expected, f"{label}: {outcome.stdout}"
  assert outcome.stderr == "", f"{label}: {outcome.stderr}"
}

# Each reader runs on the default route and on forced frames, with the
# prepared cache off, on a cold fill and on an unchanged warm image.
proc expect_every_cache(ctx: TestContext, root: Path, source: Str, args: List[Str], expected: Str, module_images: Int) [fs, process, error] {
  let script = fp"{root}/reader.xsh"
  script.write(source)
  for frames in [false, true] {
    let route = if frames { "frames" } else { "default" }
    let cache = fp"{root}/cache-{route}"
    expect_run(f"{route} off", run_reader(ctx, root, script, args, "off", frames)?, expected)
    expect_run(f"{route} cold", run_reader(ctx, root, script, args, cache.display(), frames)?, expected)
    let stored = cached_images(cache)?
    assert stored.len() > 0, f"{route}: the cold run should store a prepared image"
    if module_images >= 0 {
      let modules = cache.glob("*.module.xshprep")?
      assert modules.len() == module_images, f"{route}: cold run stored {modules.len()} module images"
    }
    expect_run(f"{route} warm", run_reader(ctx, root, script, args, cache.display(), frames)?, expected)
    assert cached_images(cache)? == stored, f"{route}: the warm run rewrote a prepared image"
  }
}

test loaded_child_records_read_by_static_and_dynamic_fields { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-child-records")?
  let child = fp"{root}/child.xsh"
  child.write(child_module(0))
  let source = reader_prelude() + """let child = module.load(Path(args[0]))?.require(Child)?
describe("made", child.make(100))
describe("bound", child.row)
let made = child.make(7)
print f"top {made.lane63_f00} {made.lane63_f40} {made.get(key(0))?.require(Int)?} {made.get(key(40))?.require(Int)?}"
"""
  let expected = "made 100 140 100 140 240\nbound 1 41 1 41 42\ntop 7 47 7 47\n"
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)?
}

test records_survive_a_child_reload_after_the_first_program_drops { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-child-reload")?
  let child = fp"{root}/child.xsh"
  let first = child_module(0)
  let second = child_module(1)
  let source = reader_prelude() + f"""type Loaded = {{row: Row, secret: Record}}
proc load_rows(file: Path, n: Int) [fs, error] -> Result[Loaded] {{
  let loaded = module.load(file)?.require(Child)?
  {{row: loaded.make(n), secret: loaded.secret(n)}}
}}
let target = Path(args[0])
target.write({json.encode(first)?})
let old = load_rows(target, 5)?
target.write({json.encode(second)?})
let new = load_rows(target, 6)?
describe("old", old.row)
describe("new", new.row)
print f"secrets {{old.secret.get(["lane63", "child", "secret", "0"].join("_"))?.require(Int)?}} {{new.secret.get(["lane63", "child", "secret", "1"].join("_"))?.require(Int)?}}"
print json.encode(old.secret)?
print json.encode(new.secret)?
"""
  let expected = "old 5 45 5 45 50\nnew 1006 1046 1006 1046 2052\nsecrets 5 6\n{\"lane63_child_secret_0\":5}\n{\"lane63_child_secret_1\":6}\n"
  expect_every_cache(ctx, root, source, [child.display()], expected, 2)?
}

test parent_records_read_inside_the_child { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-parent-records")?
  let child = fp"{root}/child.xsh"
  child.write(child_module(0))
  let source = reader_prelude() + f"""let child = module.load(Path(args[0]))?.require(Child)?
let row: Row = {row_literal("2")}
print f"edges {{child.edges(row)}}"
let tagged = {{lane63_parent_only: 9, lane63_f00: 1}}
print f"parent only {{child.parent_only(tagged)?.require(Int)?}}"
match child.parent_only({{lane63_f00: 1}}) {{
  Ok(_) => print "unexpected"
  Err(error) => print $error.message
}}
"""
  let expected = "edges 44\nparent only 9\nmissing field `lane63_parent_only`\n"
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)?
}

test child_fields_the_reader_never_names { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-foreign-fields")?
  let child = fp"{root}/child.xsh"
  child.write(child_module(3))
  let source = reader_prelude() + """let child = module.load(Path(args[0]))?.require(Child)?
let secret = child.secret(11)
let spelling = ["lane63", "child", "secret", "3"].join("_")
print f"secret {secret.get(spelling)?.require(Int)?} {spelling in secret}"
print json.encode(secret)?
match secret.get(key(0)) {
  Ok(_) => print "unexpected"
  Err(error) => print $error.message
}
"""
  let expected = "secret 11 true\n{\"lane63_child_secret_3\":11}\nmissing field `lane63_f00`\n"
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)?
}

test worker_and_json_records_read_by_named_fields { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-worker-json")?
  let source = reader_prelude() + f"""let rows = [10, 20] |> par-map (jobs: 2) {{ |n| {row_literal("n")} }}
describe("worker", rows[0])
describe("worker", rows[1])
let decoded = [30, 40] |> par-map (jobs: 2) {{ |n|
  let text = "{{\\"" + ["lane63", "worker", "only", f"{{n}}"].join("_") + "\\":" + f"{{n}}" + "}}"
  json.decode(text) ?? null
}}
for value in decoded {{ print json.encode(value)? }}
let json_row = json.decode({json.encode(row_json(50))?})?.require(Row)?
describe("json", json_row)
print f"json top {{json_row.lane63_f00}} {{json_row.lane63_f40}}"
"""
  let expected = "worker 10 50 10 50 60\nworker 20 60 20 60 80\n{\"lane63_worker_only_30\":30}\n{\"lane63_worker_only_40\":40}\njson 50 90 50 90 140\njson top 50 90\n"
  expect_every_cache(ctx, root, source, [], expected, 0)?
}

const BOUNDARY_CHILD = r"""##! Child module for boundary probes.

## A typed row.
export type Spread = {lane63_child_spread: Int}

## Builds a record with a field spelling absent from the caller.
export pure make(n: Int) -> Record { {lane63_child_only_fn: n} }

## Builds a record whose field type the caller names.
export pure typed(n: Int) -> Spread { {lane63_child_spread: n} }

## Reads one dynamic key from any record.
export pure read(r: Record, key: Str) -> Result[Any, Error] { r.get(key) }

## Builds child-only records in par-map workers and materializes them.
export proc workers() [error] -> Result[Int, Error] {
  let items = [1, 2] |> par-map(jobs: 2) { |n|
    let empty: List[Record] = []
    let queue = empty.to_queue()
    queue.push({lane63_child_worker_only: n})
    let failed: Result[Int, Record] = Err({lane63_child_worker_err: n})
    let key = ["lane63", "child", "worker", "arg"].join("_")
    let found = read({lane63_child_worker_arg: n}, key) ?? 0
    match failed {
      Ok(_) => 0
      Err(_) => n
    }
  }
  items.len()
}

## Pulls one record from the caller's stream and reads a parent-only key.
export proc consume(rows: Stream[Record]) [error] -> Result[Any, Error] {
  for row in rows { return row.get(["lane63", "parent", "only"].join("_")) }
  0
}
"""

const BOUNDARY_READER = r"""type Spread = {lane63_child_spread: Int}
type Child = module {
  export pure make(n: Int) -> Record
  export pure typed(n: Int) -> Spread
  export pure read(r: Record, key: Str) -> Result[Any, Error]
  export proc workers() [error] -> Result[Int, Error]
  export proc consume(rows: Stream[Record]) [error] -> Result[Any, Error]
}
let child = module.load(Path(args[0]))?.require(Child)?
let key = ["lane63", "child", "only", "fn"].join("_")
let row = child.make(42)
print json.encode(row)?
print f"{row.get(key)?.require(Int)?}"
let cached = utils.cache(child.make, [43])
print json.encode(cached)?
let failed: Result[Int, Record] = Err(child.make(44))
match failed {
  Ok(_) => print "ok"
  Err(r) => print json.encode(r)?
}
print f"{child.read(child.make(45), key)?.require(Int)?}"
stream rows() -> Stream[Record] { yield {lane63_parent_only: 7} }
print f"{child.consume(rows())?.require(Int)?}"
proc spread(child: Child) [io, error] {
  let merged = {...child.typed(46), lane63_parent_only: 1}
  print json.encode(merged)?
  print f"{merged.lane63_child_spread} {merged.lane63_parent_only}"
}
spread(child)
"""

test child_records_cross_call_cache_error_argument_stream_and_spread_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-boundaries")?
  let child = fp"{root}/child.xsh"
  child.write(BOUNDARY_CHILD)
  let expected = """{"lane63_child_only_fn":42}
42
{"lane63_child_only_fn":43}
{"lane63_child_only_fn":44}
45
7
{"lane63_child_spread":46,"lane63_parent_only":1}
46 1
"""
  expect_every_cache(ctx, root, BOUNDARY_READER, [child.display()], expected, 1)?
}

const RELOAD_READER = r"""type Plugin = module { export pure value() -> Record }
type Probe = module { export pure read(r: Record, key: Str) -> Result[Any, Error] }
proc hold(file: Path) [fs, error] -> Result[Record] { module.load(file)?.require(Plugin)?.value() }
proc run_probe(root: Path) [fs, io, error] {
  let child = fp"{root}/child3.xsh"
  let header = "##! Reload fixture.\n## A record with a private field.\nexport pure value() -> Record { {"
  child.write(header + "lane63_v1_only: 7} }\n")
  let row = hold(child)?
  for i in range(300) {
    child.write(header + f"lane63_gen_{i}_only: {i}, lane63_more_{i}_a: 1, lane63_more_{i}_b: 2" + "} }\n")
    let _ = hold(child)?
  }
  let probe = fp"{root}/probe3.xsh"
  probe.write("##! Probe.\n## Reads a key.\nexport pure read(r: Record, key: Str) -> Result[Any, Error] { let _ = {lane63_v2_only: 1, lane63_v3_only: 2}; r.get(key) }\n")
  let p = module.load(probe)?.require(Probe)?
  let v1 = ["lane63", "v1", "only"].join("_")
  let v2 = ["lane63", "v2", "only"].join("_")
  print f"v1 {row.get(v1)?.require(Int)?}"
  print f"v2 {row.get(v2) is Err(_)}"
  print f"probe v1 {p.read(row, v1)?.require(Int)?}"
  print f"probe v2 {p.read(row, v2) is Err(_)}"
  print json.encode(row)?
}
run_probe(Path(args[0]))?
"""

test a_held_record_keeps_its_spelling_after_reloads_reuse_symbol_slots { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-reload-reuse")?
  let expected = """v1 7
v2 true
probe v1 7
probe v2 true
{"lane63_v1_only":7}
"""
  expect_every_cache(ctx, root, RELOAD_READER, [root.display()], expected, -1)?
}

const WORKER_CHILD = r"""##! Child module whose par-map workers build child-only records.

## Reads one dynamic key from any record.
export pure read(r: Record, key: Str) -> Result[Any, Error] { r.get(key) }

## A list par-map whose workers materialize child-only records.
export proc listed() [error] -> Result[Int, Error] {
  let items = [1, 2] |> par-map(jobs: 2) { |n|
    let empty: List[Record] = []
    let queue = empty.to_queue()
    queue.push({lane63_child_worker_only: n})
    let failed: Result[Int, Record] = Err({lane63_child_worker_err: n})
    let found = read({lane63_child_worker_arg: n}, ["lane63", "child", "worker", "arg"].join("_"))?.require(Int)?
    match failed {
      Ok(_) => 0
      Err(_) => found
    }
  }
  items |> sum()
}

## A fused par-map and reduce-by whose workers materialize child-only records.
export proc reduced() [error] -> Result[Int, Error] {
  let totals = [1, 2, 3] |> par-map(jobs: 2) { |n|
    let empty: List[Record] = []
    let queue = empty.to_queue()
    queue.push({lane63_child_reduce_only: n})
    n
  } |> reduce-by(sum: true) { |n| {key: "all", value: n} }
  totals["all"]
}

## A work-list par-map whose workers materialize child-only records.
export proc queued() [error] -> Result[Int, Error] {
  let work = [1, 2].to_queue()
  var total = 0
  for item in work |> par-map(jobs: 2) { |n|
    let empty: List[Record] = []
    let queue = empty.to_queue()
    queue.push({lane63_child_queue_only: n})
    n
  } {
    total += item
  }
  total
}
"""

const WORKER_READER = r"""type Workers = module {
  export pure read(r: Record, key: Str) -> Result[Any, Error]
  export proc listed() [error] -> Result[Int, Error]
  export proc reduced() [error] -> Result[Int, Error]
  export proc queued() [error] -> Result[Int, Error]
}
let workers = module.load(Path(args[0]))?.require(Workers)?
print f"listed {workers.listed()?}"
print f"reduced {workers.reduced()?}"
print f"queued {workers.queued()?}"
"""

test child_par_map_workers_build_records_under_the_child_program { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-child-workers")?
  let child = fp"{root}/workers.xsh"
  child.write(WORKER_CHILD)
  expect_every_cache(ctx, root, WORKER_READER, [child.display()], "listed 3\nreduced 6\nqueued 3\n", 1)?
}
