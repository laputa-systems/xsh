const NEGATIVES = """##! Negative integers behind `Int` returns.
type Row = {a: Int, b: Str}
## A negative integer.
export pure neg() -> Int { -1 }
## A negative integer inside a result.
export pure res() -> Result[Int, Error] { Ok(-2) }
## A negative integer inside a record.
export pure rec() -> Row { {a: -3, b: "x"} }
## A negative integer inside a union.
export pure uni() -> Union[Int, Str] { -4 }
## A negative integer inside a record inside a result.
export pure nested() -> Result[Row, Error] { Ok({a: -5, b: "y"}) }
"""

const RETURN_CONTRACTS = """type Unsigned = {a: UInt}
type Signed = {a: Int}
type Top = module { export pure neg() -> UInt }
type InResult = module { export pure res() -> Result[UInt, Error] }
type InRecord = module { export pure rec() -> Unsigned }
type InUnion = module { export pure uni() -> Union[UInt, Str] }
type Nested = module { export pure nested() -> Result[Unsigned, Error] }
type Narrower = module { export pure nested() -> Result[Signed, Error] }
"""

const TOKENS = "##! Tokens.\n## Token.\nexport nominal type Token = {id: Int}\n"

const KEEPER = """##! Keeper.
use tokens
## Keeps a token.
export pure keep(t: tokens.Token) -> tokens.Token { t }
## Adds a step.
export pure step(x: Int, by: Int = 1) -> Int { x + by }
"""

const RUNNER = "##! Runner.\n## Runs a callback.\nexport pure run_cb(f: pure(x: Int) -> Int) -> Int { f(1) }\n"

# The export takes a module whose `keep` accepts any `{id: Int}`; the
# contract offers it one whose `keep` takes only a constructed token.
const FORGE_PARAMETER = """##! Forges through a module parameter.
use tokens
type Id = {id: Int}
type Wide = module { export pure keep(t: Id) -> tokens.Token }
## Forges a token.
export pure forge(k: Wide) -> tokens.Token { k.keep({id: 42}) }
"""

const CALLBACK_PARAMETER = """##! Passes a wrong callback through a module parameter.
type Wide = module { export pure run_cb(f: Pure) -> Int }
pure shout(x: Str) -> Str { x }
## Runs `shout` as a callback.
export pure boom(r: Wide) -> Int { r.run_cb(shout) }
"""

const FORGE_RETURN = """##! Returns the keeper at its own type.
use tokens
use keeper
type Narrow = module { export pure keep(t: tokens.Token) -> tokens.Token }
## The keeper.
export pure get() -> Narrow { keeper }
"""

const MODULE_CONTRACTS = """use tokens
use keeper
use runner
type Id = {id: Int}
type Wide = module { export pure keep(t: Id) -> tokens.Token }
type Narrow = module { export pure keep(t: tokens.Token) -> tokens.Token }
type Forger = module { export pure forge(k: Narrow) -> tokens.Token }
type Runs = module { export pure run_cb(f: pure(x: Int) -> Int) -> Int }
type Booms = module { export pure boom(r: Runs) -> Int }
type Getter = module { export pure get() -> Wide }
"""

const STREAMS = """##! Stream value exports.
type Id = {id: Int}
pure same(x: Int) -> Int { x }
stream raw_ids() [] -> Stream[Id] { yield {id: 42} }
stream callbacks() [] -> Stream[pure(x: Int) -> Int] { yield same }
## Records that are not tokens.
export let ids = raw_ids()
## Callbacks over integers.
export let cbs = callbacks()
"""

const STREAM_CONTRACTS = """use tokens
type Id = {id: Int}
type Forged = module { export let ids: Stream[tokens.Token] }
type Plain = module { export let ids: Stream[Id] }
type Shout = module { export let cbs: Stream[pure(x: Str) -> Str] }
type Calls = module { export let cbs: Stream[pure(x: Int) -> Int] }
"""

const STREAM_CHECKS = """match raw.require(Forged) {
  Ok(m) => print "forged accepted"
  Err(error) => { assert error is MismatchedExport; print "forged refused" }
}
match raw.require(Shout) {
  Ok(m) => print "shout accepted"
  Err(error) => { assert error is MismatchedExport; print "shout refused" }
}
let calls = raw.require(Calls)?
let plain = raw.require(Plain)?
print "declared accepted"
"""

const LOADED_STREAM_CHECKS = """match raw.require(Forged) {
  Ok(_) => print "Forged accepted"
  Err(error) => { assert error is MismatchedExport; print f"Forged refused {"a stream cannot leave the evaluator" in error.message}" }
}
match raw.require(Shout) {
  Ok(_) => print "Shout accepted"
  Err(error) => { assert error is MismatchedExport; print f"Shout refused {"a stream cannot leave the evaluator" in error.message}" }
}
match raw.require(Calls) {
  Ok(_) => print "Calls accepted"
  Err(error) => { assert error is MismatchedExport; print f"Calls refused {"a stream cannot leave the evaluator" in error.message}" }
}
match raw.require(Plain) {
  Ok(_) => print "Plain accepted"
  Err(error) => { assert error is MismatchedExport; print f"Plain refused {"a stream cannot leave the evaluator" in error.message}" }
}
"""

const FILES = """##! A host stream export.
## The files beside this module.
export let files = fs.files(Path("."))?
"""

const FILES_CONTRACT = "type Entry = {name: Str}\ntype Files = module { export let files: Stream[Entry] }\n"

# Runs `source` with a loaded module with the prepared cache off, then with
# a cache, cold and warm. Every run must print `stdout`. `xsht test
# --force-frames` runs the same file on the frame route.
proc expect_cached_and_uncached(ctx: TestContext, source: Str, root: Path, args: List[Str], stdout: Str) [fs, process, error] {
  let off = test.expect(ctx, source, status: 0, args:, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  assert off.stdout == stdout, f"cache off: {off.stdout}"
  let cache = fp"{root}/cache".display()
  for round in ["cold", "warm"] {
    let cached = test.expect(ctx, source, status: 0, args:, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: cache})?
    assert cached.stdout == stdout, f"{round} cache: {cached.stdout}"
  }
  Ok()
}

# Checks `source`, which binds a statically imported module to a contract,
# and requires the check to refuse the binding of `name`.
proc expect_static_refusal(ctx: TestContext, source: Str, root: Path, name: Str) [fs, process, error] {
  let stderr = ["check.type-mismatch", f"mismatched export `{name}`"]
  test.expect(ctx, source, status: 2, stderr:, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  Ok()
}

test test_loaded_contract_refuses_an_int_return_where_it_promises_uint { |ctx|
  let root = test.temp_dir(ctx, name: "contract-return-uint-loaded")?
  fp"{root}/negatives.xsh".write(NEGATIVES)
  let source = f"""{RETURN_CONTRACTS}
let raw = module.load(Path(args[0]))?
match raw.require(Top) {{
  Ok(m) => print f"top accepted {{m.neg()}}"
  Err(error) => {{ assert error is MismatchedExport; print "top refused" }}
}}
match raw.require(InResult) {{
  Ok(_) => print "result accepted"
  Err(error) => {{ assert error is MismatchedExport; print "result refused" }}
}}
match raw.require(InRecord) {{
  Ok(_) => print "record accepted"
  Err(error) => {{ assert error is MismatchedExport; print "record refused" }}
}}
match raw.require(InUnion) {{
  Ok(_) => print "union accepted"
  Err(error) => {{ assert error is MismatchedExport; print "union refused" }}
}}
match raw.require(Nested) {{
  Ok(_) => print "nested accepted"
  Err(error) => {{ assert error is MismatchedExport; print "nested refused" }}
}}
print f"narrower {{raw.require(Narrower)?.nested()?.a}}"
"""
  expect_cached_and_uncached(ctx, source, root, [f"{root}/negatives.xsh"], "top refused\nresult refused\nrecord refused\nunion refused\nnested refused\nnarrower -5\n")
}

test test_static_contract_refuses_an_int_return_where_it_promises_uint { |ctx|
  let root = test.temp_dir(ctx, name: "contract-return-uint-static")?
  fp"{root}/negatives.xsh".write(NEGATIVES)
  for entry in [{contract: "Top", name: "neg"}, {contract: "InResult", name: "res"}, {contract: "InRecord", name: "rec"}, {contract: "InUnion", name: "uni"}, {contract: "Nested", name: "nested"}] {
    expect_static_refusal(ctx, f"use negatives\n{RETURN_CONTRACTS}\nlet m: {entry.contract} = negatives\n", root, entry.name)
  }
  let kept = test.expect(ctx, f"use negatives\n{RETURN_CONTRACTS}\nlet m: Narrower = negatives\nprint f\"{{m.nested()?.a}}\"\n", status: 0, env: {XSH_MODULE_PATH: root})?
  assert kept.stdout == "-5\n", kept.stdout
}

proc module_contract_root(ctx: TestContext, name: Str) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/tokens.xsh".write(TOKENS)
  fp"{root}/keeper.xsh".write(KEEPER)
  fp"{root}/runner.xsh".write(RUNNER)
  fp"{root}/forge_parameter.xsh".write(FORGE_PARAMETER)
  fp"{root}/callback_parameter.xsh".write(CALLBACK_PARAMETER)
  fp"{root}/forge_return.xsh".write(FORGE_RETURN)
  Ok(root)
}

test test_static_module_contract_compares_parameters_as_require_does { |ctx|
  let root = module_contract_root(ctx, "static-contract-parameters")?
  for entry in [
    {contract: "type C = module { export pure keep(t: Id) -> tokens.Token }", uses: "", module: "keeper", name: "keep"},
    {contract: "type C = module { export pure keep(token: tokens.Token) -> tokens.Token }", uses: "", module: "keeper", name: "keep"},
    {contract: "type C = module { export pure step(x: Int, by: Int) -> Int }", uses: "", module: "keeper", name: "step"},
    {contract: "type C = Forger", uses: "use forge_parameter", module: "forge_parameter", name: "forge"},
    {contract: "type C = Booms", uses: "use callback_parameter", module: "callback_parameter", name: "boom"},
    {contract: "type C = Getter", uses: "use forge_return", module: "forge_return", name: "get"},
  ] {
    expect_static_refusal(ctx, f"{MODULE_CONTRACTS}{entry.uses}\n{entry.contract}\nlet m: C = {entry.module}\n", root, entry.name)
  }
  let kept = test.expect(ctx, f"{MODULE_CONTRACTS}\nlet m: Narrow = keeper\nprint f\"{{m.keep(tokens.Token(id: 4)).id}}\"\n", status: 0, env: {XSH_MODULE_PATH: root})?
  assert kept.stdout == "4\n", kept.stdout
}

test test_loaded_contract_checks_module_typed_parameters_and_returns { |ctx|
  let root = module_contract_root(ctx, "loaded-contract-module-types")?
  let source = f"""{MODULE_CONTRACTS}
match module.load(Path(args[0]))?.require(Forger) {{
  Ok(p) => print f"forged {{p.forge(keeper).id}}"
  Err(error) => {{ assert error is MismatchedExport; print "parameter refused" }}
}}
match module.load(Path(args[1]))?.require(Booms) {{
  Ok(p) => print f"boom {{p.boom(runner)}}"
  Err(error) => {{ assert error is MismatchedExport; print "callback refused" }}
}}
match module.load(Path(args[2]))?.require(Getter) {{
  Ok(p) => print f"forged {{p.get().keep({{id: 42}}).id}}"
  Err(error) => {{ assert error is MismatchedExport; print "return refused" }}
}}
"""
  let args = [f"{root}/forge_parameter.xsh", f"{root}/callback_parameter.xsh", f"{root}/forge_return.xsh"]
  expect_cached_and_uncached(ctx, source, root, args, "parameter refused\ncallback refused\nreturn refused\n")
}

test test_require_compares_a_stream_export_with_its_contract_item_type { |ctx|
  let root = test.temp_dir(ctx, name: "contract-stream-same-program")?
  fp"{root}/tokens.xsh".write(TOKENS)
  fp"{root}/streams.xsh".write(STREAMS)
  let source = f"""{STREAM_CONTRACTS}use streams
let raw: Any = streams
{STREAM_CHECKS}let items = plain.ids |> collect
print f"{{items[0].id}}"
"""
  let output = test.expect(ctx, source, status: 0, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "forged refused\nshout refused\ndeclared accepted\n42\n", output.stdout
}

test test_loaded_contract_refuses_a_stream_export_it_cannot_consume { |ctx|
  let root = test.temp_dir(ctx, name: "contract-stream-loaded")?
  fp"{root}/tokens.xsh".write(TOKENS)
  fp"{root}/streams.xsh".write(STREAMS)
  fp"{root}/files.xsh".write(FILES)
  let source = f"""{STREAM_CONTRACTS}{FILES_CONTRACT}let raw = module.load(Path(args[0]))?
{LOADED_STREAM_CHECKS}match module.load(Path(args[1]))?.require(Files) {{
  Ok(_) => print "files accepted"
  Err(error) => {{ assert error is MismatchedExport; print f"files refused {{"a stream cannot leave the evaluator" in error.message}}" }}
}}
"""
  expect_cached_and_uncached(ctx, source, root, [f"{root}/streams.xsh", f"{root}/files.xsh"], "Forged refused true\nShout refused true\nCalls refused true\nPlain refused true\nfiles refused true\n")
}

const HELD_STREAMS = """##! Streams held in payloads.
stream ints() [] -> Stream[Int] { yield 1 }
enum Box { Holds(Stream[Int]), Empty }
## A tag holding a stream.
export let boxed = Holds(ints())
## A failed result holding a stream.
export let failed: Result[Int, Stream[Int]] = Err(ints())
"""

test test_loaded_contract_refuses_a_stream_in_a_tag_or_error_arm { |ctx|
  let root = test.temp_dir(ctx, name: "contract-stream-payloads")?
  fp"{root}/held.xsh".write(HELD_STREAMS)
  let output = test.expect(ctx, """type Boxed = module { export let boxed: Any }
type Failed = module { export let failed: Result[Int, Stream[Int]] }
let raw = module.load(Path(args[0]))?
match raw.require(Boxed) {
  Ok(_) => print "Boxed accepted"
  Err(error) => { assert error is MismatchedExport; print f"Boxed refused {"a stream cannot leave the evaluator" in error.message}" }
}
match raw.require(Failed) {
  Ok(_) => print "Failed accepted"
  Err(error) => { assert error is MismatchedExport; print f"Failed refused {"a stream cannot leave the evaluator" in error.message}" }
}
""", status: 0, args: [f"{root}/held.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "Boxed refused true\nFailed refused true\n", output.stdout
}

test test_loaded_contract_refuses_callable_reaching_foreign_stream { |ctx|
  let root = test.temp_dir(ctx, name: "contract-callable-stream")?
  fp"{root}/safe_helper.xsh".write("""##! A stateless import.
## Return a constant.
export pure value() -> Int { 7 }
""")
  fp"{root}/held.xsh".write("""##! Callables reaching loaded streams.
use safe_helper
stream ints() [] -> Stream[Int] { yield 1; yield 2 }
let held = ints()
## Pull a foreign stream directly.
export proc direct() -> Int {
  var n = 0
  for x in held { n += x }
  n
}
proc helper() [] -> Int { direct() }
## Pull through an ordinary call.
export proc indirect() -> Int { helper() }
## A callable value export.
export let alias = helper
let relay = helper
let second = relay
## Pull via a captured callable value.
export proc captured() -> Int { second() }
## Make a stream in the calling evaluator.
export proc own() -> Int {
  var n = 0
  for x in ints() { n += x }
  n
}
## Unrelated export.
export pure safe() -> Int { safe_helper.value() }
""")
  let source = r"""type Direct = module { export proc direct() -> Int }
type Indirect = module { export proc indirect() -> Int }
type Alias = module { export let alias: proc() -> Int }
type Captured = module { export proc captured() -> Int }
type Own = module { export proc own() -> Int }
type Safe = module { export pure safe() -> Int }
let raw = module.load(Path(args[0]))?
assert raw.require(Own)?.own() == 3
assert raw.require(Safe)?.safe() == 7
match raw.require(Direct) {
  Ok(_) => print "direct accepted"
  Err(error) => { assert error is MismatchedExport; assert "direct" in error.message; assert "a stream cannot leave the evaluator" in error.message; print "direct refused" }
}
match raw.require(Indirect) {
  Ok(_) => print "indirect accepted"
  Err(error) => { assert error is MismatchedExport; assert "indirect" in error.message; assert "a stream cannot leave the evaluator" in error.message; print "indirect refused" }
}
match raw.require(Captured) {
  Ok(_) => print "captured accepted"
  Err(error) => { assert error is MismatchedExport; assert "captured" in error.message; assert "a stream cannot leave the evaluator" in error.message; print "captured refused" }
}
match raw.require(Alias) {
  Ok(_) => print "alias accepted"
  Err(error) => { assert error is MismatchedExport; assert "alias" in error.message; assert "a stream cannot leave the evaluator" in error.message; print "alias refused" }
}
"""
  expect_cached_and_uncached(ctx, source, root, [f"{root}/held.xsh"], "direct refused\nindirect refused\ncaptured refused\nalias refused\n")
}

test test_require_refuses_a_host_stream_with_no_item_contract { |ctx|
  let root = test.temp_dir(ctx, name: "contract-stream-host")?
  fp"{root}/files.xsh".write(FILES)
  let output = test.expect(ctx, f"""{FILES_CONTRACT}use files
let raw: Any = files
match raw.require(Files) {{
  Ok(_) => print "files accepted"
  Err(error) => {{ assert error is MismatchedExport; print "files refused" }}
}}
""", status: 0, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "files refused\n", output.stdout
}

test test_optional_contract_entry_does_not_fit_a_required_one { |ctx|
  let root = module_contract_root(ctx, "contract-optional-entry")?
  let contracts = """type Opt = module { export optional pure step(x: Int, by: Int = 1) -> Int }
type Req = module { export pure step(x: Int, by: Int = 1) -> Int }
type AlsoOpt = module { export optional pure step(x: Int, by: Int = 1) -> Int }
let raw = module.load(Path(args[0]))?.require(Opt)?
"""
  let stderr = ["check.type-mismatch", "mismatched export `step`: the value's type marks it optional, the contract requires it"]
  test.expect(ctx, f"{contracts}let required: Req = raw\n", status: 2, stderr:, args: [f"{root}/keeper.xsh"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  test.expect(ctx, f"{contracts}proc need(m: Req) -> Int {{ m.step(1) }}\nprint need(raw)\n", status: 2, stderr:, args: [f"{root}/keeper.xsh"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  let kept = test.expect(ctx, f"{contracts}let optional: AlsoOpt = raw\nprint \"kept\"\n", status: 0, args: [f"{root}/keeper.xsh"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  assert kept.stdout == "kept\n", kept.stdout
}

test test_static_contract_note_says_what_differs_as_require_does { |ctx|
  let root = module_contract_root(ctx, "static-contract-reason")?
  let contract = "type C = module { export pure step(x: Int, by: Int) -> Int }"
  let reason = "parameter 2 has a default in the export, the contract declares none"
  test.expect(ctx, f"use keeper\n{contract}\nlet m: C = keeper\n", status: 2, stderr: ["check.type-mismatch", f"mismatched export `step`: {reason}"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  let loaded = test.expect(ctx, f"{contract}\nmatch module.load(Path(args[0]))?.require(C) {{ Err(error) => print $error.message; Ok(_) => print \"accepted\" }}\n", status: 0, args: [f"{root}/keeper.xsh"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  assert f"({reason})" in loaded.stdout, loaded.stdout
}

const SCHEMA_SETTINGS = """##! Settings.
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
## The same content under another name.
export type Same = {name: Str, level: Int = 1}
## No default.
export type Bare = {name: Str, level: Int}
"""

const SCHEMA_TUNER = """##! Tuner.
use settings
## Tunes settings.
export pure tune(s: settings.Settings) -> settings.Settings { s }
"""

test test_generic_list_helper_checks_module_at_argument_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "module-generic-list-contract")?
  fp"{root}/plugin.xsh".write("##! Plugin.\n## A value.\nexport pure value() -> Int { 7 }\n")
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let helper = "use plugin\npure wrap(x) { [x] }\n"
  let good = helper + "type C = module { export pure value() -> Int }\n"
  let wrong = helper + "type C = module { export pure value() -> Str }\n"
  for call in ["wrap(plugin)", "wrap(x: plugin)"] {
    let source = f"let ms: List[C] = {call}\nprint ms[0].value()\n"
    let output = test.expect(ctx, good + source, status: 0, env: vars)?
    assert output.stdout == "7\n", output.stdout
    test.expect(ctx, wrong + source, status: 2, stderr: ["check.type-mismatch"], env: vars)?
  }
  test.expect(ctx, good + "let stored = wrap(plugin)\nlet ms: List[C] = stored\n", status: 2, stderr: ["check.type-mismatch"], env: vars)?
}

test test_map_collects_modules_at_the_declared_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-map-contract")?
  fp"{root}/plugin.xsh".write("##! Plugin.\n## A value.\nexport pure value() -> Int { 7 }\n")
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let contract = "use plugin\ntype C = module { export pure value() -> Int }\n"
  let source = """let ms: List[C] = [1] |> map { plugin }
let m = ms[0]
print f"{m.value()}"
"""
  let output = test.expect(ctx, contract + source, status: 0, env: vars)?
  assert output.stdout == "7\n", output.stdout
  let wrong = "use plugin\ntype C = module { export pure value() -> Str }\n"
  test.expect(ctx, wrong + source, status: 2, stderr: ["check.type-mismatch"], env: vars)?
  test.expect(ctx, contract + "let stored = [plugin]\nlet ms: List[C] = stored\n", status: 2, stderr: ["check.type-mismatch"], env: vars)?
}

# A statically imported module bound to a contract is held to the
# contract's schema declarations by the comparison `.require` makes, so the
# two agree on each program.
test test_static_contract_compares_retained_schemas_as_require_does { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-schemas")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  fp"{root}/tuner.xsh".write(SCHEMA_TUNER)
  let same = "use settings\nuse tuner\ntype C = module { export pure tune(s: settings.Same) -> settings.Same }\n"
  let bare = "use settings\nuse tuner\ntype C = module { export pure tune(s: settings.Bare) -> settings.Bare }\n"
  let output = test.expect(ctx, same + "let m: C = tuner\nprint m.tune(settings.Same(name: \"a\")).level\n", status: 0, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "1\n", output.stdout
  let refused = ["check.type-mismatch", "mismatched export `tune`: the export does not satisfy the contract's schema declarations"]
  test.expect(ctx, bare + "let m: C = tuner\n", status: 2, stderr: refused, env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  let loaded = test.expect(ctx, bare + "match module.load(Path(args[0]))?.require(C) { Ok(_) => print \"accepted\"; Err(error) => { assert error is MismatchedExport; print \"refused\" } }\n", status: 0, args: [f"{root}/tuner.xsh"], env: {XSH_MODULE_PATH: root})?
  assert loaded.stdout == "refused\n", loaded.stdout
}

test test_erased_static_module_require_compares_owned_schemas { |ctx|
  let root = test.temp_dir(ctx, name: "module-erased-static-schemas")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  fp"{root}/tuner.xsh".write(SCHEMA_TUNER)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  for schema in ["Same", "Bare"] {
    let contract = f"use settings\nuse tuner\ntype C = module {{ export pure tune(s: settings.{schema}) -> settings.{schema} }}\n"
    let compare = "match raw.require(C) { Ok(_) => print \"accepted\"; Err(error) => { assert error is MismatchedExport; print \"refused\" } }\n"
    let erased = test.expect(ctx, contract + "let raw: Any = tuner\n" + compare, status: 0, env: vars)?
    let loaded = test.expect(ctx, contract + "let raw = module.load(Path(args[0]))?\n" + compare, status: 0, args: [f"{root}/tuner.xsh"], env: vars)?
    let expected = if schema == "Same" { "accepted\n" } else { "refused\n" }
    assert erased.stdout == expected, f"{schema}: {erased.stdout}"
    assert loaded.stdout == expected, f"{schema}: {loaded.stdout}"
  }
  let direct = test.expect(ctx, """use settings
use tuner
type C = module { export pure tune(s: settings.Same) -> settings.Same }
let raw: Any = tuner
let m = raw.require(C)?
print m.tune(settings.Same(name: "a")).level
""", status: 0, env: vars)?
  assert direct.stdout == "1\n", direct.stdout
}

const SCHEMA_FORWARD = """##! Forwards.
use tuner
## The tuner.
export let sub = tuner
"""

# A statically imported module meets a contract type exactly where
# `.require` of the same module at the same contract succeeds, in every form
# a value takes a contract type.
test test_static_contract_holds_every_form_as_require_does { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-forms")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  fp"{root}/tuner.xsh".write(SCHEMA_TUNER)
  fp"{root}/fwd.xsh".write(SCHEMA_FORWARD)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let forms = [
    "let m: C = tuner",
    "proc need(m: C) -> Int { 1 }\nlet n = need(tuner)",
    "pure give() -> C { tuner }",
    "pure hand() -> C { return tuner }",
    "let ms: List[C] = [tuner]",
    "let ms: List[C] = [1] |> map { tuner }",
    "let ms: Map[Str, C] = {a: tuner}",
    "type H = {m: C}\nlet box: H = {m: tuner}",
    "let q = tuner\nlet m: C = q",
    "let m: C = if true { tuner } else { tuner }",
    "let m: C = match 1 { 1 => tuner\n  else => tuner }",
    "use fwd\ntype B = module { export let sub: C }\nlet m: B = fwd",
    "pure id(x) { x }\nlet m: C = id(tuner)",
    "pure id(x) { x }\nproc need(m: C) -> Int { 1 }\nlet n = need(id(tuner))",
    "pure id(x) { x }\nlet ms: List[C] = [id(tuner)]",
    "pure wrap(x) { [x] }\nlet ms: List[C] = wrap(tuner)",
    "pure field(r) { r.m }\nlet m: C = field({m: tuner})",
    "type Box[T] = {item: T}\nlet b: Box[C] = {item: tuner}",
    "type Box[T] = {item: T}\npure boxed(x) -> Box[C] { {item: x} }\nlet b = boxed(tuner)",
    "type Good = module { export pure tune(s: settings.Settings) -> settings.Settings }\nlet g: Good = tuner\nlet m: C = g",
    "type Good = module { export pure tune(s: settings.Settings) -> settings.Settings }\npure up(g: Good) -> C { g }",
  ]
  var outcomes = []
  for schema in ["Same", "Bare"] {
    let contract = f"use settings\nuse tuner\ntype C = module {{ export pure tune(s: settings.{schema}) -> settings.{schema} }}\n"
    let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(C) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, args: [f"{root}/tuner.xsh"], env: vars)?
    outcomes = [@outcomes, loaded.stdout]
    for form in forms {
      if loaded.stdout == "accepted\n" {
        let output = test.expect(ctx, contract + form + "\nprint \"accepted\"\n", status: 0, env: vars)?
        assert output.stdout == "accepted\n", f"{form}: {output.stdout}"
      } else {
        test.expect(ctx, contract + form + "\n", status: 2, stderr: ["check.type-mismatch", "the export does not satisfy the contract's schema declarations"], env: vars)?
      }
    }
  }
  assert outcomes == ["accepted\n", "refused\n"], outcomes.join(",")
  let bare = "use settings\ntype C = module { export pure tune(s: settings.Bare) -> settings.Bare }\n"
  test.expect(ctx, "use tuner\n" + bare + "let m: C = tuner\n", status: 2, stderr: ["expected C, found module `tuner`"], env: vars)?
  let good = "type Good = module { export pure tune(s: settings.Settings) -> settings.Settings }\n"
  test.expect(ctx, bare + good + "let m: C = module.load(Path(args[0]))?.require(Good)?\n", status: 2, stderr: ["expected C, found Good", "mismatched export `tune`"], args: [f"{root}/tuner.xsh"], env: vars)?
  test.expect(ctx, bare + "proc need(m: C) -> Int { 1 }\nlet n = need(module.load(Path(args[0]))?)\n", status: 2, stderr: ["check.dynamic-boundary"], args: [f"{root}/tuner.xsh"], env: vars)?
}

test test_nested_module_contract_names_the_first_schema_difference_once { |ctx|
  let root = test.temp_dir(ctx, name: "nested-contract-schema-difference")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let prefix = """use settings
type Inner = module { export pure tune(s: settings.Settings) -> settings.Settings }
type Good = module { export let sub: Inner }
"""
  let outer = """
type C = module { export let sub: InnerC }
pure up(g: Good) -> C { g }
"""
  for case in [
    {parameter: "Bare", returns: "Bare", position: "parameter `s`"},
    {parameter: "Same", returns: "Bare", position: "return"},
  ] {
    let inner = f"type InnerC = module {{ export pure tune(s: settings.{case.parameter}) -> settings.{case.returns} }}"
    let result = test.expect(
      ctx,
      prefix + inner + "\n" + outer,
      status: 2,
      stderr: ["expected C, found Good", "mismatched export `sub.tune`"],
      env: vars,
    )?
    assert result.stderr.split("[check.type-mismatch]").len() == 2, result.stderr
    let difference = f"{case.position} expects schema `settings.Bare`, found `settings.Settings`"
    assert difference in result.stderr, result.stderr
  }
  let matching = "type InnerC = module { export pure tune(s: settings.Same) -> settings.Same }"
  test.expect(ctx, prefix + matching + "\n" + outer + "print \"kept\"\n", status: 0, stdout: ["kept"], env: vars)?

  let two = """use settings
type Inner = module { export pure tune(s: settings.Settings) -> settings.Settings }
type Left = module { export pure tune(s: settings.Bare) -> settings.Bare }
type Right = module { export pure tune(s: settings.Settings) -> settings.Bare }
type Good = module {
  export let left: Inner
  export let right: Inner
}
type C = module {
  export let left: Left
  export let right: Right
}
pure up(g: Good) -> C { g }
"""
  let both = test.expect(ctx, two, status: 2, stderr: ["expected C, found Good"], env: vars)?
  assert both.stderr.split("[check.type-mismatch]").len() == 2, both.stderr
  assert "mismatched export `left.tune`" in both.stderr
  assert "mismatched export `right.tune`" in both.stderr
}

const BARE_TUNER = """##! Bare tuner.
use settings
## Tunes bare settings.
export pure tune(s: settings.Bare) -> settings.Bare { s }
"""

# A branch join or a list literal that takes a contract's type from one
# branch or item holds a statically imported module in another to the
# contract as `.require` would.
test test_static_contract_holds_a_module_joined_with_a_contract_value { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-joins")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  fp"{root}/tuner.xsh".write(SCHEMA_TUNER)
  fp"{root}/bare.xsh".write(BARE_TUNER)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let contract = "use settings\nuse tuner\nuse bare\ntype C = module { export pure tune(s: settings.Bare) -> settings.Bare }\nlet cv: C = bare\nproc need(m: C) -> Int { 1 }\n"
  let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(C) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, args: [f"{root}/tuner.xsh"], env: vars)?
  assert loaded.stdout == "refused\n", loaded.stdout
  let joins = [
    "let m = if true { cv } else { MODULE }\nlet n = need(m)",
    "let m = match 1 { 1 => cv\n  else => MODULE }\nlet n = need(m)",
    "let ms = [cv, MODULE]\nlet n = need(ms[1])",
  ]
  for join in joins {
    let honest = test.expect(ctx, contract + join.replace("MODULE", with: "bare") + "\nprint \"accepted\"\n", status: 0, env: vars)?
    assert honest.stdout == "accepted\n", f"{join}: {honest.stdout}"
    test.expect(ctx, contract + join.replace("MODULE", with: "tuner") + "\n", status: 2, stderr: ["check.type-mismatch", "found module `tuner`", "mismatched export `tune`"], env: vars)?
  }
}

test test_static_contract_checks_each_import_after_a_join { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-alternatives")?
  fp"{root}/settings.xsh".write(SCHEMA_SETTINGS)
  fp"{root}/tuner.xsh".write(SCHEMA_TUNER)
  fp"{root}/bare.xsh".write(BARE_TUNER)
  fp"{root}/other_bare.xsh".write(BARE_TUNER)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let context = """
use settings
use bare
use other_bare
use tuner
type C = module { export pure tune(s: settings.Bare) -> settings.Bare }
proc need(m: C) -> Int { 1 }
"""
  let joins = [
    "let m = [bare, PEER][1]\nlet n = need(m)",
    "let m = [PEER, bare][1]\nlet n = need(m)",
    "let m = [bare, other_bare, PEER][2]\nlet n = need(m)",
    "let m = match 2 { 1 => bare\n  else => PEER }\nlet n = need(m)",
    "let r = if false { {m: bare} } else { {m: PEER} }\nlet n = need(r.m)",
    "let m = [[bare], [PEER]][1][0]\nlet n = need(m)",
    "let u: Union[C, Str] = [bare, PEER][1]",
    "let m: C? = [bare, PEER][1]",
  ]
  for join in joins {
    let accepted = test.expect(ctx, context + join.replace("PEER", with: "other_bare") + "\nprint \"accepted\"\n", status: 0, env: vars)?
    assert accepted.stdout == "accepted\n", f"{join}: {accepted.stderr}"
    let refused = test.expect(ctx, context + join.replace("PEER", with: "tuner") + "\n", status: 2, stderr: ["check.type-mismatch", "found module `tuner`", "mismatched export `tune`"], env: vars)?
    assert refused.stderr.split("[check.type-mismatch]").len() == 2, refused.stderr
  }
  test.expect(ctx, context + "let ms = [bare, tuner]\nlet n = need(bare)\nassert ms.len() == 2\nprint $n\n", status: 0, stdout: ["1"], env: vars)?
}

const CONTRACT_SETTINGS = """##! Settings.
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
## No default.
export type Bare = {name: Str, level: Int}
## A port.
export type Port = Int range 1..=65535
"""

const HONEST = """##! Honest.
use settings
## Tunes settings.
export pure tune(s: settings.Settings) -> settings.Settings { s }
## Returns its number.
export pure num(n: Int) -> Int { n }
## Shows anything.
export pure show(s: Any) -> Str { "x" }
"""

# A value typed by one contract meets another where the first contract's
# text guarantees what `.require` of the second asks of a module: each entry
# stands for an export declared with the first contract's types.
test test_contract_meets_another_where_its_text_guarantees_it { |ctx|
  let root = test.temp_dir(ctx, name: "module-contract-to-contract")?
  fp"{root}/settings.xsh".write(CONTRACT_SETTINGS)
  fp"{root}/honest.xsh".write(HONEST)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let cases = [
    {good: "num(n: Int) -> Int", wanted: "num(n: settings.Port) -> Int", outcome: "accepted"},
    {good: "show(s: Any) -> Str", wanted: "show(s: settings.Settings) -> Str", outcome: "accepted"},
    {good: "tune(s: settings.Settings) -> settings.Settings", wanted: "tune(s: settings.Settings) -> settings.Settings", outcome: "accepted"},
    {good: "num(n: settings.Port) -> Int", wanted: "num(n: Int) -> Int", outcome: "accepted"},
    {good: "num(n: Int) -> Int", wanted: "num(n: Str) -> Int", outcome: "refused"},
    {good: "tune(s: settings.Settings) -> settings.Settings", wanted: "tune(s: settings.Bare) -> settings.Bare", outcome: "refused"},
  ]
  for case in cases {
    let contracts = f"use settings\nuse honest\ntype Good = module {{ export pure {case.good} }}\ntype C = module {{ export pure {case.wanted} }}\nlet g: Good = honest\n"
    for form in ["let m: C = g", "pure up(x: Good) -> C { x }"] {
      if case.outcome == "accepted" {
        let output = test.expect(ctx, contracts + form + "\nprint \"accepted\"\n", status: 0, env: vars)?
        assert output.stdout == "accepted\n", f"{case.good} {form}: {output.stdout}"
      } else {
        test.expect(ctx, contracts + form + "\n", status: 2, stderr: ["check.type-mismatch", "found Good"], env: vars)?
      }
    }
  }
}


test test_annotated_module_return_keeps_each_static_import_origin { |ctx|
  let root = test.temp_dir(ctx, name: "contract-module-return-join")?
  fp"{root}/settings.xsh".write("##! Settings.\n## Plain settings.\nexport type Bare = {name: Str, level: Int}\n## Settings with a distinct defaulted schema.\nexport type Defaults = {name: Str, level: Int = 1}\n")
  let first = """##! First tuner.
use settings
## First adjustment.
export pure tune(s: settings.Bare) -> settings.Bare { {name: s.name, level: s.level + 1} }
"""
  let second = """##! Second tuner.
use settings
## Second adjustment.
export pure tune(s: settings.Bare) -> settings.Bare { {name: s.name, level: s.level + 2} }
"""
  fp"{root}/first.xsh".write(first)
  fp"{root}/second.xsh".write(second)
  fp"{root}/wrong_schema.xsh".write("""##! Wrong schema.
use settings
## An adjustment with a structurally equal but incompatible declaration.
export pure tune(s: settings.Defaults) -> settings.Defaults { s }
""")
  let declaration = """use settings
use first
use second
type C = module { export pure tune(s: settings.Bare) -> settings.Bare }
let bound: C = first
pure level(m: C) -> Int { m.tune({name: "ok", level: 0}).level }
"""
  let direct = """
pure pick(b: Bool) -> C { if b { bound } else { second } }
print level(pick(true))
print level(pick(false))
"""
  let single_tail = """
pure pick() -> C { second }
print level(pick())
"""
  let binding = """
pure pick(b: Bool) -> C { if b { bound } else { let selected: C = second; selected } }
print level(pick(true))
print level(pick(false))
"""
  let joined = """
pure need(m: C) -> Int { 1 }
let b = false
print need(if b { bound } else { second })
"""
  let wrong = """
pure pick(b: Bool) -> C { if b { bound } else { 42 } }
print level(pick(false))
"""
  let wrong_schema = """
use wrong_schema
pure pick(b: Bool) -> C { if b { bound } else { wrong_schema } }
print level(pick(false))
"""
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  assert test.expect(ctx, declaration + direct, status: 0, env:)?.stdout == "1\n2\n"
  assert test.expect(ctx, declaration + single_tail, status: 0, env:)?.stdout == "2\n"
  assert test.expect(ctx, declaration + binding, status: 0, env:)?.stdout == "1\n2\n"
  assert test.expect(ctx, declaration + joined, status: 0, env:)?.stdout == "1\n"
  test.expect(ctx, declaration + wrong, status: 2, stderr: ["check.type-mismatch"], env:)?
  test.expect(ctx, declaration + wrong_schema, status: 2, stderr: [
    "check.type-mismatch",
    "does not satisfy the contract's schema declarations",
  ], env:)?
  Ok()
}
