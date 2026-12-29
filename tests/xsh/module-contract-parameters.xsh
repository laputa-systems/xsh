const TOKENS = "##! Tokens.\n## Token.\nexport nominal type Token = {id: Int}\n"

const CONTRACTS = """##! Contracts.
## Increments.
export type Inc = module { export pure inc(x: Int) -> Int }
"""

const PLUGIN = """##! Plugin.
use tokens
use contracts
## Keeps a token.
export pure keep(t: tokens.Token) -> tokens.Token { t }
## Runs a callback.
export pure run_cb(f: pure(x: Int) -> Int) -> Int { f(1) }
## Uses a module.
export pure use_mod(m: contracts.Inc) -> Int { m.inc(1) }
## Pair.
export type Pair = {a: Int, b: Int}
## Reads a field.
export pure pick(r: Pair) -> Int { r.b }
"""

const INC = "##! Increment.\n## Increments.\nexport pure inc(x: Int) -> Int { x + 1 }\n"

const SCALARS = """##! Scalars.
## Pair.
export type Pair = {a: Int, b: Int}
## Reads the field the narrow record has.
export pure first(r: Pair) -> Int { r.a }
## Ignores its record.
export pure seven(r: Pair) -> Int { 7 }
## Ignores its text.
export pure eight(s: Str) -> Int { 8 }
## Ignores its number.
export pure nine(n: Int) -> Str { "nine" }
"""

const NARROW_SCALARS = """use scalars
type One = {a: Int}
type Narrow = module {
  export pure first(r: One) -> Int
  export pure seven(r: Any) -> Int
  export pure eight(s: Any) -> Int
  export pure nine(n: Any) -> Str
}
let m = scalars.require(Narrow)?
print "accepted"
"""

const WIDE_CONTRACTS = """use kinds
type P = module { export pure num(n: kinds.Port) -> Int }
type T = module { export pure show(s: kinds.Token) -> Str }
type C = module { export pure show(s: kinds.Cnt) -> Str }
type S = module { export pure show(s: kinds.Settings) -> Str }
"""

proc plugin_root(ctx: TestContext, name: Str) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/tokens.xsh".write(TOKENS)
  fp"{root}/contracts.xsh".write(CONTRACTS)
  fp"{root}/inc_mod.xsh".write(INC)
  fp"{root}/plugin.xsh".write(PLUGIN)
  Ok(root)
}

test test_contract_parameters_as_declared_are_accepted { |ctx|
  let root = plugin_root(ctx, "contract-parameters-exact")?
  let output = test.expect(ctx, """use tokens
use contracts
use inc_mod
type Pair = {a: Int, b: Int}
type Exact = module {
  export pure keep(t: tokens.Token) -> tokens.Token
  export pure run_cb(f: pure(x: Int) -> Int) -> Int
  export pure use_mod(m: contracts.Inc) -> Int
  export pure pick(r: Pair) -> Int
}
let m = module.load(Path(args[0]))?.require(Exact)?
pure inc(x: Int) -> Int { x + 1 }
print f"{m.keep(tokens.Token(id: 4)).id} {m.run_cb(inc)} {m.use_mod(inc_mod)} {m.pick({a: 1, b: 2})}"
""", status: 0, args: [f"{root}/plugin.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "4 2 2 2\n", output.stdout
}

test test_contract_cannot_widen_a_nominal_parameter { |ctx|
  let root = plugin_root(ctx, "contract-parameters-nominal")?
  let output = test.expect(ctx, """use tokens
type Id = {id: Int}
type Forged = module { export pure keep(t: Id) -> tokens.Token }
match module.load(Path(args[0]))?.require(Forged) {
  Ok(m) => {
    let fake: tokens.Token = m.keep({id: 42})
    print f"forged {fake.id}"
  }
  Err(error) => {
    assert error is MismatchedExport
    print $error.message
  }
}
""", status: 0, args: [f"{root}/plugin.xsh"], env: {XSH_MODULE_PATH: root})?
  assert "mismatched export `keep`" in output.stdout, output.stdout
}

test test_contract_cannot_widen_a_callable_parameter { |ctx|
  let root = plugin_root(ctx, "contract-parameters-callable")?
  let output = test.expect(ctx, """type Kind = module { export pure run_cb(f: Pure) -> Int }
type Anything = module { export pure run_cb(f: Any) -> Int }
pure shout(x: Str) -> Str { x }
let raw = module.load(Path(args[0]))?
match raw.require(Kind) {
  Ok(m) => print f"kind {m.run_cb(shout)}"
  Err(error) => { assert error is MismatchedExport; print "kind refused" }
}
match raw.require(Anything) {
  Ok(m) => print f"any {m.run_cb(shout)}"
  Err(error) => { assert error is MismatchedExport; print "any refused" }
}
""", status: 0, args: [f"{root}/plugin.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "kind refused\nany refused\n", output.stdout
}

test test_contract_cannot_widen_a_module_parameter { |ctx|
  let root = plugin_root(ctx, "contract-parameters-module")?
  let output = test.expect(ctx, """type Wider = module { export pure inc(x: Int) -> Any }
type Open = module { export pure use_mod(m: Wider) -> Int }
type Anything = module { export pure use_mod(m: Any) -> Int }
let raw = module.load(Path(args[0]))?
match raw.require(Open) {
  Ok(_) => print "open accepted"
  Err(error) => { assert error is MismatchedExport; print "open refused" }
}
match raw.require(Anything) {
  Ok(_) => print "any accepted"
  Err(error) => { assert error is MismatchedExport; print "any refused" }
}
""", status: 0, args: [f"{root}/plugin.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "open refused\nany refused\n", output.stdout
}

# A record parameter is checked field by field when the call runs, so a
# contract may still declare fewer fields than the export reads; the call
# with too few fields fails there.
test test_contract_may_widen_a_record_parameter_checked_at_the_call { |ctx|
  let root = plugin_root(ctx, "contract-parameters-record")?
  let output = test.expect(ctx, """type One = {a: Int}
type Narrow = module { export pure pick(r: One) -> Int }
let m = module.load(Path(args[0]))?.require(Narrow)?
print "accepted"
let r: One = {a: 1}
print m.pick(r)
""", status: 3, args: [f"{root}/plugin.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "accepted\n", output.stdout
  assert "type-error" in output.stderr, output.stderr
}

# A module of the same program takes the same call check as a loaded one:
# a body that reads only some of its parameter, or none of it, still refuses
# an argument its declared parameter does not admit.
test test_widened_parameters_of_a_used_module_are_checked_at_the_call { |ctx|
  let root = test.temp_dir(ctx, name: "contract-parameters-scalars")?
  fp"{root}/scalars.xsh".write(SCALARS)
  let calls = [
    "let r: One = {a: 1}\nprint m.first(r)",
    "print m.seven(\"text\")",
    "print m.eight(1)",
    "print m.nine(\"text\")",
  ]
  for call in calls {
    let output = test.expect(ctx, NARROW_SCALARS + call + "\n", status: 3, env: {XSH_MODULE_PATH: root})?
    assert output.stdout == "accepted\n", f"{call}: {output.stdout}"
    assert "type-error" in output.stderr, f"{call}: {output.stderr}"
  }
}

const VALUE_PICK = """##! A callable exported as a value.
## A record.
export type A = {a: Int}
pure pick_a(r: A) -> Int { r.a }
## Reads a field.
export pure pick(r: A) -> Int { r.a }
## Reads a field, exported as a value.
export let f = pick_a
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
pure tune_settings(s: Settings) -> Settings { s }
## Tunes settings.
export pure tune(s: Settings) -> Settings { s }
## Tunes settings, exported as a value.
export let tuned = tune_settings
pure first_item(xs: NonEmpty[Int]) -> Int { xs[0] }
## Reads the first item, exported as a value.
export let first = first_item
"""

# A value export of a callable takes the parameter rule of a callable
# export: a contract may name a narrower record or `Any` for either, and
# neither takes a contract whose schema differs in content.
test test_value_callable_export_takes_the_rule_of_a_callable_export { |ctx|
  let root = test.temp_dir(ctx, name: "contract-parameters-value-callable")?
  fp"{root}/value_pick.xsh".write(VALUE_PICK)
  let output = test.expect(ctx, """use value_pick
type One = {a: Int, b: Int}
type Other = {name: Str, level: Int}
type WrongValue = module { export let tuned: pure(s: Other) -> Other }
type Tunes = module {
  export pure tune(s: value_pick.Settings) -> value_pick.Settings
  export let tuned: pure(s: value_pick.Settings) -> value_pick.Settings
}
type Contracts = module {
  export pure pick(r: One) -> Int
  export let f: pure(r: One) -> Int
}
type Dynamic = module {
  export pure pick(r: Any) -> Int
  export let f: pure(r: Any) -> Int
}
let raw = module.load(Path(args[0]))?
let m = raw.require(Contracts)?
let r: One = {a: 1, b: 2}
print f"{m.pick(r)} {m.f(r)}"
match raw.require(Dynamic) { Ok(_) => print "dynamic accepted"; Err(error) => print f"dynamic {error.message}" }
let tunes = raw.require(Tunes)?
print f"{tunes.tune(value_pick.Settings(name: "a")).level} {tunes.tuned(value_pick.Settings(name: "b")).level}"
print (raw.require(Tunes)?.tune(value_pick.Settings(name: "c")).level)
print (raw.require(Tunes)?.tuned(value_pick.Settings(name: "d")).level)
match raw.require(WrongValue) { Ok(_) => print "value accepted"; Err(error) => assert error is MismatchedExport }
""", status: 0, args: [f"{root}/value_pick.xsh"], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "1 1\ndynamic accepted\n1 1\n1\n1\n", output.stdout
}

# A statically imported module meets a contract entry that holds a callable
# exactly where `.require` of the same module does, in both directions.
test test_static_value_callable_entries_agree_with_require { |ctx|
  let root = test.temp_dir(ctx, name: "contract-parameters-static-value-callable")?
  fp"{root}/value_pick.xsh".write(VALUE_PICK)
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let header = "use value_pick\ntype One = {a: Int, b: Int}\ntype Other = {name: Str, level: Int}\n"
  let contracts = [
    "type K = module { export let tuned: pure(s: value_pick.Settings) -> value_pick.Settings }",
    "type K = module { export let tuned: pure(s: Other) -> Other }",
    "type K = module { export let first: pure(xs: List[Int]) -> Int }",
    "type K = module { export let f: pure(r: One) -> Int }",
    "type K = module { export let f: pure(r: Any) -> Int }",
    "type K = module { export pure tuned(s: Other) -> Other }",
  ]
  var outcomes = []
  for contract in contracts {
    let loaded = test.expect(ctx, header + contract + "\nmatch module.load(Path(args[0]))?.require(K) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, args: [f"{root}/value_pick.xsh"], env: vars)?
    outcomes = [@outcomes, loaded.stdout]
    let erased = test.expect(ctx, header + contract + "\nlet raw: Any = value_pick\nmatch raw.require(K) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, env: vars)?
    assert erased.stdout == loaded.stdout, f"{contract}: {erased.stdout}"
    let source = header + contract + "\nlet m: K = value_pick\nprint \"accepted\"\n"
    if loaded.stdout == "accepted\n" {
      test.expect(ctx, source, status: 0, env: vars)?
    } else {
      test.expect(ctx, source, status: 2, stderr: ["check.type-mismatch"], env: vars)?
    }
  }
  assert outcomes == ["accepted\n", "refused\n", "accepted\n", "accepted\n", "accepted\n", "refused\n"], outcomes.join(",")
}

const RETAINED_KINDS = """##! Retained kinds.
## A port.
export type Port = Int range 1..=65535
## A token.
export nominal type Token = {id: Int}
## A count.
export type Cnt = {n: UInt}
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
"""

const WIDE_EXPORTS = """##! Wide exports.
## Takes any number.
export pure num(n: Int) -> Int { n }
## Shows anything.
export pure show(s: Any) -> Str { "shown" }
"""

# A contract may name a retained schema where the export's parameter admits
# every argument the schema admits: the export keeps no schema there to
# disagree with, so the parameter takes the ground rule alone.
test test_contract_may_name_a_retained_schema_an_export_parameter_admits { |ctx|
  let root = test.temp_dir(ctx, name: "contract-parameters-retained-wide")?
  fp"{root}/kinds.xsh".write(RETAINED_KINDS)
  fp"{root}/wide.xsh".write(WIDE_EXPORTS)
  let loaded = test.expect(ctx, WIDE_CONTRACTS + """let raw = module.load(Path(args[0]))?
let p = raw.require(P)?
let t = raw.require(T)?
let c = raw.require(C)?
let s = raw.require(S)?
let cnt: kinds.Cnt = {n: 2}
print f"{p.num(80)} {t.show(kinds.Token(id: 1))} {c.show(cnt)} {s.show(kinds.Settings(name: "a"))}"
""", status: 0, args: [f"{root}/wide.xsh"], env: {XSH_MODULE_PATH: root})?
  assert loaded.stdout == "80 shown shown shown\n", loaded.stdout
  let output = test.expect(ctx, f"use wide\n{WIDE_CONTRACTS}let p: P = wide\nlet t: T = wide\nlet c: C = wide\nlet s: S = wide\nprint t.show(kinds.Token(id: 1))\n", status: 0, env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "shown\n", output.stdout
}

const VARIANCE = """##! Variance exports.
## Takes an Int.
export pure take(s: Int) -> Int { s + 1 }
## Shows anything.
export pure show(s: Any) -> Str { "x" }
## Takes a list of Int.
export pure takes(xs: List[Int]) -> Int { xs[0] + 1 }
## Calls its callback with text.
export pure apply(f: pure(x: Any) -> Int) -> Int { f("text") }
## Returns Any.
export pure give() -> Any { "text" }
## A record of Int.
export type RI = {n: Int}
## Takes a record of Int.
export pure rec(r: RI) -> Int { r.n + 1 }
"""

# `Any` on either side of a parameter is checked at each call against the
# export's own parameter, so a static contract takes it as `.require` does;
# `Any` in a return, or inside a parameter's list, callback or record, is
# refused on both routes.
test test_static_contract_takes_any_in_a_parameter_as_require_does { |ctx|
  let root = test.temp_dir(ctx, name: "contract-parameters-variance")?
  fp"{root}/variance.xsh".write(VARIANCE)
  fp"{root}/shapes.xsh".write("##! Shapes.\n## Any record.\nexport type RA = {n: Any}\n")
  let vars = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let entries = [
    {entry: "export pure take(s: Any) -> Int", outcome: "accepted"},
    {entry: "export pure show(s: Str) -> Str", outcome: "accepted"},
    {entry: "export pure takes(xs: List[Any]) -> Int", outcome: "refused"},
    {entry: "export pure apply(f: pure(x: Int) -> Int) -> Int", outcome: "refused"},
    {entry: "export pure give() -> Int", outcome: "refused"},
    {entry: "export pure rec(r: shapes.RA) -> Int", outcome: "refused"},
  ]
  for case in entries {
    let {entry, outcome, ..} = case
    let contract = f"use shapes\ntype C = module {{ {entry} }}\n"
    let loaded = test.expect(ctx, contract + "match module.load(Path(args[0]))?.require(C) { Ok(_) => print \"accepted\"; Err(_) => print \"refused\" }\n", status: 0, args: [f"{root}/variance.xsh"], env: vars)?
    assert loaded.stdout == f"{outcome}\n", f"{entry}: {loaded.stdout}"
    if outcome == "accepted" {
      let output = test.expect(ctx, f"use variance\n{contract}let m: C = variance\nprint \"accepted\"\n", status: 0, env: vars)?
      assert output.stdout == "accepted\n", f"{entry}: {output.stdout}"
    } else {
      test.expect(ctx, f"use variance\n{contract}let m: C = variance\n", status: 2, env: vars)?
    }
  }
  let call = test.expect(ctx, "use variance\ntype C = module { export pure take(s: Any) -> Int }\nlet m: C = variance\nprint m.take(\"s\")\n", status: 3, env: vars)?
  assert "lowered call expected Int, found Str" in call.stderr, call.stderr
}

test test_declared_any_parameter_differs_from_concrete_module_admission { |ctx|
  let root = test.temp_dir(ctx, name: "contract-any-admission")?
  fp"{root}/inc_mod.xsh".write(INC)
  let header = r"""use inc_mod
type Broad = module { export pure inc(x: Any) -> Int }
type TextArg = module { export pure inc(x: Str) -> Int }
type IntArg = module { export pure inc(x: Int) -> Int }
let broad: Broad = inc_mod
let text_view: TextArg = broad
let int_view: IntArg = broad
let _ = text_view
"""
  let valid = header + r"""assert int_view.inc(4) == 5
let raw = module.load(Path(args[0]))?
assert raw.require(TextArg) is Err(is MismatchedExport)
let concrete = raw.require(IntArg)?
assert concrete.inc(4) == 5
"""
  test.expect(ctx, valid, status: 0, args: [f"{root}/inc_mod.xsh"], env: {XSH_MODULE_PATH: root})?
  test.expect(
    ctx,
    header + "let _ = int_view.inc(\"wrong\")\n",
    status: 2,
    stderr: ["check.type-mismatch"],
    env: {XSH_MODULE_PATH: root},
  )?
}

test test_static_contract_calls_an_exact_generic_export { |ctx|
  let root = test.temp_dir(ctx, name: "static-exact-generic")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Static generic exports.
## Generic payload with a fixed parameter.
export pure value(payload, number: Int) -> Int { let _ = payload; number }
""")
  fp"{root}/other.xsh".write("""##! A second import with the same contract.
let offset = 2
## The export captures the initialized offset from its own module.
export pure value(payload, number: Int) -> Int { let _ = payload; number + offset }
""")
  let prelude = """use plugin
use other
type C = module { export pure value(payload: Str, number: Int) -> Int }
"""
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let args = [f"{plugin}"]

  let controls = test.expect(ctx, prelude + r"""let held: pure(payload: Str, number: Int) -> Int = plugin.value
let loaded = module.load(Path(args[0]))?.require(C)?
print (plugin.value("note", 41))
print (held("note", 41))
print (loaded.value("note", 41))
""", status: 0, env:, args:)?
  assert controls.stdout == "41\n41\n41\n", controls.stdout
  assert controls.stderr == "", controls.stderr

  let wrong = test.expect(ctx, prelude + r"""let m: C = plugin
print (m.value("note", "not an Int"))
""", status: 2, env:, stderr: ["[check.type-mismatch]"])?
  assert wrong.stdout == "", wrong.stdout
  assert "compact.indexed-build" not in wrong.stderr, wrong.stderr

  let binding_only = test.expect(ctx, prelude + r"""let m: C = plugin
if true {
  let m: C = other
  print 42
}
""", status: 0, env:)?
  assert binding_only.stdout == "42\n", binding_only.stdout

  let exact = test.expect(ctx, prelude + r"""let m: C = plugin
print (m.value("note", 41))
if true {
  let m: C = other
  print (m.value("note", 41))
}
print (m.value("note", 41))
""", status: 0, env:)?
  assert exact.stdout == "41\n43\n41\n", exact.stdout
  assert exact.stderr == "", exact.stderr

  let projected = test.expect(ctx, prelude + r"""let m: C = plugin
let outer = m.value
print (outer("note", 41))
if true {
  let m: C = other
  let inner = m.value
  print (inner("note", 41))
}
print (outer("note", 41))
""", status: 0, env:)?
  assert projected.stdout == "41\n43\n41\n", projected.stdout
  assert projected.stderr == "", projected.stderr
}

test test_static_module_argument_supplies_its_generic_export { |ctx|
  let root = test.temp_dir(ctx, name: "static-argument-generic")?
  fp"{root}/plugin.xsh".write("""##! Static generic export.
let offset = 2
## Returns its first argument.
export pure keep(value, number: Int) { let _ = number + offset; value }
""")
  let prelude = """use plugin
type Ints = module { export pure keep(value: Int, number: Int) -> Int }
type Texts = module { export pure keep(value: Str, number: Int) -> Str }
pure number(m: Ints, extra: Int = 1) -> Int { m.keep(40, 0) + extra }
pure text(m: Texts) -> Str { m.keep("kept", 0) }
"""
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let output = test.expect(ctx, prelude + r"""pure inside() -> Str { text(plugin) }
pure again(m: Ints, left: Int) -> Int { if left == 0 { number(m) } else { again(plugin, left - 1) } }
proc show(m: Ints) { print (m.keep(7, 0)) }
print (number(plugin))
print (number(m: plugin, extra: 2))
print (text(plugin))
print (inside())
print (again(plugin, 2))
show(plugin)
let alias = text
print (alias(plugin))
type Reader = pure(m: Ints) -> Int
pure read(reader: Reader) -> Int { reader(plugin) }
pure five(m: Ints) -> Int { m.keep(5, 0) }
print (read(five))
""", status: 0, env:)?
  assert output.stdout == "41\n42\nkept\nkept\n41\n7\nkept\n5\n", output.stdout
  assert output.stderr == "", output.stderr

  let wrong = test.expect(ctx, prelude + r"""type Other = module { export pure keep(value: Int, number: Int) -> Str }
pure other(m: Other) -> Str { m.keep(1, 0) }
print (other(plugin))
""", status: 2, env:, stderr: ["[check.type-mismatch]"])?
  assert wrong.stdout == "", wrong.stdout
}

test test_a_function_binding_supplies_a_static_module_s_generic_export { |ctx|
  let root = test.temp_dir(ctx, name: "static-local-generic")?
  fp"{root}/plugin.xsh".write("""##! Static generic export.
let offset = 2
## Returns its first argument.
export pure keep(value, number: Int) { let _ = number + offset; value }
""")
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let output = test.expect(ctx, r"""use plugin
type Ints = module { export pure keep(value: Int, number: Int) -> Int }
type Texts = module { export pure keep(value: Str, number: Int) -> Str }
pure number(m: Ints) -> Int { m.keep(40, 0) }
pure both(count: Int) -> Str {
  let ints: Ints = plugin
  let texts: Texts = plugin
  if count == 0 { texts.keep("kept", 0) } else { both(ints.keep(count, 0) - 1) }
}
pure inferred(count: Int) { let m: Ints = plugin
  m.keep(count, 0) }
proc show(ready: Bool) {
  if ready {
    let m: Ints = plugin
    let keep = m.keep
    let again = m
    print (keep(7, 0))
    print (number(m))
    print (again.keep(8, 0))
  }
}
print (both(2))
print (inferred(5))
show(true)
""", status: 0, env:)?
  assert output.stdout == "kept\n5\n7\n40\n8\n", output.stdout
  assert output.stderr == "", output.stderr

  let wrong = test.expect(ctx, r"""use plugin
type Other = module { export pure keep(value: Int, number: Int) -> Str }
pure other() -> Str { let m: Other = plugin
  m.keep(1, 0) }
print (other())
""", status: 2, env:, stderr: ["[check.type-mismatch]"])?
  assert wrong.stdout == "", wrong.stdout
}

# The contract reaches the import through whatever declares it: an element, a
# field, a return, a branch, a default, an assignment or an optional.
test test_each_declared_receiver_supplies_a_static_module_s_generic_export { |ctx|
  let root = test.temp_dir(ctx, name: "static-receiver-generic")?
  fp"{root}/wg.xsh".write("""##! Static generic export.
let offset = 0
## Returns its argument.
export pure wrap(x) { let _ = offset; x }
""")
  fp"{root}/plain.xsh".write("""##! Concrete export.
## Returns the next number.
export pure wrap(x: Int) -> Int { x + 1 }
""")
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let output = test.expect(ctx, r"""use wg
use plain
type C = module { export pure wrap(x: Int) -> Int }
type T = module { export pure wrap(x: Str) -> Str }
type Row = {m: C, t: T}
pure tail() -> C { wg }
pure text() -> T { wg }
pure present() -> C? { wg }
pure built() -> Result[C] { Ok(wg) }
proc early(ready: Bool) -> C {
  if ready { return wg }
  plain
}
pure defaulted(k: Int, m: C = wg) -> Int { m.wrap(k) }
pure optional(m: C?, k: Int) -> Int { if m != null { m.wrap(k) } else { 0 } }
pure ordered(k: Int, m: C, t: T) -> Str { t.wrap(f"{m.wrap(k)}") }
pure rest(...ms: List[C]) -> Int { ms[1].wrap(4) }
let items: List[C] = [wg, plain]
let nested: Map[List[C]] = {a: [wg]}
let row: Row = {m: wg, t: wg}
var slot: C = plain
slot = wg
let ready = args.len() == 0
let branch: C = if ready { wg } else { plain }
let arm: C = match args.len() { 0 => wg
  else => plain }
let block: C = { let _ = ready
  wg }
print f"{items[0].wrap(1)} {items[1].wrap(1)} {nested["a"][0].wrap(2)} {row.m.wrap(3)} {row.t.wrap("t")}"
print f"{slot.wrap(4)} {branch.wrap(5)} {arm.wrap(6)} {block.wrap(7)}"
print f"{tail().wrap(8)} {text().wrap("u")} {early(true).wrap(9)} {early(false).wrap(9)}"
let found = present()
if found != null { print (found.wrap(11)) }
let made = built()?
print f"{made.wrap(12)} {defaulted(13)} {defaulted(14, m: wg)} {optional(wg, 15)}"
print f"{optional(k: 16, m: wg)} {ordered(t: wg, m: wg, k: 17)} {rest(plain, wg)}"
let _: C = wg
""", status: 0, env:)?
  assert output.stdout == "1 2 2 3 t\n4 5 6 7\n8 u 9 10\n11\n12 13 14 15\n16 17 4\n", output.stdout
  assert output.stderr == "", output.stderr

  let unread = test.expect(ctx, r"""use wg
type C = module { export pure wrap(x: Int) -> Int }
pure list(ms: List[C]) -> Int { 1 }
pure defaulted(ms: List[C] = [wg]) -> Int { 2 }
pure rest(...ms: List[C]) -> Int { 3 }
pure bound() -> Int {
  let ms: List[C] = [wg]
  4
}
let items: List[C] = [wg]
var slot: List[C] = []
slot = [wg]
print f"{list([wg])} {defaulted()} {rest(wg, wg)} {bound()}"
""", status: 0, env:)?
  assert unread.stdout == "1 2 3 4\n", unread.stdout

  let wrong = test.expect(ctx, r"""use wg
type Other = module { export pure wrap(x: Int) -> Str }
let items: List[Other] = [wg]
""", status: 2, env:, stderr: ["[check.type-mismatch]"])?
  assert wrong.stdout == "", wrong.stdout
}

test test_a_generic_export_with_a_record_parameter_runs_alike_on_both_routes { |ctx|
  let root = test.temp_dir(ctx, name: "static-generic-schema")?
  let mixed = fp"{root}/mixed.xsh"
  mixed.write("""##! Mixed.
## A record.
export type A = {a: Int}
## Mix.
export pure mix(payload, r: A) -> Int { let _ = payload; r.a }
""")
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let header = "use mixed\ntype A = {a: Int}\ntype C = module { export pure mix(payload: Str, r: A) -> Int }\n"
  for bind in ["let m: C = mixed", "let m = module.load(Path(args[0]))?.require(C)?"] {
    let result = test.expect(ctx, header + bind + "\nprint (m.mix(\"note\", {a: 3}))\n", status: 0, env:, args: [f"{mixed}"])?
    assert result.stdout == "3\n", f"{bind}: {result.stdout}"
  }
}

pure bound_mix(route: Str, contract: Str) -> Str {
  r"""use mixed
type Wide = {a: Int, b: Int}
type W = module { export pure mix(payload: Str, r: Wide) -> Int }
type O = module { export pure mix(payload: Str, r: Any) -> Int }
type S = module { export pure mix(payload: Str, r: Str) -> Int }
""" + f"let m: {contract} = " + route.replace("CONTRACT", with: contract) + "\n"
}

test test_a_generic_export_widens_its_declared_parameters_on_both_routes { |ctx|
  let root = test.temp_dir(ctx, name: "static-generic-widened")?
  let mixed = fp"{root}/mixed.xsh"
  mixed.write("""##! Mixed.
## A record.
export type A = {a: Int}
## Reads the record beside a value of any type.
export pure mix(payload, r: A) -> Int { let _ = payload; r.a }
""")
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  for route in ["mixed", "module.load(Path(args[0]))?.require(CONTRACT)?"] {
    let wide = test.expect(ctx, bound_mix(route, "W") + "print (m.mix(\"note\", {a: 3, b: 4}))\n", status: 0, env:, args: [f"{mixed}"])?
    assert wide.stdout == "3\n", f"{route}: {wide.stdout}"

    let open = test.expect(ctx, bound_mix(route, "O") + r"""let held: Any = m
let again = held.require(O)?
let mix = m.mix
print f"{m.mix("note", {a: 5})} {again.mix("note", {a: 6})} {mix("note", {a: 7})}"
""", status: 0, env:, args: [f"{mixed}"])?
    assert open.stdout == "5 6 7\n", f"{route}: {open.stdout}"

    let checked = test.expect(ctx, bound_mix(route, "O") + "print (m.mix(\"note\", {b: 2}))\n", status: 3, env:, args: [f"{mixed}"], stderr: ["expected A, found Record"])?
    assert checked.stdout == "", f"{route}: {checked.stdout}"

    let refusal = if route == "mixed" { 2 } else { 3 }
    let refused = test.expect(ctx, bound_mix(route, "S") + "print (m.mix(\"note\", \"r\"))\n", status: refusal, env:, args: [f"{mixed}"], stderr: ["mismatched export `mix`"])?
    assert refused.stdout == "", f"{route}: {refused.stdout}"
  }
}

# A copy of an import, a schema with a default and an exact contract each take
# the import as the import's own name and a plain contract do.
test test_a_static_module_reaches_its_contract_through_a_copy_a_schema_or_an_exact_return { |ctx|
  let root = test.temp_dir(ctx, name: "static-copy-generic")?
  fp"{root}/wg.xsh".write("""##! Static generic export.
## Returns its argument.
export pure wrap(x) { x }
""")
  fp"{root}/kinds.xsh".write("""##! Kinds.
## A port.
export type Port = {name: Str, port: Int = 80}
""")
  fp"{root}/picker.xsh".write("""##! Picker.
use kinds
## Reads the port.
export pure pick(x, p: kinds.Port) -> Int { let _ = x; p.port }
""")
  let env = {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"}
  let output = test.expect(ctx, r"""use wg
use kinds
use picker
type C = module { export pure wrap(x: Int) -> Int }
type T = module { export pure wrap(x: Str) -> Str }
type E = exact module { export pure wrap(x: Int) -> Int }
type P = module { export pure pick(x: Str, p: kinds.Port) -> Int }
pure used(m: C) -> Int { m.wrap(2) }
let copied = wg
let twice = copied
let m: C = copied
let t: T = twice
pure late(n: Int) -> Int { let m: C = twice; m.wrap(n) }
proc ran(n: Int) [] -> Int { let m: C = copied; m.wrap(n) }
pure inside(n: Int) -> Int { let local = wg; let m: C = local; m.wrap(n) }
print f"{m.wrap(1)} {t.wrap("t")} {used(copied)} {late(3)} {ran(4)} {inside(5)}"
let p: P = picker
print f"{p.pick("x", {name: "web", port: 8080})}"
pure tail() -> E { wg }
pure returned() -> E { return wg }
pure built() -> Result[E] { Ok(wg) }
let made = built()?
print f"{tail().wrap(6)} {returned().wrap(7)} {made.wrap(8)}"
pure ignored(y, m: C) -> Int { let _ = y; used(m) }
print f"{ignored("any", wg)} {ignored(1, copied)}"
""", status: 0, env:)?
  assert output.stdout == "1 t 2 3 4 5\n8080\n6 7 8\n2 2\n", output.stdout
  assert output.stderr == "", output.stderr

  let wrong = test.expect(ctx, r"""use wg
type Other = module { export pure wrap(x: Int) -> Str }
let copied = wg
let m: Other = copied
""", status: 2, env:, stderr: ["[check.type-mismatch]"])?
  assert wrong.stdout == "", wrong.stdout
}
