const WRAPPER = """##! Generalized exports.
## Returns its argument.
export pure wrap(f) { f }
## Applies a callback.
export pure apply(callback, value) { callback(value) }
"""

const INSTANCES = """type Ints = module { export pure wrap(f: Int) -> Int }
type Strs = module { export pure wrap(f: Str) -> Str }
type Callbacks = module {
  export pure wrap(f: pure(x: Int) -> Int) -> pure(x: Int) -> Int
  export pure apply(callback: pure(x: Int) -> Int, value: Int) -> Int
}
pure inc(x: Int) -> Int { x + 1 }
let raw = module.load(Path(args[0]))?
let ints = raw.require(Ints)?
let strs = raw.require(Strs)?
let callbacks = raw.require(Callbacks)?
let wrapped = callbacks.wrap(inc)
print f"{ints.wrap(3)} {strs.wrap("s")} {wrapped(1)} {callbacks.apply(inc, 9)}"
proc in_proc(file: Path) -> Int {
  let local = module.load(file)?.require(Ints)?
  local.wrap(40) + 2
}
print f"proc {in_proc(Path(args[0]))}"
"""

const MISMATCH = """type Bad = module { export pure wrap(f: Int) -> Str }
match module.load(Path(args[0]))?.require(Bad) {
  Ok(_) => print "unexpected"
  Err(e) => print $e.message
}
"""

const SELECT_ITEM_CALLER = """use item
type Select = module {
  export pure select(payload: Str, row: item.Item) -> Str
  export pure same(row: item.Item) -> item.Item
}
let m = module.load(Path(args[0]))?.require(Select)?
let row: item.Item = ROW
print f"{m.select("kept", row)} {m.same(row).value}"
"""

const WIDE_PARAMETER_CONTRACTS = """use rows
use other
type W = module { export pure w(x: rows.Row[Int]) -> Int }
type O = module { export pure o(x: rows.Row[Int]) -> Int }
type Wrong = module { export pure w(x: other.Row[Int]) -> Int }
"""

const UNION_RETURN_CONTRACTS = """use rows
use other
type S = module { export pure s(x: Int) -> Union[rows.Row[Int], Str] }
type R = module { export pure r(x: Int) -> Union[rows.Row[Int], Str] }
type O = module { export pure r(x: Int) -> rows.Row[Int]? }
type Wrong = module { export pure r(x: Int) -> Union[other.Row[Int], Str] }
type Reordered = module { export pure u(x: Int) -> Union[rows.Row[Int], Str] }
"""

const METHOD_NAMES = """##! Exports with the names of value methods.

stream numbers(count: Int) [] -> Stream[Int] {
  for n in range(count) { yield n }
}

## Returns its argument.
export pure wrap(f) { f }

## Yields the numbers below a count.
export proc lines(count: Int) -> Stream[Int] { numbers(count) }

## Two streams.
export proc split(count: Int) -> List[Stream[Int]] { [numbers(count), numbers(count + 1)] }

## A database with one row.
export proc context(value: Int) [fs, error] -> Result[SqliteDb, Error] {
  let db = sqlite.memory()?
  let _ = db.execute("CREATE TABLE t (n INTEGER)")?
  let _ = db.execute("INSERT INTO t VALUES (?)", [value])?
  Ok(db)
}

## A directory handle.
export proc parent(dir: Path) [fs, error] -> Result[FsRoot, Error] { fs.open_root(dir) }

## Joins two numbers.
export pure format(left: Int, right: Int = 1) -> Int { left * 10 + right }
"""

const PROPAGATED = r"""type Kept = module {
  export pure wrap(f: Int) -> Int
  export proc lines(count: Int) -> Stream[Int]
  export proc split(count: Int) -> List[Stream[Int]]
  export proc context(value: Int) [fs, error] -> Result[SqliteDb, Error]
  export proc parent(dir: Path) [fs, error] -> Result[FsRoot, Error]
  export pure format(left: Int, right: Int = 1) -> Int
}
proc loaded(file: Path) -> Result[Kept] { module.load(file)?.require(Kept) }
proc in_proc(file: Path) -> Int { loaded(file)?.wrap(4) }
let file = Path(args[0])
print ${loaded(file)?.wrap(3)} ${in_proc(file)}
let numbers = loaded(file)?.lines(3)
print ${numbers.collect().len()}
let parts = loaded(file)?.split(2)
for part in parts { print ${part.collect().len()} }
let pair = loaded(file)?.split(4)
print ${pair[0].collect().len()} ${pair[-1].collect().len()} ${loaded(file)?.split(6)[1].collect().len()}
let db = loaded(file)?.context(7)?
print ${db.query("SELECT n FROM t")?.rows.len()}
let root = loaded(file)?.parent(Path(args[1]))?
print ${root.read_text(p"marker")? == "kept"}
print ${loaded(file)?.format(3)} ${loaded(file)?.format(right: 5, left: 4)}
let captured = try { loaded(file)?.wrap(5) }
let missing = try { loaded(p"missing.xsh")?.wrap(5) }
print ${captured?} ${missing is Err(_)}
"""

test test_generalized_export_satisfies_concrete_contracts { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-export")?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write(WRAPPER)
  let output = test.expect(ctx, INSTANCES, status: 0, args: [f"{wrapper}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "3 s 2 10\nproc 42\n", output.stdout
}

test test_an_export_named_like_a_value_method_is_called_on_a_propagated_module { |ctx|
  let root = test.temp_dir(ctx, name: "module-method-names")?
  let exports = fp"{root}/exports.xsh"
  exports.write(METHOD_NAMES)
  fp"{root}/marker".write("kept")
  let script = fp"{root}/propagated.xsh"
  script.write(PROPAGATED)
  let direct = run.capture --text XSH_PREPARED_CACHE=off ${ctx.xsh_bin} $script $exports $root
  assert direct.status.exited_with(0), direct.stderr
  assert direct.stdout == "3 4\n3\n2\n3\n4 5 7\n1\ntrue\n31 45\n5 true\n", direct.stdout
  let frames = run.capture --text XSH_PREPARED_CACHE=off XSH_INTERNAL_TEST_FORCE_FRAMES=1 ${ctx.xsh_bin} $script $exports $root
  assert frames.stdout == direct.stdout, frames.stderr
}

test test_generalized_export_rejects_a_contract_it_cannot_instantiate { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-mismatch")?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write(WRAPPER)
  let output = test.expect(ctx, MISMATCH, status: 0, args: [f"{wrapper}"], env: {XSH_MODULE_PATH: root})?
  assert "mismatched export `wrap`" in output.stdout, output.stdout
}

const ROWS = "##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n"
const OTHER = "##! Other schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n"

const SCHEMA_EXPORTS = """##! Schema exports.
use rows
## Returns its argument.
export pure wrap(x) { x }
## Returns its payload.
export pure select(payload, items: List[rows.Row[Int]]) {
  let _ = items
  payload
}
## Returns its row.
export pure same(row: rows.Row[Int]) -> rows.Row[Int] { row }
"""

test test_generalized_export_keeps_a_retained_schema_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-schema")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(SCHEMA_EXPORTS)
  let output = test.expect(ctx, """use rows
use other
type Select = module { export pure select(payload: Str, items: List[rows.Row[Int]]) -> Str }
type Same = module { export pure same(row: rows.Row[Int]) -> rows.Row[Int] }
type Forged = module { export pure wrap(x: rows.Row[Int]) -> other.Row[Str] }
type ForgedSame = module { export pure same(row: rows.Row[Int]) -> other.Row[Int] }
let raw = module.load(Path(args[0]))?
let items: List[rows.Row[Int]] = [{value: 3}]
let row: rows.Row[Int] = {value: 5}
match raw.require(Select) { Ok(selected) => print selected.select("kept", items); Err(error) => print f"select {error.message}" }
match raw.require(Same) { Ok(same) => print f"{same.same(row).value}"; Err(error) => print f"same {error.message}" }
match raw.require(Forged) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged generalized" }
match raw.require(ForgedSame) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged monomorphic" }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "kept\n5\n", output.stdout
}

const STATES = "##! States.\n## State.\nexport enum State { On, Off }\n"
const OTHER_STATES = "##! Other states.\n## State.\nexport enum State { On, Off }\n"

const ALIAS_EXPORTS = """##! Alias exports.
use states
use other_states
## Row.
export type P = {a: Int, s: states.State}
## Row with another enum.
export type Q = {a: Int, s: other_states.State}
## Returns a row.
export pure f() -> P { {a: 1, s: states.On} }
## Returns a row with another enum.
export pure g() -> Q { {a: 2, s: other_states.On} }
"""

test test_callable_export_accepts_a_record_alias_with_an_enum_field { |ctx|
  let root = test.temp_dir(ctx, name: "module-alias-enum")?
  fp"{root}/states.xsh".write(STATES)
  fp"{root}/other_states.xsh".write(OTHER_STATES)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(ALIAS_EXPORTS)
  let output = test.expect(ctx, """use states
type P = {a: Int, s: states.State}
type Direct = module { export pure f() -> P }
type Forged = module { export pure g() -> P }
let raw = module.load(Path(args[0]))?
match raw.require(Direct) { Ok(m) => print f"{m.f().a}"; Err(error) => print f"direct {error.message}" }
match raw.require(Forged) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged enum" }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "1\n", output.stdout
}

const SELECT_ITEM = """##! Item exports.
use item
## Returns its payload.
export pure select(payload, row: item.Item) {
  let _ = row
  payload
}
## Returns its row.
export pure same(row: item.Item) -> item.Item { row }
"""

test test_generalized_export_names_a_plain_schema_of_another_module { |ctx|
  let cases = [
    {name: "plain", item: "##! Item.\n## Row.\nexport type Item = {value: Int}\n", row: "{value: 3}"},
    {name: "nominal", item: "##! Item.\n## Row.\nexport nominal type Item = {value: Int}\n", row: "item.Item(value: 3)"},
    {name: "defaulted", item: "##! Item.\n## Row.\nexport type Item = {value: Int = 0}\n", row: "{value: 3}"},
    {name: "enum", item: "##! Item.\nuse states\n## Row.\nexport type Item = {value: Int, s: states.State}\n", row: "{value: 3, s: states.On}"},
  ]
  for case in cases {
    let root = test.temp_dir(ctx, name: f"module-generalized-plain-{case.name}")?
    fp"{root}/states.xsh".write(STATES)
    fp"{root}/item.xsh".write(case.item)
    let plugin = fp"{root}/plugin.xsh"
    plugin.write(SELECT_ITEM)
    let source = SELECT_ITEM_CALLER.replace("ROW", with: case.row)
    let caller = if case.name == "enum" { f"use states\n{source}" } else { source }
    let output = test.expect(ctx, caller, status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
    assert output.stdout == "kept 3\n", f"{case.name}: {output.stdout}"
  }
}

const INNER = """##! Inner.
use rows
## Returns its row.
export pure same(row: rows.Row[Int]) -> rows.Row[Int] { row }
"""

const OUTER = """##! Outer.
## The inner module.
export let sub = module.load(Path("INNER"))?
"""

test test_nested_module_contract_keeps_a_retained_schema_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-nested-schema")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/inner.xsh".write(INNER)
  let outer = fp"{root}/outer.xsh"
  outer.write(OUTER.replace("INNER", with: f"{root}/inner.xsh"))
  let output = test.expect(ctx, """use rows
use other
type Inner = module { export pure same(row: rows.Row[Int]) -> rows.Row[Int] }
type Outer = module { export let sub: Inner }
type ForgedInner = module { export pure same(row: rows.Row[Int]) -> other.Row[Int] }
type ForgedOuter = module { export let sub: ForgedInner }
let raw = module.load(Path(args[0]))?
let row: rows.Row[Int] = {value: 5}
match raw.require(Outer) { Ok(m) => print f"{m.sub.same(row).value}"; Err(error) => print f"outer {error.message}" }
match raw.require(ForgedOuter) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged nested" }
""", status: 0, args: [f"{outer}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "5\n", output.stdout
}

const WRAPPED_EXPORTS = """##! Wrapped callable exports.
use rows
pure same(x: rows.Row[Int]) -> rows.Row[Int] { x }
## Callbacks.
export let cbs: NonEmpty[pure(x: rows.Row[Int]) -> rows.Row[Int]] = [same]
"""

test test_validated_value_export_keeps_a_retained_schema_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-validated-schema")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(WRAPPED_EXPORTS)
  let output = test.expect(ctx, """use rows
use other
type Forged = module { export let cbs: NonEmpty[pure(x: rows.Row[Int]) -> other.Row[Str]] }
let raw = module.load(Path(args[0]))?
match raw.require(Forged) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged validated" }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "", output.stdout
}

const UNION_EXPORTS = """##! Union exports.
use rows
## Returns its argument.
export pure same(r: Union[rows.Row[Int], Str]) -> Union[rows.Row[Int], Str] { r }
## Returns its argument.
export pure wrap(x) { x }
pure keep(r: Union[rows.Row[Int], Str]) -> Union[rows.Row[Int], Str] { r }
## Callbacks.
export let cbs: List[pure(r: Union[rows.Row[Int], Str]) -> Union[rows.Row[Int], Str]] = [keep]
"""

test test_union_member_keeps_a_retained_schema_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-union-schema")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(UNION_EXPORTS)
  let output = test.expect(ctx, """use rows
use other
type Same = module {
  export pure same(r: Union[rows.Row[Int], Str]) -> Union[rows.Row[Int], Str]
  export let cbs: List[pure(r: Union[rows.Row[Int], Str]) -> Union[rows.Row[Int], Str]]
}
type ForgedReturn = module { export pure same(r: Union[rows.Row[Int], Str]) -> Union[other.Row[Str], Str] }
type ForgedParameter = module { export pure same(r: Union[other.Row[Str], Str]) -> Union[rows.Row[Int], Str] }
type ForgedWrap = module { export pure wrap(x: Union[rows.Row[Int], Str]) -> Union[other.Row[Str], Str] }
type ForgedValue = module { export let cbs: List[pure(r: Union[rows.Row[Int], Str]) -> Union[other.Row[Str], Str]] }
pure show(v: Union[rows.Row[Int], Str]) -> Str { if v is Str { v } else { "row" } }
let raw = module.load(Path(args[0]))?
let row: rows.Row[Int] = {value: 5}
match raw.require(Same) {
  Ok(m) => print f"{show(m.same("s"))} {show(m.same(row))} {show(m.cbs[0](row))}"
  Err(error) => print f"same {error.message}"
}
match raw.require(ForgedReturn) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged return" }
match raw.require(ForgedParameter) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged parameter" }
match raw.require(ForgedWrap) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged wrap" }
match raw.require(ForgedValue) { Err(error) => assert error is MismatchedExport; Ok(_) => print "forged value" }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "s row row\n", output.stdout
}

const INNER_CALLABLES = """##! Inner callables.
## Increments.
export pure inc(x: Int) -> Int { x + 1 }
## Returns its argument.
export pure wrap(x) { x }
"""

const FORWARDED = """##! Forwards a static namespace.
use inner
## The inner module.
export let sub = inner
## Handlers from the inner module.
export let handlers = [inner.inc]
"""

const LOADED = """##! Forwards a loaded module.
## The inner module.
export let sub = module.load(Path("INNER"))?
"""

test test_nested_module_values_satisfy_their_contracts { |ctx|
  let root = test.temp_dir(ctx, name: "module-nested-values")?
  fp"{root}/inner.xsh".write(INNER_CALLABLES)
  fp"{root}/forwarded.xsh".write(FORWARDED)
  fp"{root}/loaded.xsh".write(LOADED.replace("INNER", with: f"{root}/inner.xsh"))
  let output = test.expect(ctx, """type Inner = module {
  export pure inc(x: Int) -> Int
  export pure wrap(x: Int) -> Int
}
type Forwarded = module {
  export let sub: Inner
  export let handlers: List[pure(x: Int) -> Int]
}
type Loaded = module { export let sub: Inner }
let forwarded = module.load(Path(args[0]))?.require(Forwarded)?
let loaded = module.load(Path(args[1]))?.require(Loaded)?
print f"{forwarded.sub.inc(1)} {forwarded.sub.wrap(2)} {forwarded.handlers[0](3)} {loaded.sub.inc(4)} {loaded.sub.wrap(5)}"
""", status: 0, args: [f"{root}/forwarded.xsh", f"{root}/loaded.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "2 2 4 5 5\n", output.stdout
}

const SETTINGS = """##! Settings.
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
## The same content under another name.
export type Same = {name: Str, level: Int = 1}
## An alias of the settings.
export type Alias = Settings
## No default.
export type Bare = {name: Str, level: Int}
## Another default.
export type Higher = {name: Str, level: Int = 2}
## A list that may be empty.
export type Plain = {xs: List[Int], level: Int = 1}
## A list that holds at least one item.
export type Filled = {xs: NonEmpty[Int], level: Int = 1}
"""

const SETTINGS_EXPORTS = """##! Settings exports.
use settings
pure tune_settings(s: settings.Settings) -> settings.Settings { s }
pure fill_settings(f: settings.Filled) -> settings.Filled { f }
## Tunes settings.
export pure tune(s: settings.Settings) -> settings.Settings { s }
## Tunes settings, exported as a value.
export let tuned = tune_settings
## Fills settings.
export pure fill(f: settings.Filled) -> settings.Filled { f }
## Fills settings, exported as a value.
export let filled = fill_settings
"""

# A contract and an export agree on a retained schema when the two schemas
# have the same content, whatever they are named; a callable export and a
# value export of a callable take the same rule.
test test_contract_and_export_agree_on_a_retained_schema_by_content { |ctx|
  let root = test.temp_dir(ctx, name: "module-schema-content")?
  fp"{root}/settings.xsh".write(SETTINGS)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(SETTINGS_EXPORTS)
  let output = test.expect(ctx, """use settings
type Local = {name: Str, level: Int = 1}
type LocalFilled = {xs: NonEmpty[Int], level: Int = 1}
type SameC = module { export pure tune(s: settings.Same) -> settings.Same }
type SameV = module { export let tuned: pure(s: settings.Same) -> settings.Same }
type LocalC = module { export pure tune(s: Local) -> Local }
type LocalV = module { export let tuned: pure(s: Local) -> Local }
type AliasC = module { export pure tune(s: settings.Alias) -> settings.Alias }
type AliasV = module { export let tuned: pure(s: settings.Alias) -> settings.Alias }
type FilledC = module { export pure fill(f: LocalFilled) -> LocalFilled }
type FilledV = module { export let filled: pure(f: LocalFilled) -> LocalFilled }
type BareC = module { export pure tune(s: settings.Bare) -> settings.Bare }
type BareV = module { export let tuned: pure(s: settings.Bare) -> settings.Bare }
type HigherC = module { export pure tune(s: settings.Higher) -> settings.Higher }
type HigherV = module { export let tuned: pure(s: settings.Higher) -> settings.Higher }
type PlainC = module { export pure fill(f: settings.Plain) -> settings.Plain }
type PlainV = module { export let filled: pure(f: settings.Plain) -> settings.Plain }
let raw = module.load(Path(args[0]))?
let same_c = raw.require(SameC)?
let same_v = raw.require(SameV)?
let local_c = raw.require(LocalC)?
let local_v = raw.require(LocalV)?
let alias_c = raw.require(AliasC)?
let alias_v = raw.require(AliasV)?
let filled_c = raw.require(FilledC)?
let filled_v = raw.require(FilledV)?
let filled = LocalFilled(xs: [1])
print f"{same_c.tune(settings.Same(name: "a")).level} {same_v.tuned(settings.Same(name: "b")).level}"
print f"{local_c.tune(Local(name: "c")).level} {local_v.tuned(Local(name: "d")).level}"
print f"{alias_c.tune(settings.Settings(name: "e")).level} {alias_v.tuned(settings.Settings(name: "f")).level}"
print f"{filled_c.fill(filled).level} {filled_v.filled(filled).level}"
match raw.require(BareC) { Ok(_) => print "bare callable accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(BareV) { Ok(_) => print "bare value accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(HigherC) { Ok(_) => print "higher callable accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(HigherV) { Ok(_) => print "higher value accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(PlainC) { Ok(_) => print "plain callable accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(PlainV) { Ok(_) => print "plain value accepted"; Err(error) => assert error is MismatchedExport }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "1 1\n1 1\n1 1\n1 1\n", output.stdout
}

const WRAP_ONLY = "##! Wraps.\n## Returns its argument.\nexport pure wrap(x) { x }\n## Returns the first item.\nexport pure first(xs) { xs[0] }\n"
const SCHEMA_KINDS = """##! Schema kinds.
## Unsigned.
export type Count = {n: UInt}
## Defaulted.
export type Port = {port: Int = 80}
## Refined.
export type Filled = {xs: NonEmpty[Int]}
## Nominal.
export nominal type Token = {id: Int}
## Plain.
export type Plain = {n: Int}
"""

# A generalized export that names no schema of its own takes a contract that
# names a retained schema: the export's body never sees the schema, and the
# caller's own checks keep each argument to it.
test test_generalized_export_takes_a_retained_schema_it_does_not_name { |ctx|
  let root = test.temp_dir(ctx, name: "module-generalized-retained")?
  fp"{root}/kinds.xsh".write(SCHEMA_KINDS)
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(WRAP_ONLY)
  let output = test.expect(ctx, """use kinds
type CountC = module { export pure wrap(x: kinds.Count) -> kinds.Count }
type PortC = module { export pure wrap(x: kinds.Port) -> kinds.Port }
type FilledC = module { export pure wrap(x: kinds.Filled) -> kinds.Filled }
type TokenC = module { export pure wrap(x: kinds.Token) -> kinds.Token }
type PlainC = module { export pure wrap(x: kinds.Plain) -> kinds.Plain }
type FirstC = module { export pure first(xs: List[kinds.Port]) -> kinds.Port }
let raw = module.load(Path(args[0]))?
let count = raw.require(CountC)?
let port = raw.require(PortC)?
let filled = raw.require(FilledC)?
let token = raw.require(TokenC)?
let plain = raw.require(PlainC)?
let first = raw.require(FirstC)?
let counted: kinds.Count = {n: 3}
let listed: kinds.Filled = {xs: [4]}
print f"{count.wrap(counted).n} {port.wrap(kinds.Port()).port} {filled.wrap(listed).xs[0]} {token.wrap(kinds.Token(id: 5)).id} {plain.wrap({n: 6}).n} {first.first([kinds.Port(port: 7)]).port}"
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "3 80 4 5 6 7\n", output.stdout
}

const NARROW_RETURNS = """##! Narrow returns.
use rows
## Text only.
export pure s(x: Int) -> Str { "s" }
## A row only.
export pure r(x: Int) -> rows.Row[Int] { {value: x} }
## The members reordered.
export pure u(x: Int) -> Union[Str, rows.Row[Int]] { "s" }
"""

# An export may return one member of the contract's union, or the value
# side of its optional; that member's schema is the one it must keep.
test test_narrower_return_keeps_the_schema_of_the_member_it_matches { |ctx|
  let root = test.temp_dir(ctx, name: "module-narrow-union-return")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/narrow.xsh".write(NARROW_RETURNS)
  let loaded = test.expect(ctx, UNION_RETURN_CONTRACTS + """let raw = module.load(Path(args[0]))?
match raw.require(S) { Ok(_) => print "accepted"; Err(error) => print $error.message }
match raw.require(R) { Ok(_) => print "accepted"; Err(error) => print $error.message }
match raw.require(O) { Ok(_) => print "accepted"; Err(error) => print $error.message }
match raw.require(Wrong) { Ok(_) => print "wrong member accepted"; Err(error) => assert error is MismatchedExport }
match raw.require(Reordered) { Ok(_) => print "reordered accepted"; Err(error) => assert error is MismatchedExport }
""", status: 0, args: [f"{root}/narrow.xsh"], env: {XSH_MODULE_PATH: root})?
  assert loaded.stdout == "accepted\naccepted\naccepted\n", loaded.stdout
  for contract in ["S", "R", "O"] {
    let output = test.expect(ctx, f"use narrow\n{UNION_RETURN_CONTRACTS}let m: {contract} = narrow\nprint \"static\"\n", status: 0, env: {XSH_MODULE_PATH: root})?
    assert output.stdout == "static\n", f"{contract}: {output.stdout}"
  }
  for contract in ["Wrong", "Reordered"] {
    test.expect(ctx, f"use narrow\n{UNION_RETURN_CONTRACTS}let m: {contract} = narrow\n", status: 2, stderr: ["check.type-mismatch"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
  }
}

const WIDE_PARAMETERS = """##! Wide parameters.
use rows
## A row or text.
export pure w(x: Union[rows.Row[Int], Str]) -> Int { 1 }
## A row or none.
export pure o(x: rows.Row[Int]?) -> Int { 1 }
"""

# An export parameter may widen the contract's to a union or an optional;
# the member that is the contract's type holds the contract's schema.
test test_wider_parameter_keeps_the_schema_of_the_member_it_holds { |ctx|
  let root = test.temp_dir(ctx, name: "module-wide-union-parameter")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/wide.xsh".write(WIDE_PARAMETERS)
  let loaded = test.expect(ctx, WIDE_PARAMETER_CONTRACTS + """let raw = module.load(Path(args[0]))?
match raw.require(W) { Ok(m) => print m.w({value: 1}); Err(error) => print $error.message }
match raw.require(O) { Ok(m) => print m.o({value: 1}); Err(error) => print $error.message }
match raw.require(Wrong) { Ok(_) => print "wrong schema accepted"; Err(error) => assert error is MismatchedExport }
""", status: 0, args: [f"{root}/wide.xsh"], env: {XSH_MODULE_PATH: root})?
  assert loaded.stdout == "1\n1\n", loaded.stdout
  for contract in ["W", "O"] {
    let output = test.expect(ctx, f"use wide\n{WIDE_PARAMETER_CONTRACTS}let m: {contract} = wide\nprint \"static\"\n", status: 0, env: {XSH_MODULE_PATH: root})?
    assert output.stdout == "static\n", f"{contract}: {output.stdout}"
  }
  test.expect(ctx, f"use wide\n{WIDE_PARAMETER_CONTRACTS}let m: Wrong = wide\n", status: 2, stderr: ["check.type-mismatch"], env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
}

const HOLDER_SHAPES = """##! Holder shapes.
use rows
use other
## Honest holder.
export type H = {f: pure(r: rows.Row[Int]) -> rows.Row[Int]}
## Forged holder.
export type G = {f: pure(r: other.Row[Str]) -> other.Row[Str]}
"""

const HOLDER_EXPORTS = """##! Holders.
use rows
use hs
pure keep(r: rows.Row[Int]) -> rows.Row[Int] { r }
let h: hs.H = {f: keep}
## A holder in a union.
export let inu: Union[hs.H, Str] = h
"""

# A callable inside a union member keeps its retained schema contract as it
# does outside a union.
test test_union_member_callable_keeps_a_retained_schema_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-union-member-callable")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/hs.xsh".write(HOLDER_SHAPES)
  let plugin = fp"{root}/holders.xsh"
  plugin.write(HOLDER_EXPORTS)
  let output = test.expect(ctx, """use hs
type Honest = module { export let inu: Union[hs.H, Str] }
type Forged = module { export let inu: Union[hs.G, Str] }
let raw = module.load(Path(args[0]))?
match raw.require(Honest) { Ok(_) => print "honest accepted"; Err(error) => print $error.message }
match raw.require(Forged) { Ok(_) => print "forged accepted"; Err(error) => assert error is MismatchedExport }
""", status: 0, args: [f"{plugin}"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "honest accepted\n", output.stdout
}

const PLAIN_HOLDER_EXPORTS = """##! Holders.
use rows
use hs
pure keep(r: rows.Row[Int]) -> rows.Row[Int] { r }
let h: hs.H = {f: keep}
## A holder.
export let plain: hs.H = {f: keep}
## A holder inferred from its callable field.
export let inferred = {f: keep}
## A holder in a union.
export let inu: Union[hs.H, Str] = h
## A holder without an annotation.
export let ua = h
"""

# A statically imported module meets a contract that holds a callable inside
# a value entry where `.require` of the same module does.
test test_static_module_holds_a_callable_inside_a_value_entry { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-held-callable")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/hs.xsh".write(HOLDER_SHAPES)
  fp"{root}/holders.xsh".write(PLAIN_HOLDER_EXPORTS)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  for entry in ["plain: hs.H", "inferred: hs.H", "inu: Union[hs.H, Str]", "ua: hs.H"] {
    let output = test.expect(ctx, f"use hs\nuse holders\ntype K = module {{ export let {entry} }}\npure need(m: K) -> Int {{ 1 }}\nprint need(holders)\n", status: 0, env: vars)?
    assert output.stdout == "1\n", f"{entry}: {output.stdout}"
  }
  let inferred_loaded = test.expect(ctx, """use hs
type K = module { export let inferred: hs.H }
let m = module.load(Path(args[0]))?.require(K)?
print "accepted"
""", status: 0, args: [f"{root}/holders.xsh"], env: vars)?
  assert inferred_loaded.stdout == "accepted\n", inferred_loaded.stdout
  for entry in ["plain: hs.G", "inferred: hs.G", "inu: Union[hs.G, Str]", "ua: hs.G"] {
    let contract = f"use hs\ntype K = module {{ export let {entry} }}\n"
    let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(K) { Ok(_) => print \"accepted\"; Err(error) => assert error is MismatchedExport }\n", status: 0, args: [f"{root}/holders.xsh"], env: vars)?
    assert loaded.stdout == "", f"{entry}: {loaded.stdout}"
    let mismatch = if entry == "inferred: hs.G" {
      ["check.type-mismatch", "mismatched export `inferred.f`", "schema declarations"]
    } else { ["check.type-mismatch", "found module `holders`"] }
    test.expect(ctx, f"use holders\n{contract}pure need(m: K) -> Int {{ 1 }}\nprint need(holders)\n", status: 2, stderr: mismatch, env: vars)?
  }
}

const COMPOSITE_HOLDER_EXPORTS = """##! Composite holders.
use rows
use other
use hs
pure keep(r: rows.Row[Int]) -> rows.Row[Int] { r }
pure alternate(r: other.Row[Str]) -> other.Row[Str] { r }
pure mk() -> hs.H { {f: keep} }
let h: hs.H = {f: keep}
let g: hs.G = {f: alternate}
## A list.
export let ul = [h]
## A join.
export let uj = if true { h } else { mk() }
## A list of two distinct declared schemas.
export let mixed = [h, g]
"""

test test_static_module_compares_list_and_joined_holder_schemas { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-composite-holder")?
  fp"{root}/rows.xsh".write(ROWS)
  fp"{root}/other.xsh".write(OTHER)
  fp"{root}/hs.xsh".write(HOLDER_SHAPES)
  let plugin = fp"{root}/holders.xsh"
  plugin.write(COMPOSITE_HOLDER_EXPORTS)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  for entry in ["ul: List[hs.H]", "uj: hs.H"] {
    let contract = f"use hs\ntype K = module {{ export let {entry} }}\n"
    let static_result = test.expect(ctx, "use holders\n" + contract + "pure need(m: K) -> Int { 1 }\nprint need(holders)\n", status: 0, env: vars)?
    assert static_result.stdout == "1\n", static_result.stdout
    let loaded = test.expect(ctx, contract + "let m = module.load(Path(args[0]))?.require(K)?\nprint \"accepted\"\n", status: 0, args: [f"{plugin}"], env: vars)?
    assert loaded.stdout == "accepted\n", loaded.stdout
  }
  for entry in ["ul: List[hs.G]", "uj: hs.G", "mixed: List[hs.H]", "mixed: List[hs.G]"] {
    let contract = f"use hs\ntype K = module {{ export let {entry} }}\n"
    test.expect(ctx, "use holders\n" + contract + "pure need(m: K) -> Int { 1 }\nprint need(holders)\n", status: 2, stderr: ["check.type-mismatch", "schema declarations"], env: vars)?
    let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(K) { Ok(_) => print \"accepted\"; Err(error) => { assert error is MismatchedExport; print \"refused\" } }\n", status: 0, args: [f"{plugin}"], env: vars)?
    assert loaded.stdout == "refused\n", loaded.stdout
  }
}

# A statically imported generalized export is instantiated at the contract's
# entry as `.require` instantiates it: an entry it instantiates at holds in
# every form, and one it cannot instantiate at is refused on both routes.
test test_static_generalized_export_is_instantiated_at_the_contract { |ctx|
  let root = test.temp_dir(ctx, name: "module-static-generalized")?
  fp"{root}/kinds.xsh".write(SCHEMA_KINDS)
  fp"{root}/wraps.xsh".write(WRAP_ONLY)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let entries = [
    {entry: "export pure wrap(x: kinds.Port) -> kinds.Port", outcome: "accepted"},
    {entry: "export pure first(xs: List[kinds.Count]) -> kinds.Count", outcome: "accepted"},
    {entry: "export pure wrap(x: Int) -> Int", outcome: "accepted"},
    {entry: "export pure wrap(x: Int) -> Str", outcome: "refused"},
    {entry: "export pure first(xs: List[kinds.Port]) -> kinds.Count", outcome: "refused"},
  ]
  for case in entries {
    let contract = f"use kinds\ntype C = module {{ {case.entry} }}\n"
    let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(C) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, args: [f"{root}/wraps.xsh"], env: vars)?
    assert loaded.stdout == f"{case.outcome}\n", f"{case.entry}: {loaded.stdout}"
    for form in ["let m: C = wraps", "pure need(m: C) -> Int { 1 }\nlet n = need(wraps)", "let ms: List[C] = [wraps]"] {
      if case.outcome == "accepted" {
        let output = test.expect(ctx, f"use wraps\n{contract}{form}\nprint \"accepted\"\n", status: 0, env: vars)?
        assert output.stdout == "accepted\n", f"{case.entry} {form}: {output.stdout}"
      } else {
        test.expect(ctx, f"use wraps\n{contract}{form}\n", status: 2, stderr: ["check.type-mismatch", "found module `wraps`"], env: vars)?
      }
    }
  }
}
