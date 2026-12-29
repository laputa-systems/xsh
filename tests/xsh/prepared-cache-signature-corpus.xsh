# Additive external signature-shape cache oracle for the 44 ordinary-source
# rows of prepared_cache_warm_module_interfaces_match_the_checker_for_every_signature_shape.
# The donor's separate test-declaration row needs the test-enabled binary and
# stays in Rust; no whole-family retirement is claimed.
const SHARED = "##! Shared.\n\n## A reading.\nexport type Reading = {source: Str, value: Int}\n\n## Settings with a default.\nexport type Settings = {name: Str, level: Int = 1}\n\n## A box.\nexport type Box[T] = {value: T}\n\n## An inner record.\nexport type Inner = {n: Int}\n\n## A nominal package.\nexport nominal type Package = {id: Str}\n\n## Reads a value.\nexport pure reading(x: Int) -> Reading { Reading(source: \"shared\", value: x) }\n\n## A value.\nexport pure value() -> Int { 1 }\n\n## A failure family.\nexport error Failure = Timeout\n"
const HOST_TYPES = "type Outer = {inner: shared.Inner, tags: List[Str]}\ntype WrongOuter = {inner: shared.Inner, tags: List[Int]}\n"
const COMPOSITES = ["List[Int]","Int?","shared.Inner","Result[Int, Error]","Map[Str, Int]","Set[Int]","Stream[Int]","Union[Int, Str]","pure(x: Int) -> Int"]
const SHAPES = [
  {label: "defaults", body: "export pure greet(name: Str, greeting: Str = \"hi\") -> Str { greeting + name }", right: "export pure greet(name: Str, greeting: Str = \"x\") -> Str", wrong: "export pure greet(name: Str, greeting: Str) -> Str", bound: true},
  {label: "rest", body: "export pure total(first: Int, ...rest: List[Int]) -> Int { first + rest.len() }", right: "export pure total(first: Int, ...rest: List[Int]) -> Int", wrong: "export pure total(first: Int, rest: List[Int]) -> Int", bound: true},
  {label: "optional", body: "export pure maybe(x: Int?) -> Int? { x }", right: "export pure maybe(x: Int?) -> Int?", wrong: "export pure maybe(x: Int) -> Int", bound: true},
  {label: "any", body: "export pure keep(x: Any) -> Any { x }", right: "export pure keep(x: Any) -> Any", wrong: "export pure keep(x: Any) -> Int", bound: true},
  {label: "callable parameter", body: "export pure apply(f: pure(x: Int) -> Int, x: Int) -> Int { f(x) }", right: "export pure apply(f: pure(x: Int) -> Int, x: Int) -> Int", wrong: "export pure apply(f: pure(x: Str) -> Int, x: Int) -> Int", bound: true},
  {label: "nested records", body: "type Outer = {inner: shared.Inner, tags: List[Str]}\n\n## Outer.\nexport pure outer(o: Outer) -> Outer { o }", right: "export pure outer(o: Outer) -> Outer", wrong: "export pure outer(o: Outer) -> WrongOuter", bound: true},
  {label: "nominal", body: "export pure package(id: Str) -> shared.Package { shared.Package(id:) }", right: "export pure package(id: Str) -> shared.Package", wrong: "export pure package(id: Str) -> shared.Reading", bound: true},
  {label: "schema record and alias", body: "pure tune(settings: shared.Settings) -> shared.Settings { shared.Settings(name: settings.name, level: settings.level + 1) }\n\n## Tunes.\nexport let tuned = tune", right: "export let tuned: pure(settings: shared.Settings) -> shared.Settings", wrong: "export let tuned: pure(settings: shared.Reading) -> shared.Reading", bound: true},
  {label: "result", body: "export pure parse(x: Str) -> Result[Int, Error] { Ok(1) }", right: "export pure parse(x: Str) -> Result[Int, Error]", wrong: "export pure parse(x: Str) -> Result[Str, Error]", bound: true},
  {label: "stream", body: "export stream nums(n: Int) -> Stream[Int] { yield n }\n\n## Value.\nexport pure one() -> Int { 1 }", right: "export pure one() -> Int", wrong: "export pure one() -> Str", bound: true},
  {label: "union", body: "export pure show(x: Union[Int, Str]) -> Str { \"x\" }", right: "export pure show(x: Union[Int, Str]) -> Str", wrong: "export pure show(x: Union[Int, Bool]) -> Str", bound: true},
  {label: "inferred pure return", body: "export pure id_int(x: Int) { x }", right: "export pure id_int(x: Int) -> Int", wrong: "export pure id_int(x: Int) -> Str", bound: true},
  {label: "inferred proc return", body: "export proc p(x: Int) { x }", right: "export proc p(x: Int) -> Result[Int, Error]", wrong: "export proc p(x: Int) -> Result[Str, Error]", bound: true},
  {label: "inferred unit proc", body: "export proc noop(x: Int) { let y = x }", right: "export proc noop(x: Int) -> Result[Unit, Error]", wrong: "export proc noop(x: Int) -> Result[Int, Error]", bound: true},
  {label: "inferred call return", body: "pure g(x: Int) -> Int { x }\n\n## Calls g.\nexport pure f(x: Int) { g(x) + shared.value() }", right: "export pure f(x: Int) -> Int", wrong: "export pure f(x: Str) -> Int", bound: true},
  {label: "inferred local call return", body: "pure g(x: Int) -> Int { x }\n\n## Calls g.\nexport pure f(x: Int) { g(x) }", right: "export pure f(x: Int) -> Int", wrong: "export pure f(x: Str) -> Int", bound: true},
  {label: "inferred imported call return", body: "export pure f() { shared.value() }", right: "export pure f() -> Int", wrong: "export pure f() -> Str", bound: true},
  {label: "inferred stream", body: "export stream items(n: Int) { yield n }\n\n## Value.\nexport pure one() -> Int { 1 }", right: "export pure one() -> Int", wrong: "export pure one() -> Str", bound: true},
  {label: "inferred schema return", body: "export pure read(x: Int) { shared.reading(x) }", right: "export pure read(x: Int) -> shared.Reading", wrong: "export pure read(x: Int) -> Int", bound: false},
  {label: "annotated effects", body: "export proc look(p: Path) [fs] -> Result[Bool, Error] { p.exists() }", right: "export proc look(p: Path) [fs] -> Result[Bool, Error]", wrong: "export proc look(p: Path) [] -> Result[Bool, Error]", bound: true},
  {label: "inferred effects", body: "export proc look(p: Path) -> Result[Bool, Error] { p.exists() }", right: "export proc look(p: Path) [fs] -> Result[Bool, Error]", wrong: "export proc look(p: Path) [] -> Result[Bool, Error]", bound: true},
  {label: "re-export", body: "export let reading = shared.reading", right: "export let reading: pure(x: Int) -> shared.Reading", wrong: "export let reading: pure(x: Int) -> Int", bound: true},
  {label: "literal wire enum", body: "export enum State: Str { Ready = \"ready\", Empty = \"\" }\n\n## Report.\nexport type Report = {state: State}\n\n## Identity.\nexport pure pass(r: Report) -> Report { r }\n\n## Value.\nexport pure one() -> Int { 1 }", right: "export pure one() -> Int", wrong: "export pure one() -> Str", bound: true},
  {label: "constant wire enum", body: "const prefix = \"rea\"\n\n## State.\nexport enum State: Str { Ready = prefix + \"dy\", Empty = \"\" }\n\n## Report.\nexport type Report = {state: State}\n\n## Identity.\nexport pure pass(r: Report) -> Report { r }\n\n## Value.\nexport pure one() -> Int { 1 }", right: "export pure one() -> Int", wrong: "export pure one() -> Str", bound: false},
  {label: "generic", body: "export pure keep(value) { value }\n\n## Value.\nexport pure one() -> Int { 1 }", right: "export pure one() -> Int", wrong: "export pure one() -> Str", bound: false},
  {label: "imported error family", body: "export proc fail(x: Int) -> Result[Int, shared.Failure] { Ok(x) }", right: "export proc fail(x: Int) -> Result[Int, shared.Failure]", wrong: "export proc fail(x: Int) -> Result[Str, shared.Failure]", bound: true},
]
const HOST_LOAD = """let loaded = module.load(p"PLUGIN")?
match loaded.require(Right) {
  Ok(_) => print "right ok"
  Err(error) => print f"right rejected: {error.message}"
}
match loaded.require(Wrong) {
  Ok(_) => print "wrong accepted"
  Err(_) => print "wrong rejected"
}
"""

type Case = {label: Str, body: Str, right: Str, wrong: Str, bound: Bool}
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type ModuleCounts = {miss: Int, stored: Int, hit: Int, hit_checked: Int, rejected: Int}
type Receipt = {receipt: Str, version: Int, modules: ModuleCounts}

pure cases() -> List[Case] {
  var rows: List[Case] = SHAPES
  for argument in COMPOSITES {
    let imported = f"export pure wrap(b: shared.Box[{argument}]) -> shared.Box[{argument}]"
    rows += [{label: f"imported box of {argument}", body: imported + " { b }", right: imported, wrong: "export pure wrap(b: shared.Box[Bool]) -> shared.Box[Bool]", bound: true}]
    let right = if argument in ["Stream[Int]", "pure(x: Int) -> Int"] { "export pure one() -> Int" } else { "export pure wrap(b: Any) -> Any" }
    let body = f"type Box[T] = {{value: T}}\n\nexport pure wrap(b: Box[{argument}]) -> Box[{argument}] {{ b }}\n\nexport pure one() -> Int {{ 1 }}"
    rows += [{label: f"local box of {argument}", body, right, wrong: "export pure wrap(b: Any) -> Int", bound: true}]
  }
  rows
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null, oracle = false) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "signature-cache-stdout")
  let stderr = test.temp_path(ctx, name: "signature-cache-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_ORACLE: if oracle { b"1" } else { b"0" },
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: script.parent().bytes(),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script],
    cwd: script.parent(), env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc read_receipt(path: Path) -> Result[Receipt] {
  let lines = path.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  Ok(row)
}

test test_prepared_cache_warm_module_interfaces_match_checker_for_ordinary_signature_shapes { |ctx|
  let root = test.temp_dir(ctx, name: "cache-signature-corpus")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/shared.xsh".write(SHARED)
  let corpus = cases()
  assert corpus.len() == 44
  var index = 0
  for row in corpus {
    let plugin = fp"{root}/corpus-{index}.xsh"
    plugin.write("##! Plugin.\nuse shared\n\n" + row.body.replace("export ", with: "## Doc.\nexport ") + "\n")
    let host = fp"{root}/corpus-host-{index}.xsh"
    host.write("use shared\n" + HOST_TYPES + "type Right = module {\n  " + row.right + "\n}\n" +
      "type Wrong = module {\n  " + row.wrong + "\n}\n" + HOST_LOAD.replace("PLUGIN", with: plugin.display()))
    let expected = invoke(ctx, host, "off")?
    assert expected.stdout == b"right ok\nwrong rejected\n", f"{row.label}: {expected.stderr.decode_lossy()}"
    let cache = fp"{root}/cache-{index}"
    defer {
      if cache.exists() {
        for file in fs.children(cache, stat: false)? { file.path.remove() }
        cache.remove_dir()
      }
    }
    let cold_receipt = test.temp_path(ctx, name: "signature-cache-cold-receipt")
    let cold = invoke(ctx, host, cache.display(), receipt: cold_receipt)?
    assert cold == expected, f"{row.label} cold"
    let cold_count = read_receipt(cold_receipt)?
    assert cold_count.modules.miss == 1 and cold_count.modules.stored == 1, f"{row.label} cold receipt"
    let warm_receipt = test.temp_path(ctx, name: "signature-cache-warm-receipt")
    let warm = invoke(ctx, host, cache.display(), receipt: warm_receipt, oracle: true)?
    assert warm == expected, f"{row.label} warm oracle"
    let count = read_receipt(warm_receipt)?
    assert count.modules.rejected == 0, row.label
    if row.bound {
      assert count.modules.hit == 1 and count.modules.hit_checked == 0, row.label
    } else {
      assert count.modules.hit == 0 and count.modules.hit_checked == 1, row.label
    }
    index += 1
  }
}
