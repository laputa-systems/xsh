type ReaderRun = {status: Int, stdout: Str, stderr: Str}

type StoredImage = {path: Path, ino: Int, mtime_ns: Int}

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

const CROSSING_STATIC_READER = r"""use child

pure key(parts: List[Str]) -> Str { parts.join("_") }

proc show(label: Str, r: Record, k: Str) [io, error] {
  print f"{label} {r.get(k)?.require(Int)?} {json.encode(r)?}"
}

pure parent_read(r: Record) -> Int { (r.get(["cx", "to", "parent"].join("_")) ?? 0).require(Int) ?? -1 }

pure parent_make(n: Int) -> Record { {px_parent_only: n} }

proc main_body() [io, fs, error] {
  let nested = child.nested(1)
  let inner = nested.get(key(["cx", "outer"]))?.require(Record)?
  show("nested", inner, key(["cx", "inner"]))?
  show("listed", child.listed(2)[0], key(["cx", "listed"]))?
  show("mapped", child.mapped(3)["k"], key(["cx", "mapped"]))?
  let maybe = child.maybe(4)
  if maybe != null { show("maybe", maybe, key(["cx", "maybe"]))? }
  show("result", child.result(5)?, key(["cx", "result"]))?
  match child.boxed(6) {
    child.Full(r) => show("boxed", r, key(["cx", "boxed"]))?
    child.Empty => print "empty"
  }
  match child.failing(7) {
    Ok(_) => print "ok"
    Err(child.ChildError.Bad { row, .. }) => show("err", row, key(["cx", "err", "payload"]))?
  }
  let make = child.curry()
  show("curried", make(8), key(["cx", "curried"]))?
  show("decoded", child.decoded(9)?.require(Record)?, key(["cx", "decoded"]))?
  for r in child.rows(10) { show("streamed", r, key(["cx", "streamed"]))? }
  let collected = child.rows(12) |> collect()
  show("collected", collected[1], key(["cx", "streamed"]))?
  print f"apply {child.apply(parent_read, 13)}"
  print f"take {child.take(parent_make, 14, key(["px", "parent", "only"]))?.require(Int)?}"
  let empty: List[Record] = []
  let q = empty.to_queue()
  child.enqueue(q, 15)?
  let _ = child.defers(q, 16) ?? 0
  for r in q |> take(3) { print json.encode(r)? }
  let par = [17, 18] |> par-map(jobs: 2) { |n| child.listed(n)[0] }
  show("par", par[1], key(["cx", "listed"]))?
}
main_body()?
var held = child.nested(19)
print json.encode(held)?
"""

const CROSSING_LOADED_READER = r"""type Child = module {
  export pure nested(n: Int) -> Record
  export pure listed(n: Int) -> List[Record]
  export pure mapped(n: Int) -> Map[Record]
  export pure maybe(n: Int) -> Record?
  export pure result(n: Int) -> Result[Record, Error]
  export pure curry() -> pure(m: Int) -> Record
  export pure decoded(n: Int) -> Result[Any, Error]
  export pure apply(f: pure(r: Record) -> Int, n: Int) -> Int
  export pure take(f: pure(n: Int) -> Record, n: Int, key: Str) -> Result[Any, Error]
  export proc enqueue(q: Stream[Record], n: Int) [error] -> Result[Unit, Error]
  export proc defers(q: Stream[Record], n: Int) [error] -> Result[Int, Error]
  export pure failing_record(n: Int) -> Result[Int, Record]
  export proc stream_rows(n: Int) [] -> Stream[Record]
  export pure deep(n: Int) -> Record
  export proc par_take(f: pure(n: Int) -> Record, key: Str) [error] -> Result[Int, Error]
  export pure echo(rows: List[Record]) -> List[Record]
}

let loaded = module.load(Path(args[0]))?.require(Child)?
var global_row: Record = loaded.listed(1)[0]

pure key(parts: List[Str]) -> Str { parts.join("_") }

proc show(label: Str, r: Record, k: Str) [io, error] {
  print f"{label} {r.get(k)?.require(Int)?} {json.encode(r)?}"
}

pure parent_read(r: Record) -> Int { (r.get(["cx", "to", "parent"].join("_")) ?? 0).require(Int) ?? -1 }

pure parent_make(n: Int) -> Record { {px_parent_only: n} }

proc lift(c: Child, n: Int) [error] -> Result[Int, Record] {
  let v = c.failing_record(n)?
  v
}

var top_held: Record = {}


stream relay(rows: Stream[Record], n: Int) -> Stream[Record] {
  yield @rows
  yield {px_relay_tail: n}
}

proc more(c: Child) [io, time, error] {
  let within_row = within 1s { c.nested(2) }
  print json.encode(within_row?)?
  let tried = try { c.failing_record(3)? }
  match tried {
    Ok(_) => print "ok"
    Err(row) => show("tried", row, key(["cx", "err", "record"]))?
  }
  let comp = [r for r in c.stream_rows(4)]
  show("comp", comp[1], key(["cx", "streamed"]))?
  match c.result(5) {
    Ok(r) => show("matched", r, key(["cx", "result"]))?
    Err(e) => print $e.message
  }
  for r in relay(c.stream_rows(6), 6) { print json.encode(r)? }
  let cached = utils.cache(c.listed, [7]).require(List[Record])?
  show("cached", cached[0], key(["cx", "listed"]))?
  print f"{json.encode(c.listed(8) + [global_row])?}"
  let mixed = {px_wrap: c.nested(9), px_list: c.listed(10), px_opt: [c.listed(11)[0]]}
  print json.encode(mixed)?
  let inner = mixed.px_wrap.get(key(["cx", "outer"]))?.require(Record)?
  show("mixed", inner, key(["cx", "inner"]))?
}

proc main_body(c: Child) [io, fs, error] {
  let nested = c.nested(1)
  let inner = nested.get(key(["cx", "outer"]))?.require(Record)?
  show("nested", inner, key(["cx", "inner"]))?
  show("listed", c.listed(2)[0], key(["cx", "listed"]))?
  show("mapped", c.mapped(3)["k"], key(["cx", "mapped"]))?
  let maybe = c.maybe(4)
  if maybe != null { show("maybe", maybe, key(["cx", "maybe"]))? }
  show("result", c.result(5)?, key(["cx", "result"]))?
  match lift(c, 7) {
    Ok(_) => print "ok"
    Err(row) => show("err", row, key(["cx", "err", "record"]))?
  }
  let make = c.curry()
  show("curried", make(8), key(["cx", "curried"]))?
  show("decoded", c.decoded(9)?.require(Record)?, key(["cx", "decoded"]))?
  for r in c.stream_rows(10) { show("streamed", r, key(["cx", "streamed"]))? }
  let collected = c.stream_rows(12) |> collect()
  show("collected", collected[1], key(["cx", "streamed"]))?
  let mapped_stream = c.stream_rows(20) |> map { |r| r.get(key(["cx", "streamed"])) ?? 0 } |> collect()
  print json.encode(mapped_stream)?
  print f"apply {c.apply(parent_read, 13)}"
  print f"take {c.take(parent_make, 14, key(["px", "parent", "only"]))?.require(Int)?}"
  let empty: List[Record] = []
  let q = empty.to_queue()
  c.enqueue(q, 15)?
  let _ = c.defers(q, 16) ?? 0
  for r in q |> take(3) { print json.encode(r)? }
  let par = [17, 18] |> par-map(jobs: 2) { |n| c.listed(n)[0] }
  show("par", par[1], key(["cx", "listed"]))?
  let deep = c.deep(21)
  print json.encode(deep)?
  let leaf = deep.get(key(["cx", "deep", "list"]))?.require(List[Record])?[0].get(key(["cx", "deep", "map"]))?.require(Map[Record])?["k"]
  show("deep", leaf, key(["cx", "deep", "leaf"]))?
  print f"par_take {c.par_take(parent_make, key(["px", "parent", "only"]))?}"
  let echoed = c.echo([parent_make(22), c.nested(23)])
  print json.encode(echoed)?
  show("echo", echoed[2], key(["cx", "echo"]))?
  top_held = c.listed(24)[0]
}
main_body(loaded)?
more(loaded)?
print json.encode(top_held)?
var held = loaded.nested(25)
print json.encode(held)?
print f"{held.get(key(["cx", "outer"]))?.require(Record)?.get(key(["cx", "inner"]))?.require(Int)?}"
"""

const CROSSING_NESTED_READER = r"""type Outer = module {
  export proc relay(file: Path, n: Int) [fs, error] -> Result[Record, Error]
  export proc builder(file: Path) [fs, error] -> Result[pure(n: Int) -> Record, Error]
  export proc relay_rows(file: Path, n: Int) [fs, error] -> Result[Stream[Record], Error]
  export pure spread(r: Record) -> Result[Record, Error]
  export pure summed(rows: List[Record]) -> Map[Record]
}

pure key(parts: List[Str]) -> Str { parts.join("_") }

proc show(label: Str, r: Record, k: Str) [io, error] {
  print f"{label} {r.get(k)?.require(Int)?} {json.encode(r)?}"
}

let outer = module.load(Path(args[0]))?.require(Outer)?
let inner_path = Path(args[1])
var keep: List[Record] = []

proc unwinding(o: Outer, p: Path) [io, fs, error] -> Result[Int, Error] {
  defer { print f"defer {json.encode(o.relay(p, 90) ?? {})?}" }
  errdefer { keep = keep + [o.relay(p, 91)?] }
  fail "unwind" when true
  0
}

on USR1 [io, fs, error] {
  let row = outer.relay(inner_path, 80)?
  print f"hook {json.encode(row)?}"
  show("hook", row.get(key(["dx", "outer", "wrap"]))?.require(Record)?, key(["dx", "inner", "leaf"]))?
  exit 0
}

proc body() [io, fs, process, error] {
  let r = outer.relay(inner_path, 1)?
  print json.encode(r)?
  show("relay", r.get(key(["dx", "outer", "wrap"]))?.require(Record)?, key(["dx", "inner", "leaf"]))?
  let b = outer.builder(inner_path)?
  show("builder", b(3), key(["dx", "inner", "leaf"]))?
  for row in outer.relay_rows(inner_path, 4)? { show("rows", row, key(["dx", "inner", "streamed"]))? }
  let piped = outer.relay_rows(inner_path, 5)? |> par-map(jobs: 2) { |row| row } |> collect()
  show("piped", piped[0], key(["dx", "inner", "streamed"]))?
  let sp = outer.spread({px_spread_only: 6})?
  show("spread", sp, key(["px", "spread", "only"]))?
  print f"eq {b(8) == b(8)} {key(["dx", "inner", "leaf"]) in b(8)}"
  let rows = [b(9), b(10)]
  let lits = [b(11), {px_lit: 1}]
  print json.encode(lits)?
  let grouped = rows |> group-by { |row| row.get(key(["dx", "inner", "leaf"])) ?? 0 }
  print json.encode(grouped)?
  let summed = outer.summed([{px_sum_a: 1}, {px_sum_a: 2}])
  print json.encode(summed)?
  let summed_here = [b(1), b(2)] |> map { |row| {px_sum_leaf: (row.get(key(["dx", "inner", "leaf"])) ?? 0).require(Int) ?? 0} } |> reduce-by(sum: true) { |row| {key: "all", value: row} }
  print json.encode(summed_here)?
  let _ = unwinding(outer, inner_path) ?? 0
  print json.encode(keep)?
  run sh -c r"kill -USR1 $PPID; sleep 1"
}
body()?
"""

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
  let argv = ["/usr/bin/env", @marker, ctx.xsh_bin.display(), script.display(), @args]
  let status = process.run(process.command_argv(
    p"/usr/bin/env", argv, root,
    env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: cache}, stdout:, stderr:, timeout: 120s,
  ))?
  let code = if status.exited_with(0) { 0 } else { 1 }
  {status: code, stdout: stdout.read_text()?, stderr: stderr.read_text()?}
}

proc cached_images(cache: Path) [fs, error] -> Result[List[StoredImage]] {
  var images: List[StoredImage] = []
  return images unless cache.exists()
  for image in cache.glob("*.xshprep")? {
    let stat = fs.stat(image)?
    images += [{path: image, ino: stat.ino, mtime_ns: stat.mtime_ns}]
  }
  images
}

proc expect_run(label: Str, outcome: ReaderRun, expected: Str) {
  assert outcome.status == 0, f"{label}: {outcome.stderr}"
  assert outcome.stdout == expected, f"{label}: {outcome.stdout}"
  assert outcome.stderr == "", f"{label}: {outcome.stderr}"
}

pure unpromoted(images: List[StoredImage]) -> List[StoredImage] {
  [image for image in images if image.path.name().ends_with(".module.xshprep") or image.path.name().ends_with(".manifest.xshprep")]
}

# Each reader runs on the default route and on forced frames, with the
# prepared cache off, on a cold fill, on the first hit, which may rewrite only
# its entry image in place to promote it, and on an unchanged warm image.
proc expect_every_cache(ctx: TestContext, root: Path, source: Str, args: List[Str], expected: Str, module_images: Int) [fs, process, error] {
  let script = fp"{root}/reader.xsh"
  script.write(source)
  for frames in [false, true] {
    let route = if frames { "frames" } else { "default" }
    let cache = fp"{root}/cache-{route}"
    expect_run(f"{route} off", run_reader(ctx, root, script, args, "off", frames)?, expected)
    expect_run(f"{route} cold", run_reader(ctx, root, script, args, cache.display(), frames)?, expected)
    let stored = cached_images(cache)?
    assert ! stored.is_empty(), f"{route}: the cold run should store a prepared image"
    if module_images >= 0 {
      let modules = cache.glob("*.module.xshprep")?
      assert modules.len() == module_images, f"{route}: cold run stored {modules.len()} module images"
    }
    expect_run(f"{route} first hit", run_reader(ctx, root, script, args, cache.display(), frames)?, expected)
    let promoted = cached_images(cache)?
    assert [image.path for image in promoted] == [image.path for image in stored], f"{route}: the first hit added or removed a prepared image"
    assert unpromoted(promoted) == unpromoted(stored), f"{route}: the first hit rewrote a module image or manifest"
    expect_run(f"{route} warm", run_reader(ctx, root, script, args, cache.display(), frames)?, expected)
    assert cached_images(cache)? == promoted, f"{route}: the warm run rewrote a prepared image"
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
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)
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
  expect_every_cache(ctx, root, source, [child.display()], expected, 2)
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
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)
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
  expect_every_cache(ctx, root, source, [child.display()], expected, 1)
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
  expect_every_cache(ctx, root, source, [], expected, 0)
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
  expect_every_cache(ctx, root, BOUNDARY_READER, [child.display()], expected, 1)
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
  expect_every_cache(ctx, root, RELOAD_READER, [root.display()], expected, -1)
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

test child_par_map_workers_build_records_under_the_child_program { |ctx|
  let root = test.temp_dir(ctx, name: "lane63-child-workers")?
  let child = fp"{root}/workers.xsh"
  child.write(WORKER_CHILD)
  expect_every_cache(ctx, root, WORKER_READER, [child.display()], "listed 3\nreduced 6\nqueued 3\n", 1)
}

# Each crossing below builds a record whose field names the receiving program
# never spells, crosses one program boundary, and reads the record there by a
# spelling assembled at run time.
const CROSSING_CHILD = r"""##! Child module for crossing probes.

## Child failures.
export error ChildError = Bad(row: Record)

## A child enum carrying a record.
export enum Box { Full(Record), Empty }

## A nested record.
export pure nested(n: Int) -> Record { {cx_outer: {cx_inner: n}} }

## Records nested in containers.
export pure listed(n: Int) -> List[Record] { [{cx_listed: n}] }

## A map of records.
export pure mapped(n: Int) -> Map[Record] { {k: {cx_mapped: n}} }

## An optional record.
export pure maybe(n: Int) -> Record? { if n > 0 { {cx_maybe: n} } else { null } }

## A result record.
export pure result(n: Int) -> Result[Record, Error] { Ok({cx_result: n}) }

## An enum record.
export pure boxed(n: Int) -> Box { Full({cx_boxed: n}) }

## An error payload record.
export pure failing(n: Int) -> Result[Int, ChildError] { Err(ChildError.Bad(row: {cx_err_payload: n})) }

## A curried record builder.
export pure curry() -> pure(m: Int) -> Record { build }

pure build(m: Int) -> Record { {cx_curried: m} }

## Decoded JSON.
export pure decoded(n: Int) -> Result[Any, Error] { json.decode("{\"cx_decoded\":" + f"{n}" + "}") }

## A record stream.
export stream rows(n: Int) -> Stream[Record] {
  yield {cx_streamed: n}
  yield {cx_streamed: n + 1}
}

## Calls a parent callback with a child record.
export pure apply(f: pure(r: Record) -> Int, n: Int) -> Int { f({cx_to_parent: n}) }

## Calls a parent producer and reads its record by a parent-only key.
export pure take(f: pure(n: Int) -> Record, n: Int, key: Str) -> Result[Any, Error] {
  let r = f(n)
  let encoded = json.encode(r)?
  let list = [r]
  r.get(key)
}

## Pushes a child record onto a parent queue.
export proc enqueue(q: Stream[Record], n: Int) [error] {
  q.push({cx_queued: n})
}

## Defer that pushes a record onto a parent queue during unwinding.
export proc defers(q: Stream[Record], n: Int) [error] -> Result[Int, Error] {
  defer { q.push({cx_deferred: n}) }
  errdefer { q.push({cx_errdeferred: n}) }
  fail "boom" when n > 0
  n
}

## A record error crossing `?`.
export pure failing_record(n: Int) -> Result[Int, Record] { Err({cx_err_record: n}) }

## A record stream through a procedure.
export proc stream_rows(n: Int) [] -> Stream[Record] { rows(n) }

## Records nested deep in another record.
export pure deep(n: Int) -> Record { {cx_deep_list: [{cx_deep_map: {k: {cx_deep_leaf: n}}}], cx_deep_opt: maybe(n)} }

## Calls a parent callable inside a par-map worker.
export proc par_take(f: pure(n: Int) -> Record, key: Str) [error] -> Result[Int, Error] {
  let rows = [1, 2] |> par-map(jobs: 2) { |n| f(n) }
  let encoded = json.encode(rows)?
  rows[1].get(key)?.require(Int)
}

## Stores parent records in a list passed back.
export pure echo(rows: List[Record]) -> List[Record] { rows + [{cx_echo: rows.len()}] }
"""

test statically_imported_records_cross_containers_enums_errors_and_callables { |ctx|
  let root = test.temp_dir(ctx, name: "lane70-static-crossings")?
  fp"{root}/child.xsh".write(CROSSING_CHILD)
  let expected = """nested 1 {"cx_inner":1}
listed 2 {"cx_listed":2}
mapped 3 {"cx_mapped":3}
maybe 4 {"cx_maybe":4}
result 5 {"cx_result":5}
boxed 6 {"cx_boxed":6}
err 7 {"cx_err_payload":7}
curried 8 {"cx_curried":8}
decoded 9 {"cx_decoded":9}
streamed 10 {"cx_streamed":10}
streamed 11 {"cx_streamed":11}
collected 13 {"cx_streamed":13}
apply 13
take 14
{"cx_queued":15}
{"cx_errdeferred":16}
{"cx_deferred":16}
par 18 {"cx_listed":18}
{"cx_outer":{"cx_inner":19}}
"""
  expect_every_cache(ctx, root, CROSSING_STATIC_READER, [], expected, -1)
}

test loaded_records_cross_containers_callables_streams_queues_workers_and_bindings { |ctx|
  let root = test.temp_dir(ctx, name: "lane70-loaded-crossings")?
  let child = fp"{root}/child.xsh"
  child.write(CROSSING_CHILD)
  let expected = """nested 1 {"cx_inner":1}
listed 2 {"cx_listed":2}
mapped 3 {"cx_mapped":3}
maybe 4 {"cx_maybe":4}
result 5 {"cx_result":5}
err 7 {"cx_err_record":7}
curried 8 {"cx_curried":8}
decoded 9 {"cx_decoded":9}
streamed 10 {"cx_streamed":10}
streamed 11 {"cx_streamed":11}
collected 13 {"cx_streamed":13}
[20,21]
apply 13
take 14
{"cx_queued":15}
{"cx_errdeferred":16}
{"cx_deferred":16}
par 18 {"cx_listed":18}
{"cx_deep_list":[{"cx_deep_map":{"k":{"cx_deep_leaf":21}}}],"cx_deep_opt":{"cx_maybe":21}}
deep 21 {"cx_deep_leaf":21}
par_take 2
[{"px_parent_only":22},{"cx_outer":{"cx_inner":23}},{"cx_echo":2}]
echo 2 {"cx_echo":2}
{"cx_outer":{"cx_inner":2}}
tried 3 {"cx_err_record":3}
comp 5 {"cx_streamed":5}
matched 5 {"cx_result":5}
{"cx_streamed":6}
{"cx_streamed":7}
{"px_relay_tail":6}
cached 7 {"cx_listed":7}
[{"cx_listed":8},{"cx_listed":1}]
{"px_list":[{"cx_listed":10}],"px_opt":[{"cx_listed":11}],"px_wrap":{"cx_outer":{"cx_inner":9}}}
mixed 9 {"cx_inner":9}
{"cx_listed":24}
{"cx_outer":{"cx_inner":25}}
25
"""
  expect_every_cache(ctx, root, CROSSING_LOADED_READER, [child.display()], expected, 1)
}

const CROSSING_OUTER = r"""##! First-level module that loads another.

type Inner = module {
  export pure leaf(n: Int) -> Record
  export proc rows(n: Int) [] -> Stream[Record]
}

## Loads the inner module and returns its record.
export proc relay(file: Path, n: Int) [fs, error] -> Result[Record, Error] {
  let inner = module.load(file)?.require(Inner)?
  let row = inner.leaf(n)
  let wrapped = {dx_outer_wrap: row, dx_outer_list: [inner.leaf(n + 1)]}
  Ok(wrapped)
}

## Returns the inner module's builder.
export proc builder(file: Path) [fs, error] -> Result[pure(n: Int) -> Record, Error] {
  let inner = module.load(file)?.require(Inner)?
  Ok(inner.leaf)
}

## Returns the inner module's stream.
export proc relay_rows(file: Path, n: Int) [fs, error] -> Result[Stream[Record], Error] {
  let inner = module.load(file)?.require(Inner)?
  Ok(inner.rows(n))
}

# A record type whose fields only this module spells.
type Spread = {px_spread_only: Int}

## Spreads a caller record into an outer one.
export pure spread(r: Record) -> Result[Record, Error] {
  let typed = r.require(Spread)?
  Ok({...typed, dx_outer_extra: 1})
}

## Sums records field by field.
export pure summed(rows: List[Record]) -> Map[Record] {
  rows |> reduce-by(sum: true) { |r| {key: "all", value: r} }
}
"""

const CROSSING_INNER = r"""##! Second-level module.

## A record only this program spells.
export pure leaf(n: Int) -> Record { {dx_inner_leaf: n, dx_inner_more: [n]} }

## A stream of inner records.
export proc rows(n: Int) [] -> Stream[Record] { produce(n) }

stream produce(n: Int) -> Stream[Record] {
  yield {dx_inner_streamed: n}
}
"""

test records_cross_nested_loads_signal_hooks_and_unwinding { |ctx|
  let root = test.temp_dir(ctx, name: "lane70-nested-crossings")?
  let outer = fp"{root}/outer.xsh"
  let inner = fp"{root}/inner.xsh"
  outer.write(CROSSING_OUTER)
  inner.write(CROSSING_INNER)
  let expected = """{"dx_outer_list":[{"dx_inner_leaf":2,"dx_inner_more":[2]}],"dx_outer_wrap":{"dx_inner_leaf":1,"dx_inner_more":[1]}}
relay 1 {"dx_inner_leaf":1,"dx_inner_more":[1]}
builder 3 {"dx_inner_leaf":3,"dx_inner_more":[3]}
rows 4 {"dx_inner_streamed":4}
piped 5 {"dx_inner_streamed":5}
spread 6 {"dx_outer_extra":1,"px_spread_only":6}
eq true true
[{"dx_inner_leaf":11,"dx_inner_more":[11]},{"px_lit":1}]
[{"items":[{"dx_inner_leaf":9,"dx_inner_more":[9]}],"key":9},{"items":[{"dx_inner_leaf":10,"dx_inner_more":[10]}],"key":10}]
{"all":{"px_sum_a":3}}
{"all":{"px_sum_leaf":3}}
defer {"dx_outer_list":[{"dx_inner_leaf":91,"dx_inner_more":[91]}],"dx_outer_wrap":{"dx_inner_leaf":90,"dx_inner_more":[90]}}
[{"dx_outer_list":[{"dx_inner_leaf":92,"dx_inner_more":[92]}],"dx_outer_wrap":{"dx_inner_leaf":91,"dx_inner_more":[91]}}]
hook {"dx_outer_list":[{"dx_inner_leaf":81,"dx_inner_more":[81]}],"dx_outer_wrap":{"dx_inner_leaf":80,"dx_inner_more":[80]}}
hook 80 {"dx_inner_leaf":80,"dx_inner_more":[80]}
"""
  expect_every_cache(ctx, root, CROSSING_NESTED_READER, [outer.display(), inner.display()], expected, -1)
}

const CROSSING_RELOAD_READER = r"""type Plugin = module {
  export pure make(n: Int) -> Record
  export pure maker() -> pure(n: Int) -> Record
  export proc rows(n: Int) [] -> Stream[Record]
}
type Held = {row: Record, nested: List[Record], make: pure(n: Int) -> Record, rows: Stream[Record]}

pure key(parts: List[Str]) -> Str { parts.join("_") }

pure source(generation: Int) -> Str {
  let field = f"cx_gen_{generation}"
  "##! Reload fixture.\n## Builds a record.\nexport pure make(n: Int) -> Record { {" + field + ": n, " + field + "_list: [{" + field + "_inner: n}]} }\n" +
  "## Returns the builder.\nexport pure maker() -> pure(n: Int) -> Record { make }\n" +
  "## Streams records.\nexport proc rows(n: Int) [] -> Stream[Record] { produce(n) }\n" +
  "stream produce(n: Int) -> Stream[Record] {\n  yield {" + field + "_streamed: n}\n  yield {" + field + "_streamed: n + 1}\n}\n"
}

proc hold(file: Path, generation: Int) [fs, error] -> Result[Held] {
  file.write(source(generation))
  let plugin = module.load(file)?.require(Plugin)?
  let row = plugin.make(generation)
  {row, nested: [row, plugin.make(generation + 1)], make: plugin.maker(), rows: plugin.rows(generation)}
}

proc run_probe(file: Path) [fs, io, error] {
  let first = hold(file, 0)?
  var last = first
  for i in range(1, 301) {
    last = hold(file, i)?
  }
  let g0 = key(["cx", "gen", "0"])
  print f"first {first.row.get(g0)?.require(Int)?} {json.encode(first.row)?}"
  print f"nested {first.nested[1].get(g0)?.require(Int)?}"
  let made = first.make(7)
  print f"made {made.get(g0)?.require(Int)?} {json.encode(made)?}"
  for row in first.rows { print json.encode(row)? }
  let g300 = key(["cx", "gen", "300"])
  print f"last {last.row.get(g300)?.require(Int)?} {last.make(9).get(g300)?.require(Int)?}"
  print f"absent {first.row.get(g300) is Err(_)} {last.row.get(g0) is Err(_)}"
}
run_probe(Path(args[0]))?
"""

test records_callables_and_streams_of_the_first_generation_survive_reloads { |ctx|
  let root = test.temp_dir(ctx, name: "lane70-reload-crossings")?
  let expected = """first 0 {"cx_gen_0":0,"cx_gen_0_list":[{"cx_gen_0_inner":0}]}
nested 1
made 7 {"cx_gen_0":7,"cx_gen_0_list":[{"cx_gen_0_inner":7}]}
{"cx_gen_0_streamed":0}
{"cx_gen_0_streamed":1}
last 300 9
absent true true
"""
  expect_every_cache(ctx, root, CROSSING_RELOAD_READER, [fp"{root}/plugin.xsh".display()], expected, -1)
}
