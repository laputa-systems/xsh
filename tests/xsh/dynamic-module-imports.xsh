type Labeled = module {
  export pure reported() -> Str
}

type Versioned = module {
  export pure version() -> Int
}

type Reaching = module {
  export pure doubled(value: Int) -> Int
  export pure tripled(values: List[Int]) -> List[Int]
  export pure quadrupled(value: Int) -> Int
}

type Aliasing = module {
  export pure quadrupled(value: Int) -> Int
}

type Escaping = module {
  export pure through_namespace(value: Int) -> Int
}

const LABELED_SHARED = """##! Shared state.

let label = p"@ROOT@/label.txt".read_text()?

## The label the importing program read when it initialized this module.
export pure current() -> Str { label }

## A helper no importer reaches.
export pure unused() -> Str { "unused" }
"""

const LABELED_IMPORTER = """##! Importer.
use shared

## The label this program's import read.
export pure reported() -> Str { shared.current() }
"""

const VERSIONED_IMPORTER = """##! Importer.
use shared

## The version of the shared module this program prepared.
export pure version() -> Int { shared.version() }
"""

const REACHING_SHARED = """##! Shared arithmetic.

## Doubles through a private helper.
export pure double(value: Int) -> Int { twice(value) }

pure twice(value: Int) -> Int { value * 2 }

## Applies the private helper as a value.
export pure quadruple(value: Int) -> Int {
  let step = twice
  step(step(value))
}

## Triples a value.
export pure triple(value: Int) -> Int { value * 3 }

## Halves a value.
export pure halve(value: Int) -> Int { value / 2 }

## A helper no importer reaches.
export pure unused() -> Int { 0 }

## The identity of multiplication.
export let unit = 1
"""

const REACHING_IMPORTER = """##! Importer.
use shared as arithmetic

## Doubles through the shared module.
export pure doubled(value: Int) -> Int { arithmetic.double(value) }

## Triples every value.
export pure tripled(values: List[Int]) -> List[Int] { [arithmetic.triple(value) for value in values] }

## Quadruples through the shared module.
export pure quadrupled(value: Int) -> Int { arithmetic.quadruple(value) }
"""

const ALIASING_IMPORTER = """##! Importer.
use shared

let quadrupler = shared.quadruple

## Quadruples through an alias of the shared function.
export pure quadrupled(value: Int) -> Int { quadrupler(value) }
"""

const VALUED_IMPORTER = """##! Importer.
use shared

## Quadruples and scales by the shared unit value.
export pure quadrupled(value: Int) -> Int { shared.quadruple(value) * shared.unit }
"""

const ESCAPING_IMPORTER = """##! Importer.
use shared

## Halves through the namespace held as a value.
export pure through_namespace(value: Int) -> Int {
  let tools = shared
  tools.halve(value)
}
"""

const FAILING_SHARED = """##! Shared checks.

## Fails for small values.
export proc checked(value: Int) -> Int {
  assert value > 1, "value too small"
  value
}

## A helper no importer reaches.
export pure unused() -> Int { 0 }
"""

const FAILING_IMPORTER = """##! Importer.
use shared

## Runs the shared check.
export proc execute() -> Int { shared.checked(1) }
"""

const BROKEN_SHARED = """##! Shared module with a checking error.

## Returns one.
export pure fine() -> Int { 1 }

## No importer reaches this declaration.
export pure broken() -> Int { "text" }
"""

const FINE_IMPORTER = """##! Importer.
use shared

## The shared value.
export pure fine() -> Int { shared.fine() }
"""

const FAILING_MAIN = """type Runner = module {
  export proc execute() -> Int
}
let loaded = module.load(p"@ROOT@/loaded.xsh")?.require(Runner)?
print \${loaded.execute()}
"""

const RESOLUTION_ENTRY = r"""type Plugin = module { export pure value() -> Int }
let plugin = fp"{args[0]}/entry/plugin.xsh"
let near = fp"{args[0]}/entry/helper.xsh"
let first = module.load(plugin)?.require(Plugin)?
print first.value()
"""

proc write_module(root: Path, name: Str, text: Str) [fs, error] {
  fp"{root}/{name}.xsh".write(text.replace("@ROOT@", with: root.display()))
}

test test_loads_sharing_an_import_keep_their_own_initialization { |ctx|
  let root = test.temp_dir(ctx, name: "shared-labels")?
  write_module(root, "shared", LABELED_SHARED)
  write_module(root, "first", LABELED_IMPORTER)
  write_module(root, "second", LABELED_IMPORTER)
  fp"{root}/label.txt".write("one")
  let first = module.load(fp"{root}/first.xsh")?.require(Labeled)?
  fp"{root}/label.txt".write("two")
  let second = module.load(fp"{root}/second.xsh")?.require(Labeled)?
  assert first.reported() == "one"
  assert second.reported() == "two"
}

test test_changed_import_is_prepared_again { |ctx|
  let root = test.temp_dir(ctx, name: "changed-import")?
  let shared = "##! Shared version.\n\n## The version this file declares.\nexport pure version() -> Int { @VERSION@ }\n"
  write_module(root, "shared", shared.replace("@VERSION@", with: "1"))
  write_module(root, "first", VERSIONED_IMPORTER)
  write_module(root, "second", VERSIONED_IMPORTER)
  let first = module.load(fp"{root}/first.xsh")?.require(Versioned)?
  assert first.version() == 1
  write_module(root, "shared", shared.replace("@VERSION@", with: "2"))
  let second = module.load(fp"{root}/second.xsh")?.require(Versioned)?
  assert second.version() == 2
  let reloaded = module.load(fp"{root}/first.xsh")?.require(Versioned)?
  assert reloaded.version() == 2
}

test test_changed_import_resolution_reloads_even_when_files_match { |ctx|
  for symbolic in [false, true] {
    let root = test.temp_dir(ctx, name: "changed-import-resolution")?.resolve()?
    fp"{root}/entry".mkdir()
    fp"{root}/far".mkdir()
    let helper = """##! Shared helper.
use inner
## Current value.
export pure value() -> Int { inner.value() }
"""
    fp"{root}/far/helper.xsh".write(helper)
    fp"{root}/far/alias.xsh".symlink(to: fp"{root}/far/helper.xsh")
    fp"{root}/far/inner.xsh".write("##! Far.\n## Current value.\nexport pure value() -> Int { 1 }\n")
    fp"{root}/entry/inner.xsh".write("##! Near.\n## Current value.\nexport pure value() -> Int { 2 }\n")
    fp"{root}/entry/plugin.xsh".write(f"""##! Plugin.
use helper
use alias
let observed = p"{root}/state".read_text()?
## Current value.
export pure value() -> Int {{ helper.value() }}
## Value captured during initialization.
export pure captured() -> Str {{ observed }}
""")
    fp"{root}/state".write("first")
    let create_helper = if symbolic {
      f"p\"{root}/entry/helper.xsh\".symlink(to: p\"{root}/far/helper.xsh\")"
    } else {
      f"p\"{root}/entry/helper.xsh\".write(p\"{root}/far/helper.xsh\".read_text()?)"
    }
    let source = f"""type Plugin = module {{ export pure value() -> Int; export pure captured() -> Str }}
let plugin_path = p"{root}/entry/plugin.xsh"
let old = module.load(plugin_path)?.require(Plugin)?
print f"{{old.value()}} {{old.captured()}}"
p"{root}/state".write("second")
let cached = module.load(plugin_path)?.require(Plugin)?
print f"{{cached.value()}} {{cached.captured()}}"
{create_helper}
let new = module.load(plugin_path)?.require(Plugin)?
print f"{{new.value()}} {{new.captured()}}"
print f"{{old.value()}} {{old.captured()}}"
let saved_helper = p"{root}/far/helper.xsh".read_text()?
p"{root}/entry/helper.xsh".write("##! Broken.\\n## Current value.\\nexport pure value() -> Int {{ true }}\\n")
match module.load(plugin_path) {{ Err(_) => print "rejected"; Ok(_) => print "unexpected" }}
p"{root}/entry/helper.xsh".write(saved_helper)
"""
    let module_env = {XSH_MODULE_PATH: fp"{root}/far".display()}
    let output = test.run_xsh(ctx, source, env: module_env)?
    assert output.success, output.stderr
    assert output.stdout == "1 first\n1 first\n2 second\n1 first\nrejected\n", output.stdout
    let fresh = test.run_xsh(ctx, f"""type Plugin = module {{ export pure value() -> Int; export pure captured() -> Str }}
let current = module.load(p"{root}/entry/plugin.xsh")?.require(Plugin)?
print f"{{current.value()}} {{current.captured()}}"
""", env: module_env)?
    assert fresh.success, fresh.stderr
    assert fresh.stdout == "2 second\n", fresh.stdout
  }
}

test test_every_reference_form_reaches_its_import { |ctx|
  let root = test.temp_dir(ctx, name: "reference-forms")?
  write_module(root, "shared", REACHING_SHARED)
  write_module(root, "loaded", REACHING_IMPORTER)
  write_module(root, "aliasing", ALIASING_IMPORTER)
  write_module(root, "valued", VALUED_IMPORTER)
  write_module(root, "escaping", ESCAPING_IMPORTER)
  let loaded = module.load(fp"{root}/loaded.xsh")?.require(Reaching)?
  assert loaded.doubled(4) == 8
  assert loaded.tripled([1, 2]) == [3, 6]
  assert loaded.quadrupled(3) == 12
  let aliasing = module.load(fp"{root}/aliasing.xsh")?.require(Aliasing)?
  assert aliasing.quadrupled(2) == 8
  let valued = module.load(fp"{root}/valued.xsh")?.require(Aliasing)?
  assert valued.quadrupled(5) == 20
  let escaping = module.load(fp"{root}/escaping.xsh")?.require(Escaping)?
  assert escaping.through_namespace(10) == 5
}

test test_failure_in_an_import_reports_its_location { |ctx|
  let root = test.temp_dir(ctx, name: "import-failure")?
  fp"{root}/xsht-config.ini".write("")
  write_module(root, "shared", FAILING_SHARED)
  write_module(root, "loaded", FAILING_IMPORTER)
  write_module(root, "main", FAILING_MAIN)
  let main = fp"{root}/main.xsh"
  let output = run.capture --text xsh $main
  assert ! output.status.exited_with(0)
  assert output.stdout == ""
  assert "value too small" in output.stderr, output.stderr
  assert "shared.xsh.checked" in output.stderr, output.stderr
}

test test_import_check_errors_fail_the_load { |ctx|
  let root = test.temp_dir(ctx, name: "import-check-error")?
  write_module(root, "shared", BROKEN_SHARED)
  write_module(root, "loaded", FINE_IMPORTER)
  match module.load(fp"{root}/loaded.xsh") {
    Ok(_) => test.fail("a module whose import does not check loaded")
    Err(error) => {
      assert "failed to check" in error.message, error.message
      assert "shared.xsh:7:" in error.message, error.message
    }
  }
}

test test_checked_module_call_in_top_level_loop { |ctx|
  let root = test.temp_dir(ctx, name: "checked-module-loop")?
  let module_path = fp"{root}/reader.xsh"
  module_path.write("""##! Reader.
## Returns a value.
export pure read() -> Int { 3 }
""")
  let source = """type Reader = module { export pure read() -> Int }
for _ in range(2) {
  let loaded = module.load(Path(args[0]))?.require(Reader)?
  print (loaded.read())
}
"""
  let result = test.run_xsh(ctx, source, script_args: [module_path.display()])?
  assert result.success, result.stderr
  assert result.stdout == "3\n3\n", result.stdout
}

test test_par_map_module_callables_keep_their_owner { |ctx|
  let root = test.temp_dir(ctx, name: "par-map-module-owner")?
  let plugin_path = fp"{root}/plugin.xsh"
  let label_path = fp"{root}/label.txt"
  plugin_path.write("""##! Plugin.
let label = Path("LABEL_PATH").read_text()?
## Returns the captured label.
export pure captured() -> Str { label }
""".replace("LABEL_PATH", with: label_path.display()))
  label_path.write("original")
  let output = test.expect(ctx, """type Plugin = module { export pure captured() -> Str }
type Read = pure() -> Str
type Entry = {reader: Read}
proc collect(plugin_path: Str) [fs, error] -> Result[List[Entry]] {
  let exported = [1, 2] |> par-map(jobs: 2) { |_|
    let plugin = module.load(Path(plugin_path))?.require(Plugin)?
    Entry(reader: plugin.captured)
  }
  Ok(exported)
}
let exported = collect(args[0])?
assert exported[0].reader() == "original"
assert exported[1].reader() == "original"
print "ok"
""", status: 0, args: [plugin_path], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

test test_par_map_keeps_simultaneous_module_generations { |ctx|
  let root = test.temp_dir(ctx, name: "par-map-generations")?
  let plugin_path = fp"{root}/plugin.xsh"
  let first_source = """##! First generation.
let label = "one"
## Returns the captured label.
export pure captured() -> Str { label }
"""
  let second_source = """##! Second generation.
let label = "two"
## Returns the captured label.
export pure captured() -> Str { label }
"""
  plugin_path.write(first_source)
  let output = test.expect(ctx, """type Plugin = module { export pure captured() -> Str }
proc collect(plugin_path: Str) [fs, error] -> Result[List[Plugin]] {
  let loaded = [0, 1] |> par-map(jobs: 2) { |_|
    module.load(Path(plugin_path))?.require(Plugin)?
  }
  Ok(loaded)
}
let plugin_path = args[0]
let second_source = args[1]
let first = collect(plugin_path)?
Path(plugin_path).write(second_source)?
let second = collect(plugin_path)?
assert first[0].captured() == "one"
assert first[1].captured() == "one"
assert second[0].captured() == "two"
assert second[1].captured() == "two"
print "ok"
""", status: 0, args: [plugin_path, second_source], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

test test_par_map_failure_keeps_selection_with_module_callables { |ctx|
  let root = test.temp_dir(ctx, name: "par-map-module-failure")?
  let plugin_path = fp"{root}/plugin.xsh"
  plugin_path.write("""##! Plugin.
## Returns the label.
export pure captured() -> Str { "original" }
""")
  let output = test.run_script(ctx, """error TestError = ItemFailed(message: Str) : InvalidData

type Plugin = module { export pure captured() -> Str }
type Read = pure() -> Str
type Entry = {reader: Read}
proc reject() [error] -> Result[Entry] {
  Err(TestError.ItemFailed("item failed"))
}
proc collect(plugin_path: Str) [fs, error] -> Result[List[Entry]] {
  let exported = [0, 1] |> par-map(jobs: 2) { |item|
    if item == 1 {
      let plugin = module.load(Path(plugin_path))?.require(Plugin)?
      Entry(reader: plugin.captured)
    } else {
      reject()?
    }
  }
  Ok(exported)
}
let _ = collect(args[0])?
""", args: [plugin_path], env: {XSH_MODULE_PATH: root})?
  assert !output.success
  assert output.status == 3, output.stderr
  assert "item failed" in output.stderr, output.stderr
}

test test_dynamic_proc_result_supports_assertions { |ctx|
  let root = test.temp_dir(ctx, name: "dynamic-proc-assert")?
  let plugin_path = fp"{root}/plugin.xsh"
  plugin_path.write("""##! Plugin.
proc callback(value) [time] {
  let _ = time.now()
  return Ok(value)
}
## The callbacks.
export let callbacks = {run: callback}
""")
  let output = test.expect(ctx, """type Callbacks = {run: proc(value: Str) -> Result[Str, Error]}
type WrongCallbacks = {run: proc(value: Str, extra: Int) -> Result[Str, Error]}
type Plugin = module { export let callbacks: Callbacks }
type WrongPlugin = module { export let callbacks: WrongCallbacks }
let raw = module.load(Path(args[0]))?
match raw.require(WrongPlugin) { Err(error) => assert error is MismatchedExport; Ok(_) => assert false }
let plugin = raw.require(Plugin)?
let result = plugin.callbacks.run("ok")?
assert result == "ok"
assert result != "bad"
print $result
""", status: 0, args: [plugin_path], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

proc preferred_import_fixture(ctx: TestContext, name: Str) -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  fp"{root}/entry".mkdir()
  fp"{root}/far".mkdir()
  fp"{root}/far/helper.xsh".write("##! Helper.\n## Value.\nexport pure value() -> Int { 1 }\n")
  fp"{root}/entry/plugin.xsh".write("##! Plugin.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n")
  root
}

test test_dynamic_import_falls_back_when_the_preferred_candidate_is_removed { |ctx|
  let root = preferred_import_fixture(ctx, "removed-import-candidate")?
  let source = RESOLUTION_ENTRY + r"""near.write("##! Helper.\n## Value.\nexport pure value() -> Int { 2 }\n")
let next = module.load(plugin)?.require(Plugin)?
print next.value()
near.remove()
let again = module.load(plugin)?.require(Plugin)?
print again.value()
"""
  let output = test.run_xsh(ctx, source, script_args: [root.display()], env: {XSH_MODULE_PATH: fp"{root}/far"})?
  assert output.success, output.stderr
  assert output.stdout_bytes == b"1\n2\n1\n"
  assert output.stderr_bytes == b""
}

test test_dynamic_import_read_failure_does_not_reuse_stale_exports { |ctx|
  if unix.id()?.euid == 0 {
    test.skip("root bypasses the import permission check")
    return
  }
  let root = preferred_import_fixture(ctx, "unreadable-import-candidate")?
  let source = RESOLUTION_ENTRY + r"""near.write("##! Helper.\n## Value.\nexport pure value() -> Int { 2 }\n", mode: 0o000)
match module.load(plugin) { Err(_) => print "rejected"; Ok(_) => print "unexpected" }
"""
  let output = test.run_xsh(ctx, source, script_args: [root.display()], env: {XSH_MODULE_PATH: fp"{root}/far"})?
  assert output.success, output.stderr
  assert ! fs.access(fp"{root}/entry/helper.xsh", read: true)?, "fixture's preferred import must actually be unreadable"
  assert output.stdout_bytes == b"1\nrejected\n"
  assert output.stderr_bytes == b""
}
