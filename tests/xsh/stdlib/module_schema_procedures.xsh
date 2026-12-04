test test_generic_procedure_schema_contracts_preserve_owner_effects_and_generations { |ctx|
  let root = test.temp_dir(ctx, name: "generic-procedure-schema")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  fp"{root}/other.xsh".write("##! Other schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  let source = """##! Generic schema procedures.
use rows
let version = 4
proc select(payload, items: List[rows.Row[Int]], enabled: Bool = true) [time] {
  let _ = time.now()
  let _ = items
  let _ = enabled
  return Ok(payload)
}
proc make(payload) -> Result[rows.Row[Int], Error] {
  let _ = payload
  let _ = time.now()
  return Ok(rows.Row(value: version))
}
## The callbacks.
export let callbacks = {run: select, make: make}
"""
  plugin.write(source)
  let output = test.expect(ctx, """use rows
use other
type Callbacks = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[rows.Row[Int], Error]}
type WrongParam = {run: proc(payload: Str, items: List[rows.Row[Str]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[rows.Row[Int], Error]}
type WrongOwner = {run: proc(payload: Str, items: List[other.Row[Int]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[rows.Row[Int], Error]}
type WrongResult = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[rows.Row[Str], Error]}
type WrongResultOwner = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[other.Row[Int], Error]}
type Narrow = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) [fs] -> Result[Str, Error], make: proc(payload: Str) [time, fs] -> Result[rows.Row[Int], Error]}
type NarrowResult = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) [time, fs] -> Result[Str, Error], make: proc(payload: Str) [fs] -> Result[rows.Row[Int], Error]}
type Unrestricted = {run: proc(payload: Str, items: List[rows.Row[Int]], enabled: Bool) -> Result[Str, Error], make: proc(payload: Str) -> Result[rows.Row[Int], Error]}
type Plugin = module { export let callbacks: Callbacks }
type BadParam = module { export let callbacks: WrongParam }
type BadOwner = module { export let callbacks: WrongOwner }
type BadResult = module { export let callbacks: WrongResult }
type BadResultOwner = module { export let callbacks: WrongResultOwner }
type BadEffects = module { export let callbacks: Narrow }
type BadResultEffects = module { export let callbacks: NarrowResult }
type AnyEffects = module { export let callbacks: Unrestricted }
let plugin_path = Path(args[0])
let raw = module.load(plugin_path)?
match raw.require(BadParam) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadOwner) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadResult) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadResultOwner) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadEffects) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadResultEffects) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
let old = raw.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 3}]
let unrestricted = raw.require(AnyEffects)?
let any_result = unrestricted.callbacks.run("any", items, true)?
let before = old.callbacks.run("old", items, true)?
let before_row = old.callbacks.make("old")?
plugin_path.write(args[1])?
let new = module.load(plugin_path)?.require(Plugin)?
let after = new.callbacks.run("new", items, false)?
let old_row = old.callbacks.make("old")?
let new_row = new.callbacks.make("new")?
print $any_result $before $before_row.value $after $old_row.value $new_row.value
""", status: 0, args: [plugin, source.replace("version = 4", with: "version = 9")], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "any old 4 new 4 9\n", output.stdout
}

test test_generic_procedure_schema_contracts_keep_guard_and_forwarded_calls { |ctx|
  let root = test.temp_dir(ctx, name: "generic-procedure-guards")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Guarded procedures with a retained schema.
use rows
pure render(name, suffix) { if suffix != null { f"{name}:{suffix}" } else { f"{name}" } }
proc live(name, suffix, depth, items: List[rows.Row[Int]]) [time] {
  let _ = time.now()
  if depth > 0 { return live(name, suffix, depth - 1, items) }
  return Ok(render(name, suffix))
}
pure optional_name(value) { value?.name }
proc relay(value) [time] {
  let _ = time.now()
  return Ok(optional_name(value))
}
proc apply(value, f) [time] {
  let _ = time.now()
  return Ok(f(value))
}
## The callbacks.
export let callbacks = {run: live, relay: relay, apply: apply}
""")
  let output = test.expect(ctx, r"""use rows
type Person = {name: Str}
type Callbacks = {run: proc(name: Str, suffix: Str?, depth: Int, items: List[rows.Row[Int]]) [time] -> Result[Str, Error], relay: proc(value: Person?) [time] -> Result[Str?, Error], apply: proc(value: Int, f: pure(x: Int) -> Int) [time] -> Result[Int, Error]}
type WrongGuard = {run: proc(name: Str, suffix: Str?, depth: Int, items: List[rows.Row[Int]]) [time] -> Result[Str, Error], relay: proc(value: Int?) [time] -> Result[Str?, Error], apply: proc(value: Int, f: pure(x: Int) -> Int) [time] -> Result[Int, Error]}
type WrongForward = {run: proc(name: Str, suffix: Str?, depth: Int, items: List[rows.Row[Int]]) [time] -> Result[Str, Error], relay: proc(value: Person?) [time] -> Result[Str?, Error], apply: proc(value: Int, f: pure(x: Int) -> Int) [time] -> Result[Str, Error]}
type Plugin = module { export let callbacks: Callbacks }
type BadGuard = module { export let callbacks: WrongGuard }
type BadForward = module { export let callbacks: WrongForward }
let raw = module.load(Path(args[0]))?
match raw.require(BadGuard) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
match raw.require(BadForward) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
let plugin = raw.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 1}]
let present: Person? = {name: "present"}
pure double(x: Int) -> Int { x * 2 }
let a = plugin.callbacks.run("a", "z", 2, items)?
let b = plugin.callbacks.run("b", null, 1, items)?
let c = plugin.callbacks.relay(present)?
let d = plugin.callbacks.relay(null)?
let e = plugin.callbacks.apply(21, double)?
print $a $b (c ?? "missing") (d ?? "missing") $e
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "a:z b present missing 42\n", output.stdout
}
