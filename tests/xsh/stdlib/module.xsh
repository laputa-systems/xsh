type Plugin = module {
  export let name: Str
  export optional let description: Str
  export proc execute(root: Path) [fs, error] -> Result[Unit, Error]
}

test test_empty_module_static_use { |ctx|
  let root = test.temp_dir(ctx, name: "empty-static")?
  fp"{root}/empty.xsh".write("")
  test.expect(ctx, "use empty\n", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
}

test test_empty_module_dynamic_load { |ctx|
  let root = test.temp_dir(ctx, name: "empty-dynamic")?
  let module_file = fp"{root}/empty.xsh"
  module_file.write("")
  let _ = module.load(module_file)?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write("use empty\n")
  test.expect(ctx, f"let _ = module.load(p\"{wrapper}\")?\n", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
}

test test_comment_only_module_imports { |ctx|
  let root = test.temp_dir(ctx, name: "empty-comments")?
  let module_file = fp"{root}/comments.xsh"
  module_file.write("  \n# comment\n\n")
  test.expect(ctx, "use comments\n", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
  let _ = module.load(module_file)?
  let wrapper = fp"{root}/wrapper.xsh"
  wrapper.write("use comments\n")
  test.expect(ctx, f"let _ = module.load(p\"{wrapper}\")?\n", status: 0, args: [], env: {XSH_MODULE_PATH: root})?
}

test test_module_load { |ctx|
  let root = test.temp_dir(ctx, name: "module")?
  let plugin_path = fp"{root}/plugin.xsh"

  plugin_path.write(
    """
##! Test plugin module contract.

## Exposes the plugin name.
export let name: Str = "demo"
## Exposes the optional plugin description.
export let description: Str = "loaded module"

## Writes the plugin name into the requested root.
export proc execute(root: Path) [fs, error] -> Result[Unit, Error] {
  fp"{root}/out.txt".write(name)?
}
""",
  )

  let plugin = module.load(plugin_path)?.require(Plugin)?
  assert plugin.name == "demo"
  assert "description" in plugin.keys()
  assert "missing" not in plugin.keys()
  assert "name" in plugin.keys()
  assert plugin.keys().len() == 3
  plugin.execute(root)
  assert fp"{root}/out.txt".read_text()? == "demo"
}

type Builder = module {
  export pure label(value: Str) -> Str
  export proc build(root: Path) [fs, error] -> Result[Path, Error]
}

# A callable export is called the same way on a contract-checked module
# whether the module was bound to a name first or reached through `?.`.
test test_module_export_call_chains_after_require { |ctx|
  let root = test.temp_dir(ctx, name: "chained-export-call")?
  let builder_path = fp"{root}/builder.xsh"
  builder_path.write("""##! Test builder module.

## Labels a value.
export pure label(value: Str) -> Str {
  f"built-{value}"
}

## Writes the build marker and returns its path.
export proc build(root: Path) [fs, error] -> Result[Path, Error] {
  let marker = fp"{root}/marker.txt"
  marker.write(label("marker"))?
  marker
}
""")

  let bound = module.load(builder_path)?.require(Builder)?
  let bound_marker = bound.build(root)?
  let chained_marker = module.load(builder_path)?.require(Builder)?.build(root)?
  assert chained_marker == bound_marker
  assert chained_marker.read_text()? == "built-marker"
  assert module.load(builder_path)?.require(Builder)?.label("x") == bound.label("x")
}

test test_module_function_export_binds_to_a_name_after_require { |ctx|
  let root = test.temp_dir(ctx, name: "bound-export")?
  let builder_path = fp"{root}/builder.xsh"
  builder_path.write("""##! Test builder module.
## Labels a value.
export pure label(value: Str) -> Str {
  f"built-{value}"
}

## Returns the root it was given.
export proc build(root: Path) [fs, error] -> Result[Path, Error] {
  root
}
""")
  let builder = module.load(builder_path)?.require(Builder)?
  let label = builder.label
  let build = builder.build
  assert label(value: "x") == "built-x"
  assert build(root)? == root
}

test test_module_export_calls_preserve_explicit_and_default_order { |ctx|
  let root = test.temp_dir(ctx, name: "module-call-order")?
  let implementation = fp"{root}/ordered.xsh"
  implementation.write("""##! Module with effectful default arguments.
proc step(label: Str, value: Int) [io] -> Int {
  print f"module {label}"
  value
}

## Combines supplied values and lexical defaults.
export proc combine(
  left: Int = step("left default", 1),
  right: Int = step("right default", 2),
) [io] -> Int {
  left * 10 + right
}
""")

  let source = f"""type OrderedModule = module {{
  export proc combine(left: Int = 1, right: Int = 2) [io] -> Int
}}

## Marks which program evaluates an explicit argument.
proc step(label: Str, value: Int) [io] -> Int {{
  print f"caller {{label}}"
  value
}}

let loaded = module.load(p"{implementation}")?.require(OrderedModule)?
print ${{loaded.combine()}}
print ${{loaded.combine(right: step("right explicit", 9))}}
print ${{loaded.combine(right: step("right explicit", 9), left: step("left explicit", 8))}}
"""
  let output = test.expect(ctx, source, status: 0)?
  assert output.stdout == """module left default
module right default
12
caller right explicit
module left default
19
caller right explicit
caller left explicit
89
"""
}

type PeerModule = module {
  export proc bounce(depth: Int) [fs, error] -> Result[Int, Error]
}

test test_module_load_cross_program_callbacks_share_one_frame_machine { |ctx|
  let root = test.temp_dir(ctx, name: "cross-program-callbacks")?
  let first_path = fp"{root}/first.xsh"
  let second_path = fp"{root}/second.xsh"
  first_path.write(f"""##! First half of a cross-module callback cycle.
type Peer = module {{
  export proc bounce(depth: Int) [fs, error] -> Result[Int, Error]
}}

## Loads and calls the other program before returning to its own entry.
export proc bounce(depth: Int) [fs, error] -> Result[Int, Error] {{
  if depth == 0 {{ return Ok(0) }}
  let peer = module.load(p"{second_path}")?.require(Peer)?
  peer.bounce(depth - 1)? + 1
}}
""")
  second_path.write(f"""##! Second half of a cross-module callback cycle.
type Peer = module {{
  export proc bounce(depth: Int) [fs, error] -> Result[Int, Error]
}}

## Loads and calls the other program before returning to its own entry.
export proc bounce(depth: Int) [fs, error] -> Result[Int, Error] {{
  if depth == 0 {{ return Ok(0) }}
  let peer = module.load(p"{first_path}")?.require(Peer)?
  peer.bounce(depth - 1)? + 1
}}
""")

  let loaded = module.load(first_path)?.require(PeerModule)?
  assert loaded.bounce(10000)? == 10000
}

type CachedProgramModule = module {
  export proc depth(value: Int) -> Int
}

test test_module_loaded_cache_misses_use_the_active_program { |ctx|
  let root = test.temp_dir(ctx, name: "cross-program-cache")?
  let module_path = fp"{root}/cached.xsh"
module_path.write("""##! A module whose recursive cache miss is resolved in its own program.
## Returns the number of recursive cache misses above zero.
export proc depth(value: Int) -> Int {
  if value == 0 { 0 } else { utils.cache(depth, [value - 1]).require(Int)? + 1 }
}
""")

  let loaded = module.load(module_path)?.require(CachedProgramModule)?
  assert loaded.depth(40) == 40
}

type MissingOnly = module {
  export let name: Str
  export optional let description: Str
  export let version: Int
  export pure render(value: Str) -> Str
}

type MismatchedOnly = module {
  export let name: Int
  export pure label(value: Str, suffix: Str) -> Str
  export proc build(root: Str) [fs, error] -> Result[Path, Error]
}

type EffectsAndReturn = module {
  export proc build(root: Path) [fs, process, error] -> Result[Path, Error]
  export pure label(value: Str) -> Int
}

type WrongKinds = module {
  export proc label(value: Str) -> Str
  export let build: Str
  export pure name() -> Str
}

type MissingAndMismatched = module {
  export let name: Int
  export let version: Int
}

proc contract_fixture(ctx: TestContext) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name: "contract-report")?
  let fixture = fp"{root}/fixture.xsh"
  fixture.write("""##! Contract report fixture.

## The fixture name.
export let name: Str = "fixture"

## Labels a value.
export pure label(value: Str) -> Str {
  f"label-{value}"
}

## Returns the root it was given.
export proc build(root: Path) [fs, error] -> Result[Path, Error] {
  root.mkdir()?
  root
}
""")
  fixture
}

# A failed contract check names every violation in one error, with the
# expected and found signatures, and its facets say which categories occurred.
test test_module_contract_failure_names_missing_exports { |ctx|
  let fixture = contract_fixture(ctx)?
  match module.load(fixture)?.require(MissingOnly) {
    Ok(_) => test.fail("a module without required exports satisfied the contract")
    Err(error) => {
      assert error is MissingExport
      assert ! (error is MismatchedExport)
      assert "missing export `version`: expected `export let version: Int`" in error.message, error.message
      assert "missing export `render`: expected `export pure render(value: Str) -> Str`" in error.message, error.message
      assert "description" not in error.message, error.message
      assert "`name`" not in error.message, error.message
      assert "expected Module, found Module" not in error.message, error.message
    }
  }
}

test test_module_contract_failure_names_mismatched_exports { |ctx|
  let fixture = contract_fixture(ctx)?
  match module.load(fixture)?.require(MismatchedOnly) {
    Ok(_) => test.fail("a module with other signatures satisfied the contract")
    Err(error) => {
      assert error is MismatchedExport
      assert ! (error is MissingExport)
      assert "mismatched export `name`: expected `export let name: Int`, found `export let name: Str` (the value type differs)" in error.message, error.message
      assert "mismatched export `label`: expected `export pure label(value: Str, suffix: Str) -> Str`, found `export pure label(value: Str) -> Str` (the contract declares 2 parameters, the export takes 1 parameter)" in error.message, error.message
      assert "mismatched export `build`: expected `export proc build(root: Str) [fs, error] -> Result[Path, Error]`, found `export proc build(root: Path) [fs, error] -> Result[Path, Error]` (parameter 1 has type Path, the contract declares Str)" in error.message, error.message
    }
  }

  match module.load(fixture)?.require(EffectsAndReturn) {
    Ok(_) => test.fail("a module with other effects satisfied the contract")
    Err(signature) => {
      assert signature is MismatchedExport
      assert "(the effects are [fs, error], the contract declares [fs, process, error])" in signature.message, signature.message
      assert "(the return type is Str, the contract declares Int)" in signature.message, signature.message
    }
  }

  match module.load(fixture)?.require(WrongKinds) {
    Ok(_) => test.fail("a module with other export kinds satisfied the contract")
    Err(kinds) => {
      assert kinds is MismatchedExport
      assert "(the contract declares a proc, the module exports a pure function)" in kinds.message, kinds.message
      assert "(the contract declares a value, the module exports a callable)" in kinds.message, kinds.message
      assert "(the contract declares a callable, the module exports a value)" in kinds.message, kinds.message
    }
  }
}

type ContractDefault = module {
  export pure label(value: Str = "x") -> Str
}

type DefaultedFixture = module {
  export pure label(value: Str) -> Str
}

test test_module_contract_failure_names_mismatched_defaults { |ctx|
  let fixture = contract_fixture(ctx)?
  match module.load(fixture)?.require(ContractDefault) {
    Ok(_) => test.fail("an export without the contract's default satisfied the contract")
    Err(error) => {
      assert error is MismatchedExport
      assert "mismatched export `label`: expected `export pure label(value: Str = ...) -> Str`, found `export pure label(value: Str) -> Str`" in error.message, error.message
      assert "(parameter 1 has a default in the contract, the export has none)" in error.message, error.message
    }
  }

  let root = test.temp_dir(ctx, name: "contract-default")?
  let defaulted = fp"{root}/defaulted.xsh"
  defaulted.write("""##! An export with a default the contract lacks.
## Labels a value.
export pure label(value: Str = "x") -> Str {
  f"label-{value}"
}
""")
  match module.load(defaulted)?.require(DefaultedFixture) {
    Ok(_) => test.fail("an export with a default satisfied a contract without one")
    Err(error) => {
      assert error is MismatchedExport
      assert "(parameter 1 has a default in the export, the contract declares none)" in error.message, error.message
    }
  }
  assert module.load(defaulted)?.require(ContractDefault)?.label() == "label-x"
}

test test_module_loaded_export_errors_point_into_the_module { |ctx|
  let root = test.temp_dir(ctx, name: "loaded-error-location")?
  let module_path = fp"{root}/overflow.xsh"
  module_path.write("""##! Overflows.
## Overflows.
export pure big(value: Int) -> Int { value * 9223372036854775807 }
""")
  let output = test.run_xsh(ctx, f"""type Api = module {{ export pure big(value: Int) -> Int }}
let m = module.load(p"{module_path}")?.require(Api)?
print ${{m.big(2)}}
""")?
  assert ! output.success, output.stderr
  assert "integer overflow" in output.stderr, output.stderr
  assert f"{module_path}:3:38" in output.stderr, output.stderr
  assert "value * 9223372036854775807" in output.stderr, output.stderr
  assert "module.load" not in output.stderr, output.stderr
}

test test_module_loaded_assertion_reports_its_expression { |ctx|
  let root = test.temp_dir(ctx, name: "loaded-assertion-location")?
  let module_path = fp"{root}/loaded.xsh"
  module_path.write("""##! Fails at run time.
## Asserts a false condition.
export proc execute() -> Int {
  assert 1 > 2, "too small"
  1
}
""")
  let output = test.run_xsh(ctx, f"""type Runner = module {{ export proc execute() -> Int }}
let loaded = module.load(p"{module_path}")?.require(Runner)?
print ${{loaded.execute()}}
""")?
  assert ! output.success, output.stderr
  assert "assertion failed: 1 > 2: too small" in output.stderr, output.stderr
  assert f"{module_path}:4:10" in output.stderr, output.stderr
}

test test_module_contract_failure_reports_both_categories { |ctx|
  let fixture = contract_fixture(ctx)?
  match module.load(fixture)?.require(MissingAndMismatched) {
    Ok(_) => test.fail("an unsatisfied contract succeeded")
    Err(error) => {
      assert error is MissingExport
      assert error is MismatchedExport
      assert "mismatched export `name`" in error.message, error.message
      assert "missing export `version`" in error.message, error.message
      test.error_kind(error, "schema")
    }
  }
}

type ExactFixture = exact module {
  export let name: Str
  export optional let description: Str
  export pure label(value: Str) -> Str
  export proc build(root: Path) [fs, error] -> Result[Path, Error]
}

type ExactTooSmall = exact module {
  export let name: Str
  export optional let description: Str
}

type ExactAllCategories = exact module {
  export let name: Int
  export let version: Int
}

# An exact contract is the module's whole surface: the same module passes when
# every export is listed (an optional one may be absent) and fails, naming each
# extra export, when the contract lists fewer.
test test_exact_module_contract_rejects_unexpected_exports { |ctx|
  let fixture = contract_fixture(ctx)?
  let exact = module.load(fixture)?.require(ExactFixture)?
  assert exact.label("x") == "label-x"

  match module.load(fixture)?.require(ExactTooSmall) {
    Ok(_) => test.fail("a module with unlisted exports satisfied an exact contract")
    Err(error) => {
      assert error is UnexpectedExport
      assert ! (error is MissingExport)
      assert ! (error is MismatchedExport)
      assert "unexpected export `build`: `export proc build(root: Path) [fs, error] -> Result[Path, Error]` is not in the exact contract" in error.message, error.message
      assert "unexpected export `label`: `export pure label(value: Str) -> Str` is not in the exact contract" in error.message, error.message
      assert "`name`" not in error.message, error.message
      assert "description" not in error.message, error.message
      test.error_kind(error, "schema")
    }
  }

  match module.load(fixture)?.require(ExactAllCategories) {
    Ok(_) => test.fail("an unsatisfied exact contract succeeded")
    Err(error) => {
      assert error is MissingExport
      assert error is MismatchedExport
      assert error is UnexpectedExport
      assert "mismatched export `name`" in error.message, error.message
      assert "missing export `version`" in error.message, error.message
      assert "unexpected export `build`" in error.message, error.message
      assert "unexpected export `label`" in error.message, error.message
    }
  }

  # The open form of the same small contract still allows the extras.
  let _ = module.load(fixture)?.require(OpenNameOnly)?
}

type OpenNameOnly = module {
  export let name: Str
}

# A statically imported module satisfies an exact contract only when it
# exports nothing else, and a value typed by an open contract never does.
test test_exact_module_contract_is_checked_statically { |ctx|
  let root = test.temp_dir(ctx, name: "exact-static")?
  fp"{root}/service.xsh".write("""##! Service fixture.

## The service name.
export let name: Str = "cache"

## An export the small contract does not list.
export pure extra() -> Int {
  1
}
""")
  let env_root = {XSH_MODULE_PATH: root.display()}

  let accepted = test.expect(
    ctx,
    r"""type Service = exact module {
  export let name: Str
  export pure extra() -> Int
  export optional let description: Str
}

use service

proc main() [io] {
  let checked: Service = service
  print ${checked.name} ${checked.extra()}
}
""",
    status: 0,
    args: [],
    env: env_root,
  )?
  assert accepted.stdout == "cache 1\n", accepted.stdout

  test.expect(
    ctx,
    """type Service = exact module {
  export let name: Str
}

use service

let checked: Service = service
""",
    status: 2,
    stderr: ["check.type-mismatch", "unexpected export `extra`: the exact contract does not list it"],
    args: [],
    env: env_root,
  )?

  test.expect(
    ctx,
    """type Open = module {
  export let name: Str
}

type Service = exact module {
  export let name: Str
}

use service

let open: Open = service
let checked: Service = open
""",
    status: 2,
    stderr: ["check.type-mismatch", "an exact contract needs `.require(Contract)`"],
    args: [],
    env: env_root,
  )?

  # Outside a contract position `exact` stays an ordinary name.
  let ordinary = test.expect(
    ctx,
    r"""let exact = 3
type Count = Int
let count: Count = exact
print $count
""",
    status: 0,
  )?
  assert ordinary.stdout == "3\n", ordinary.stdout
}

type VersionedModule = module {
  export let version: Int
}

# Loads share prepared modules across evaluators in one process; a rewritten
# module must not reuse the earlier preparation. Each outer module's export
# harvest runs in a fresh child evaluator that loads the versioned file.
test test_module_load_reprepares_a_rewritten_module_in_another_evaluator { |ctx|
  let root = test.temp_dir(ctx, name: "rewritten-module")?
  let versioned = fp"{root}/versioned.xsh"
  let module_text = """##! Versioned module.
## Exposes the version.
export let version = """
  let outer_text = f"""##! Reloads the versioned module.
type VersionedModule = module {{
  export let version: Int
}}

## Exposes the reloaded version.
export let version = module.load(fp"{versioned}")?.require(VersionedModule)?.version
"""
  let first = fp"{root}/first.xsh"
  let second = fp"{root}/second.xsh"
  first.write(outer_text)
  second.write(outer_text)

  versioned.write(
    module_text + """1
""",
  )
  assert module.load(first)?.require(VersionedModule)?.version == 1
  versioned.write(
    module_text + """2
""",
  )
  assert module.load(second)?.require(VersionedModule)?.version == 2
}

# Loading a module again in the same evaluator sees its current file: an
# unchanged module keeps its exports, and a rewritten one is reloaded.
test test_module_load_reloads_a_changed_module_in_the_same_evaluator { |ctx|
  let root = test.temp_dir(ctx, name: "reloaded-module")?
  let versioned = fp"{root}/versioned.xsh"
  let module_text = """##! Versioned module.
## Exposes the version.
export let version = """
  versioned.write(module_text + "1\n")
  assert module.load(versioned)?.require(VersionedModule)?.version == 1
  assert module.load(versioned)?.require(VersionedModule)?.version == 1
  versioned.write(module_text + "2\n")
  assert module.load(versioned)?.require(VersionedModule)?.version == 2
}

test test_module_reload_retains_earlier_exports { |ctx|
  let root = test.temp_dir(ctx, name: "retained-module-exports")?
  let plugin = fp"{root}/plugin.xsh"
  let first_source = r"""##! First module version.
let number = 10
## Returns the captured number.
export pure value() -> Int { number + 1 }
"""
  let second_source = r"""##! Second module version.
let number = 20
## Returns the captured number.
export proc value() -> Int { number + 2 }
"""
  plugin.write(first_source)
  let output = test.expect(ctx, r"""type Reader = module { export pure value() -> Int }
type UpdatedReader = module { export proc value() -> Int }
let plugin = Path(args[0])
let raw = module.load(plugin)?
let first = raw.require(Reader)?
let unchanged = module.load(plugin)?.require(Reader)?
let saved = first.value
plugin.write(args[1])?
let second = module.load(plugin)?.require(UpdatedReader)?
let checked_again = raw.require(Reader)?
print f"{first.value()} {unchanged.value()} {saved()} {checked_again.value()} {second.value()}"
""", status: 0, args: [plugin, second_source], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "11 11 11 11 22\n", output.stdout
}

test test_module_reload_retains_nested_callable_exports { |ctx|
  let root = test.temp_dir(ctx, name: "nested-module-reload")?
  let leaf = fp"{root}/leaf.xsh"
  let outer = fp"{root}/outer.xsh"
  leaf.write(r"""##! First nested callable origin.
let count = 10
## Returns the captured value.
export pure value() -> Int { count + 1 }
""")
  outer.write(f"""##! Module containing another module's callable.
type Reader = module {{ export pure value() -> Int }}
let leaf = module.load(p"{leaf}")?.require(Reader)?
## Exposes a nested callable.
export let callbacks = {{value: leaf.value}}
""")
  let replacement = r"""##! Second nested callable origin.
let count = 20
## Returns the captured value.
export pure value() -> Int { count + 2 }
"""
  let output = test.expect(ctx, r"""type Callbacks = {value: pure() -> Int}
type Plugin = module { export let callbacks: Callbacks }
type Reader = module { export pure value() -> Int }
let first = module.load(Path(args[0]))?.require(Plugin)?
print f"before {first.callbacks.value()}"
let leaf = Path(args[1])
leaf.write(args[2])?
let second = module.load(leaf)?.require(Reader)?
print f"after {first.callbacks.value()} {second.value()}"
""", status: 0, args: [outer, leaf, replacement], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "before 11\nafter 11 22\n", output.stdout
}

test test_module_reload_retains_local_callables_in_collections { |ctx|
  let root = test.temp_dir(ctx, name: "local-nested-callables")?
  let plugin = fp"{root}/plugin.xsh"
  let first_source = r"""##! First module version.
type GenericCallbacks = {run: pure(value: Int) -> Int}
let count = 10
pure helper() -> Int { count + 1 }
pure preserve(value) { if count > 0 { value } else { value } }
## Exposes the helper in a record.
export let callbacks = {run: helper}
## Exposes the helper in a list.
export let handlers = [helper]
## Exposes a generalized helper.
export let generic: GenericCallbacks = {run: preserve}
"""
  let second_source = r"""##! Second module version.
type GenericCallbacks = {run: pure(value: Int) -> Int}
let count = 20
pure helper() -> Int { count + 2 }
pure preserve(value) { if count > 0 { value } else { value } }
## Exposes the helper in a record.
export let callbacks = {run: helper}
## Exposes the helper in a list.
export let handlers = [helper]
## Exposes a generalized helper.
export let generic: GenericCallbacks = {run: preserve}
"""
  plugin.write(first_source)
  let output = test.expect(ctx, r"""type Callbacks = {run: pure() -> Int}
type GenericCallbacks = {run: pure(value: Int) -> Int}
type Plugin = module {
  export let callbacks: Callbacks
  export let handlers: List[pure() -> Int]
  export let generic: GenericCallbacks
}
let plugin_path = Path(args[0])
let first = module.load(plugin_path)?.require(Plugin)?
print f"before {first.callbacks.run()} {first.handlers[0]()} {first.generic.run(7)}"
plugin_path.write(args[1])?
let second = module.load(plugin_path)?.require(Plugin)?
print f"after {first.callbacks.run()} {first.handlers[0]()} {first.generic.run(7)} {second.callbacks.run()} {second.handlers[0]()} {second.generic.run(8)}"
""", status: 0, args: [plugin, second_source], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "before 11 11 7\nafter 11 11 7 22 22 8\n", output.stdout
}

test test_module_contract_specializes_raw_nested_callables_across_generations { |ctx|
  let root = test.temp_dir(ctx, name: "raw-generic-generations")?
  let plugin = fp"{root}/plugin.xsh"
  let first_source = r"""##! First generation.
let generation = 1
pure preserve(value) { if generation == 1 { value } else { value } }
pure stamp() -> Int { generation }
pure twice(value) { value + value }
## Exposes the generalized callable.
export let callbacks = {run: preserve, double: twice, stamp: stamp}
## Exposes a generalized callable in a list.
export let handlers = [preserve, preserve, preserve]
## Exposes the same generalized callable for text.
export let text_handlers = [preserve, preserve]
"""
  let second_source = r"""##! Second generation.
let generation = 2
pure preserve(value) { if generation == 2 { value } else { value } }
pure stamp() -> Int { generation }
pure twice(value) { value + value }
## Exposes the generalized callable.
export let callbacks = {run: preserve, double: twice, stamp: stamp}
## Exposes a generalized callable in a list.
export let handlers = [preserve, preserve, preserve]
## Exposes the same generalized callable for text.
export let text_handlers = [preserve, preserve]
"""
  plugin.write(first_source)
  let output = test.expect(ctx, r"""type Callbacks = {run: pure(value: Int) -> Int, double: pure(value: Int) -> Int, stamp: pure() -> Int}
type Plugin = module {
  export let callbacks: Callbacks
  export let handlers: List[pure(value: Int) -> Int]
  export let text_handlers: List[pure(value: Str) -> Str]
}
type Wrapper = {plugin: Plugin}
type Outer = {inner: Wrapper}
type WrongCallbacks = {run: pure(value: Int) -> Str, double: pure(value: Int) -> Int, stamp: pure() -> Int}
type Wrong = module { export let callbacks: WrongCallbacks }
type WrongWrapper = {plugin: Wrong}
type WrongOuter = {inner: WrongWrapper}
let plugin_path = Path(args[0])
let first = module.load(plugin_path)?.require(Plugin)?
let wrapped = {inner: {plugin: module.load(plugin_path)?}}.require(Outer)?
print f"nested {wrapped.inner.plugin.handlers[0](3)}"
assert first.callbacks.run == first.handlers[0]
assert first.handlers[0] == first.handlers[1]
assert first.handlers[1] == first.handlers[2]
print f"first {first.callbacks.run(7)} {first.handlers[0](6)} {first.callbacks.double(7)} {first.callbacks.stamp()} {first.text_handlers[1]("old")}"
plugin_path.write(args[1])?
let second = module.load(plugin_path)?.require(Plugin)?
assert first.callbacks.run != second.callbacks.run
assert second.callbacks.run == second.handlers[0]
assert second.handlers[0] == second.handlers[1]
assert second.handlers[1] == second.handlers[2]
print f"both {first.callbacks.run(8)} {first.handlers[0](5)} {first.callbacks.double(8)} {first.callbacks.stamp()} {second.callbacks.run(9)} {second.handlers[0](4)} {second.callbacks.double(9)} {second.callbacks.stamp()} {second.text_handlers[1]("new")}"
match module.load(plugin_path)?.require(Wrong) {
  Ok(_) => print "unexpected acceptance"
  Err(error) => {
    assert error is MismatchedExport
    print "wrong rejected"
  }
}
match {inner: {plugin: module.load(plugin_path)?}}.require(WrongOuter) {
  Ok(_) => print "unexpected nested acceptance"
  Err(error) => {
    assert error is MismatchedExport
    assert "inner.plugin" in error.message
    print "nested wrong rejected"
  }
}
""", status: 0, args: [plugin, second_source], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "nested 3\nfirst 7 6 14 1 old\nboth 8 5 16 1 9 4 18 2 new\nwrong rejected\nnested wrong rejected\n", output.stdout
}

test test_module_contract_specializes_qualified_callables_across_generations { |ctx|
  let root = test.temp_dir(ctx, name: "qualified-generic-generations")?
  let plugin = fp"{root}/plugin.xsh"
  let shared = fp"{root}/shared.xsh"
  shared.write(r"""##! First helper.
## Returns its input.
export pure preserve(value) { value }
""")
  fp"{root}/other.xsh".write(r"""##! Other helper.
## Doubles its input.
export pure preserve(value) { value + value }
""")
  plugin.write(r"""##! Qualified exports.
use shared
use other
## Exposes both imported helpers.
export let callbacks = {run: shared.preserve, double: other.preserve}
""")
  let output = test.expect(ctx, r"""type Callbacks = {run: pure(value: Int) -> Int, double: pure(value: Int) -> Int}
type Plugin = module { export let callbacks: Callbacks }
type WrongCallbacks = {run: pure(value: Int) -> Str, double: pure(value: Int) -> Int}
type Wrong = module { export let callbacks: WrongCallbacks }
let first = module.load(Path(args[0]))?.require(Plugin)?
assert first.callbacks.run != first.callbacks.double
print f"first {first.callbacks.run(7)} {first.callbacks.double(7)}"
Path(args[1]).write(args[2])?
let second = module.load(Path(args[0]))?.require(Plugin)?
assert first.callbacks.run != second.callbacks.run
print f"both {first.callbacks.run(8)} {first.callbacks.double(8)} {second.callbacks.run(9)} {second.callbacks.double(9)}"
match module.load(Path(args[0]))?.require(Wrong) {
  Ok(_) => print "unexpected acceptance"
  Err(error) => { assert error is MismatchedExport; print "wrong rejected" }
}
""", status: 0, args: [plugin, shared, r"""##! Second helper.
## Doubles its input.
export pure preserve(value) { value + value }
"""], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "first 7 14\nboth 8 16 18 18\nwrong rejected\n", output.stdout
}

test test_module_contract_checks_inferred_procedure_effects_before_invocation { |ctx|
  let root = test.temp_dir(ctx, name: "module-procedure-effects")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Procedure callbacks.
proc preserve(value) { let _ = time.now(); print "called"; return Ok(value) }
proc declared(value) [net] { return Ok(value) }
## Exposes the generalized procedure.
export let callbacks = {run: preserve}
## Retains the declared upper bound.
export let network = {run: declared}
""")
  let output = test.expect(ctx, r"""type Allowed = {run: proc(value: Int) [time, fs] -> Result[Int, Error]}
type Restricted = {run: proc(value: Int) [fs] -> Result[Int, Error]}
type PureCallbacks = {run: pure(value: Int) -> Result[Int, Error]}
type Network = {run: proc(value: Int) [net] -> Result[Int, Error]}
type Plugin = module { export let callbacks: Allowed; export let network: Network }
type NarrowNetwork = module { export let network: Restricted }
type Quiet = module { export let callbacks: Restricted }
type PurePlugin = module { export let callbacks: PureCallbacks }
let raw = module.load(Path(args[0]))?
match raw.require(Quiet) {
  Ok(_) => print "unexpected effect"
  Err(error) => { assert error is MismatchedExport; print "effect rejected" }
}
match raw.require(NarrowNetwork) {
  Ok(_) => print "unexpected narrowing"
  Err(error) => { assert error is MismatchedExport; print "declared bound retained" }
}
match raw.require(PurePlugin) {
  Ok(_) => print "unexpected kind"
  Err(error) => { assert error is MismatchedExport; print "kind rejected" }
}
let typed = raw.require(Plugin)?
let value = typed.callbacks.run(7)?
let declared = typed.network.run(9)?
print f"returned {value} {declared}"
""", status: 0, args: [plugin])?
  assert output.stdout == "effect rejected\ndeclared bound retained\nkind rejected\ncalled\nreturned 7 9\n", output.stdout
}

test test_module_contract_specializes_guarded_optional_callable { |ctx|
  let root = test.temp_dir(ctx, name: "guarded-generic-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! A guarded generalized export.
pure optional_name(value) { value?.name }
pure relay(value) { optional_name(value) }
## Exposes the callables.
export let callbacks = {run: optional_name, relay: relay}
""")
  let output = test.expect(ctx, r"""type Person = {name: Str}
type Callbacks = {run: pure(value: Person?) -> Str?, relay: pure(value: Person?) -> Str?}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let present: Person? = {name: "present"}
let missing: Person? = null
print f"{plugin.callbacks.run(present) ?? "missing"} {plugin.callbacks.run(missing) ?? "missing"} {plugin.callbacks.relay(present) ?? "missing"} {plugin.callbacks.relay(missing) ?? "missing"}"
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "present missing present missing\n", output.stdout
}

test test_module_contract_rejects_incompatible_nested_callables { |ctx|
  let root = test.temp_dir(ctx, name: "nested-callable-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Incompatible nested callables.
pure wrong(value: Int) -> Str { "wrong" }
pure wrong_input(value: Str) -> Int { let _ = value; 1 }
pure generic(value) { value }
## Exposes a wrong return type.
export let wrong_callbacks = {run: wrong}
## Exposes a wrong parameter type.
export let wrong_input = {run: wrong_input}
## Exposes a generalized function.
export let generic_callbacks = {run: generic}
## Exposes an incompatible callable in a list.
export let wrong_list = [wrong]
## Exposes a generalized callable in a list.
export let generic_list = [generic]
""")
  let output = test.expect(ctx, r"""type Callbacks = {run: pure(value: Int) -> Int}
type Plugin = module {
  export let wrong_callbacks: Callbacks
  export let wrong_input: Callbacks
  export let generic_callbacks: Callbacks
  export let wrong_list: List[pure(value: Int) -> Int]
  export let generic_list: List[pure(value: Int) -> Int]
}
match module.load(Path(args[0]))?.require(Plugin) {
  Ok(_) => print "unexpected acceptance"
  Err(error) => {
    assert error is MismatchedExport
    print $error.message
  }
}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert "mismatched export `wrong_callbacks`" in output.stdout, output.stdout
  assert "mismatched export `wrong_input`" in output.stdout, output.stdout
  assert "mismatched export `wrong_list`" in output.stdout, output.stdout
}

test test_module_reload_keeps_inflight_old_capture_values { |ctx|
  let root = test.temp_dir(ctx, name: "inflight-module-reload")?
  let plugin_path = fp"{root}/plugin.xsh"
  plugin_path.write(r"""##! Plugin that reloads itself while a call is active.
let count = 1

## Reloads the module and then reads its captured value.
export proc reload_then_increment(plugin_path: Path, replacement: Str) [fs, error] -> Result[Int, Error] {
  plugin_path.write(replacement)?
  let _ = module.load(plugin_path)?
  Ok(count + 1)
}
""")
  let replacement = r"""##! Updated plugin that replaces its prepared code.
let count = 99

## Reloads the module and then reads its captured value.
export proc reload_then_increment(plugin_path: Path, replacement: Str) [fs, error] -> Result[Int, Error] {
  plugin_path.write(replacement)?
  let _ = module.load(plugin_path)?
  Ok(count + 1)
}
"""
  let output = test.expect(
    ctx,
    r"""type ReloadingModule = module {
  export proc reload_then_increment(plugin_path: Path, replacement: Str) [fs, error] -> Result[Int, Error]
}

let plugin_path = Path(args[0])
let loaded = module.load(plugin_path)?.require(ReloadingModule)?
print ${loaded.reload_then_increment(plugin_path, args[1])?}
""",
    status: 0,
    args: [plugin_path, replacement],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "2\n", output.stdout
}

test test_module_load_preserves_shadowed_import_capture_identities { |ctx|
  let root = test.temp_dir(ctx, name: "module-import-captures")?
  for {name, value} in [{name: "first", value: 11}, {name: "second", value: 22}, {name: "caller", value: 99}] {
    fp"{root}/{name}.xsh".write(f"""##! Data captured by an import.
## Exposes the module value.
export const value = {value}
""")
  }
  fp"{root}/inner.xsh".write(r"""##! Nested import with the same alias.
use second as report
## Reads the nested lexical import.
export pure value() -> Int { report.value }
""")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Outer import with distinct lexical captures.
use first as report
use inner
## Reads the outer lexical import.
export pure outer() -> Int { report.value }
## Reads the nested lexical import.
export pure nested() -> Int { inner.value() }
""")
  let output = test.expect(
    ctx,
    r"""use caller as report

type Captures = module {
  export pure outer() -> Int
  export pure nested() -> Int
}

let plugin_path = Path(args[0])
let loaded = module.load(plugin_path)?.require(Captures)?
print ${loaded.outer()}
print ${loaded.nested()}
print ${module.load(plugin_path)?.require(Captures)?.outer()}
print ${report.value}
""",
    status: 0,
    args: [plugin],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "11\n22\n11\n99\n", output.stdout
}

test test_module_load_initializers_retain_nested_exports { |ctx|
  let root = test.temp_dir(ctx, name: "nested-module-initializer")?
  let leaf_path = fp"{root}/leaf.xsh"
  leaf_path.write(r"""##! Module loaded by another module initializer.
## Exposes a captured value.
export let number = 40
## Reads its exported lexical binding.
export pure value() -> Int { number + 2 }
""")
  let outer_path = fp"{root}/outer.xsh"
  outer_path.write(f"""##! Module with a nested runtime module initializer.
type Reader = module {{ export pure value() -> Int }}
let nested = module.load(p"{leaf_path}")?.require(Reader)?
## Calls the module retained by the initializer.
export pure value() -> Int {{ nested.value() }}
""")
  let output = test.expect(
    ctx,
    r"""type Reader = module { export pure value() -> Int }
let outer_path = Path(args[0])
let loaded = module.load(outer_path)?.require(Reader)?
print ${loaded.value()}
print ${module.load(outer_path)?.require(Reader)?.value()}
""",
    status: 0,
    args: [outer_path],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "42\n42\n", output.stdout
}

test test_module_load_exports_private_fields_and_contract_errors { |ctx|
  let root = test.temp_dir(ctx, name: "dynamic-module-contract")?
  fp"{root}/helper.xsh".write(r"""
##! Dynamic helper module.
## Exposes the helper name.
export let helper_name = "demo"

## Renders a helper label.
export pure helper_label(value: Str) -> Str {
  return f"helper:{value}"
}
""")
  let package = fp"{root}/package.xsh"
  package.write(r"""
##! Dynamic package module.
use helper

let prefix = helper.helper_name

pure label_private(value: Str) -> Str {
  return f"{prefix}-{value}"
}

proc emit_private(value: Str) -> Result[Unit] {
  print ${label_private(value)}
}

## Exposes the package name.
export let name = prefix

## Renders a package label.
export pure label(value: Str) -> Str {
  return label_private(value)
}

## Emits the package build value.
export proc build(value: Str) -> Result[Unit, Error] {
  emit_private(value)?
}
""")

  let module_env = {XSH_MODULE_PATH: root.display()}
  let success = test.run_script(
    ctx,
    f"""
type DynamicPackage = module {{
  export let name: Str
  export pure label(value: Str) -> Str
  export proc build(value: Str) -> Result[Unit, Error]
}}
let checked = module.load(p"{package}")?.require(DynamicPackage)?
let name: Str = checked.name
let rendered: Str = checked.label(name)
print ${{rendered}}
checked.build("built")?
""",
    [],
    module_env,
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = success
    assert assertion_condition, assertion_message
  }
  assert success.stdout == """demo-demo
demo-built
"""

  test.expect(
    ctx,
    f"""let loaded = module.load(p"{package}")?
let value = loaded.prefix
""",
    status: 3,
    stderr: ["missing-field", "prefix"],
    args: [],
    env: module_env,
  )?

  let mismatch = test.run_script(
    ctx,
    f"""
type BadPackage = module {{
  export proc build(path: Path) -> Result[Unit, Error]
}}
let loaded = module.load(p"{package}")?
match loaded.require(BadPackage) {{
  Err(error) => test.error_kind(error, "schema")?
  Ok(_) => test.fail("incompatible contract succeeded")?
}}
""",
    [],
    module_env,
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = mismatch
    assert assertion_condition, assertion_message
  }
}

test test_module_load_rejects_undocumented_export { |ctx|
  let root = test.temp_dir(ctx, name: "undocumented-module")?
  let plugin_path = fp"{root}/undocumented.xsh"
  plugin_path.write(
    """export let name = "undocumented"
""",
  )

  let output = test.run_script(
    ctx,
    f"""let _ = module.load(p"{plugin_path}")?
""",
  )?

  assert ! output.success
  assert "undocumented exports" in output.stderr
}

test test_module_load_rejects_forbidden_top_level_forms { |ctx|
  let root = test.temp_dir(ctx, name: "module-top-level")?
  for fixture in [
    {
      name: "bad-var",
      source: """##! Invalid dynamic module fixture.
var count = 1
export let name = "bad"
""",
    },
    {
      name: "bad-command",
      source: """##! Invalid dynamic module fixture.
print bad
export let name = "bad"
""",
    },
  ] {
    let module_path = fp"{root}/{fixture.name}.xsh"
    module_path.write(fixture.source)
    let output = test.expect(
      ctx,
      f"""let _ = module.load(p"{module_path}")?
""",
      status: 3,
      stderr: ["module-check", "check.module-top-level"],
    )?
    assert module_path.name() in output.stderr
  }

  let hook = fp"{root}/signal-hook.xsh"
  hook.write(
    """on SIGINT [] {
}
""",
  )
  let output = test.expect(
    ctx,
    f"""let _ = module.load(p"{hook}")?
""",
    status: 3,
    stderr: ["module-check", "check.signal-hook-module"],
  )?
  assert hook.name() in output.stderr
}

test test_static_and_loaded_modules_reject_the_same_contract_mismatches { |ctx|
  let root = test.temp_dir(ctx, name: "module-contract-mismatches")?
  let optional_path = fp"{root}/bad_optional.xsh"
  let effect_path = fp"{root}/bad_effect.xsh"
  let parameter_path = fp"{root}/bad_parameter.xsh"
  optional_path.write("""
##! Module with an incompatible optional export.

## Deliberately not the contract's string type.
export let description: Int = 1
""")
  effect_path.write("""
##! Module with an implementation effect outside its contract.

## Deliberately requires an extra process capability.
export proc execute() [fs, process, error] -> Result[Unit, Error] {
  return Ok()
}
""")

  parameter_path.write("""
##! Module whose parameter is named differently from its contract.

## Deliberately names its parameter `value`.
export pure step(value: Int) -> Int {
  value + 1
}
""")

  let optional_contract = """\ntype Plugin = module {
  export optional let description: Str
}
"""
  let effect_contract = """\ntype Runner = module {
  export proc execute() [fs, error] -> Result[Unit, Error]
}
"""

  let parameter_contract = """\ntype Stepper = module {
  export pure step(x: Int) -> Int
}
"""

  for source in [
    f"""{optional_contract}
use bad_optional
let _: Plugin = bad_optional
""",
    f"""{effect_contract}
use bad_effect
let _: Runner = bad_effect
""",
    f"""{optional_contract}
let _ = module.load(p"{optional_path}")?.require(Plugin)?
""",
    f"""{effect_contract}
let _ = module.load(p"{effect_path}")?.require(Runner)?
""",
    f"""{parameter_contract}
use bad_parameter
let _: Stepper = bad_parameter
""",
    f"""{parameter_contract}
let _ = module.load(p"{parameter_path}")?.require(Stepper)?
""",
  ] {
    let result = test.run_script(ctx, source, [], {XSH_MODULE_PATH: root})?
    {
      let assertion_condition = ! result.success
      let assertion_message = source
      assert assertion_condition, assertion_message
    }
  }
}

test test_static_module_namespace_satisfies_the_same_contract { |ctx|
  let root = test.temp_dir(ctx, name: "static-module-contract")?
  fp"{root}/runner.xsh".write("""
##! Static runner fixture.
## Writes the fixture marker.
export proc execute(root: Path) [fs, error] -> Result[Unit, Error] {
  fp"{root}/out.txt".write("static")?
}
""")

  let result = test.run_script(
    ctx,
    f"""
type Runner = module {{
  export proc execute(root: Path) [fs, error] -> Result[Unit, Error]
}}

use runner

proc main() [fs, error] -> Result[Unit] {{
  let checked: Runner = runner
  checked.execute(p"{root}")?
}}

main()?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert fp"{root}/out.txt".read_text()? == "static"
}

test test_same_basename_modules_keep_separate_top_level_bindings { |ctx|
  let root = test.temp_dir(ctx, name: "same-basename-modules")?
  fp"{root}/alpha".mkdir()
  fp"{root}/beta".mkdir()
  fp"{root}/alpha/proof.xsh".write("""
##! First proof module.
let numbers = [2, 3]

## Sums the first module's numbers.
export pure sum_numbers() -> Int {
  var total = 0
  for number in numbers {
    total += number
  }
  return total
}
""")
  fp"{root}/beta/proof.xsh".write("""
##! Second proof module.
let words = ["one", "two", "three"]

## Counts the second module's words.
export pure count_words() -> Int {
  var total = 0
  for word in words {
    total += 1
  }
  return total
}
""")

  let result = test.run_script(
    ctx,
    r"""
use alpha.proof as alpha
use beta.proof as beta
print ${alpha.sum_numbers()}
print ${beta.count_words()}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """5
3
"""
}

test test_imported_local_args_shadows_predeclared_script_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "imported-if-list")?
  fp"{root}/selector.xsh".write("""
##! Selects a list in an imported function.
## Returns the unchanged argument list when no separator is present.
export pure select(argv: List[Str]) -> List[Str] {
  let args = if argv.len() > 0 and argv[0] == "--" { [] } else { argv }
  return args
}
""")

  let result = test.run_script(
    ctx,
    r"""
use selector
print ${selector.select(["unknown"]).len()}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """1
"""
}

test test_imported_error_constructor_named_fields_preserve_identity_and_order { |ctx|
  let root = test.temp_dir(ctx)?
  fp"{root}/helper.xsh".write(r"""
##! Imported error constructor fixture.
## A checked failure with two named fields.
export error HelperError = Failed(detail: Str, code: Int) : Temporary
## Constructs a failure inside the defining module.
export pure failure() -> Result[Unit, Error] {
  Err(HelperError.Failed(detail: "loaded", code: 9))
}
""")
  fp"{root}/other.xsh".write(r"""
##! Second imported error family with the same declaration name.
## A distinct identity with a matching variant shape.
export error HelperError = Failed(detail: Str, code: Int)
""")
  let result = test.run_script(
    ctx,
    r"""
use helper
var order = 0
let failure = helper.HelperError.Failed(
  code: { order = order * 10 + 1; 7 },
  detail: { order = order * 10 + 2; "failed" },
)
match failure {
  helper.HelperError.Failed {detail, code} => print $detail $code $order
  else => print "wrong family"
}
let dynamic: Any = failure
match dynamic {
  _ is helper.Temporary => print "temporary"
  else => print "wrong facet"
}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """failed 7 12
temporary
"""
  let aliased = test.run_script(
    ctx,
    r"""
use helper as h
let failure = h.HelperError.Failed(detail: "aliased", code: 8)
match failure {
  h.HelperError.Failed {detail, code} => print $detail $code
  else => print "wrong family"
}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = aliased
    assert assertion_condition, assertion_message
  }
  assert aliased.stdout == """aliased 8
"""
  let distinct_families = test.run_script(
    ctx,
    r"""
use helper as h
use other as o
let helper_failure = h.HelperError.Failed(detail: "helper", code: 1)
let other_failure = o.HelperError.Failed(detail: "other", code: 2)
match helper_failure {
  h.HelperError.Failed {detail, code} => print $detail $code
  else => print "wrong helper family"
}
match other_failure {
  o.HelperError.Failed {detail, code} => print $detail $code
  else => print "wrong other family"
}
let dynamic: Any = helper_failure
match dynamic {
  o.HelperError.Failed {..} => print "cross-matched"
  else => print "distinct"
}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = distinct_families
    assert assertion_condition, assertion_message
  }
  assert distinct_families.stdout == "helper 1\nother 2\ndistinct\n"
  let loaded = test.run_script(
    ctx,
    f"""
type FailureProvider = module {{
  export pure failure() -> Result[Unit, Error]
}}
let provider = module.load(p"{root}/helper.xsh")?.require(FailureProvider)?
print ${{provider.failure() is Err(_)}}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = loaded
    assert assertion_condition, assertion_message
  }
  assert loaded.stdout == """true
"""
}

test test_imported_error_variant_retains_its_declared_facet { |ctx|
  let root = test.temp_dir(ctx)?
  fp"{root}/helper.xsh".write("""##! Imported error facet fixture.
## The constructor carries its declared facet.
export error HelperError = Failed(detail: Str) : Temporary

## Constructs the declared failure inside the imported module.
export pure failure() -> Error {
  HelperError.Failed(detail: "inside")
}
""")
  let result = test.expect(
    ctx,
    """error LocalError = Failed(detail: Str) : LocalFacet
use helper
let dynamic: Any = helper.HelperError.Failed(detail: "failed")
match dynamic {
  _ is helper.Temporary => print "qualified"
  else => print "wrong-qualified"
}
let returned: Any = helper.failure()
match returned {
  _ is helper.Temporary => print "function"
  else => print "wrong-function"
}
let local: Any = LocalError.Failed(detail: "local")
match local {
  _ is LocalFacet => print "local"
  else => print "wrong-local"
}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert result.stdout == """qualified
function
local
""", result.stdout

  let unresolved = test.run_script(
    ctx,
    """use helper
let dynamic: Any = helper.failure()
match dynamic {
  _ is missing.Temporary => print "wrong"
  else => print "fallback"
}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  assert ! unresolved.success
  assert "check.unknown-namespace" in unresolved.stderr
}

test test_static_module_exports_bind_one_namespace { |ctx|
  let root = test.temp_dir(ctx, name: "module-namespace")?
  fp"{root}/helper.xsh".write("""
##! Namespace-only static module fixture.

## A value export.
export let value: Str = "helper"
## An effectful callable export.
export proc execute() [error] -> Result[Unit, Error] {
  return Ok()
}
## A pure callable export.
export pure render(value: Str) -> Str {
  return value.upper()
}
## A stream export.
export stream numbers() [] -> Stream[Int] {
  yield 1
}
## A widened stream export keeps its declared Any item type.
export stream values() [] -> Stream[Any] {
  yield 1
}
## A tagged union export.
export enum State { Ready, Stopped(Str) }
## An error family export with an error facet.
export error HelperError = Failed(detail: Str) : Temporary
""")

  let positive = test.run_script(
    ctx,
    """
use helper

proc check_stream() [] -> Unit {
  for value in helper.numbers() {
    let _: Int = value
  }
  for value in helper.values() {
    let _: Any = value
  }
}

proc main() [error] -> Result[Unit] {
  let _: helper.State = helper.Ready
  let _: helper.State = helper.Stopped("stopped")
  let _: helper.HelperError = helper.HelperError.Failed(detail: "failed")
  helper.execute()?
  print \$helper.value
  print \${helper.render("ok")}
  let dynamic: Any = helper.HelperError.Failed(detail: "failed")
  match dynamic {
    _ is helper.Temporary => print "temporary"
    else => print "missing"
  }
}


main()?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = positive
    assert assertion_condition, assertion_message
  }

  for source in [
    """use helper
execute()
""",
    """use helper
let _: State = helper.Ready
""",
    """use helper
Stopped("stopped")
""",
    """use helper
HelperError.Failed(detail: "failed")
""",
    """use helper
match helper.HelperError.Failed(detail: "failed") {
  _ is Temporary => print "bare facet"
  else => print "fallback"
}
""",
  ] {
    let result = test.run_script(ctx, source, [], {XSH_MODULE_PATH: root})?
    {
      let assertion_condition = ! result.success
      let assertion_message = source
      assert assertion_condition, assertion_message
    }
  }

  let aliased = test.run_script(
    ctx,
    """
use helper as h

proc main() [error] -> Result[Unit] {
  let _: h.State = h.Ready
  let _: h.HelperError = h.HelperError.Failed(detail: "failed")
  h.execute()?
  print h.render("ok")
}

main()?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = aliased
    assert assertion_condition, assertion_message
  }

  for source in [
    """use helper as h
helper.execute()
""",
    """use helper as h
execute()
""",
    """use helper as h
let _: helper.State = h.Ready
""",
    """use helper as h
let _: State = h.Ready
""",
    """use helper as h
HelperError.Failed(detail: "failed")
""",
  ] {
    let result = test.run_script(ctx, source, [], {XSH_MODULE_PATH: root})?
    {
      let assertion_condition = ! result.success
      let assertion_message = source
      assert assertion_condition, assertion_message
    }
  }
}

test test_qualified_module_functions_remain_callable_as_values { |ctx|
  let root = test.temp_dir(ctx, name: "qualified-module-functions")?
  fp"{root}/package.xsh".write(r"""
##! Qualified values fixture module.
## Exposes a typed package value and operations.
## Public package type.
export type Package = {name: Str}

## Labels a package.
export pure label(pkg: Package) -> Str {
  return f"pkg:{pkg.name}"
}

## Shows a package label.
export proc show(pkg: Package) -> Result[Unit, Error] {
  print ${label(pkg)}
}

## Public package value.
export let pkg: Package = {name: "demo"}
""")

  let output = test.run_script(
    ctx,
    r"""
use package as p
let labeler = p.label
let shower = p.show
let pkg: p.Package = p.pkg
print ${labeler.call(pkg)}
shower.call(pkg)?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """pkg:demo
pkg:demo
"""
}

test test_qualified_record_fields_pass_to_effectful_module_proc { |ctx|
  let root = test.temp_dir(ctx, name: "qualified-module-record")?
  fp"{root}/target.xsh".write(r"""
##! Target fixture module.
## Defines the target policy record used by lifecycle contexts.
## CPU feature policy nested in a target.
export type Cpu = {feature: Str}

## Public target policy.
export type Target = {triple: Str, cpu: Cpu}

## Selects the fixture target policy.
export pure select() -> Target {
  return {triple: "x86_64-unknown-linux-musl", cpu: {feature: "crt-static"}}
}
""")
  fp"{root}/lifecycle.xsh".write(r"""
##! Lifecycle fixture module consuming contexts composed from the target policy record.
use target as targets

## Public lifecycle context.
export type Context = {root: Path, target: targets.Target}

## Normalizes the selected target policy.
export proc normalize(context: Context) [io] -> Result[Unit, Error] {
  print ${context.root} ${context.target.triple} ${context.target.cpu.feature}
}
""")

  let output = test.run_script(
    ctx,
    r"""
use lifecycle as l
use target as targets
let selected: targets.Target = targets.select()
let context: l.Context = {root: Path("workspace"), target: selected}
l.normalize(context)?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """workspace x86_64-unknown-linux-musl crt-static
"""
}

test test_module_proc_call_preserves_runtime_cwd { |ctx|
  let root = test.temp_dir(ctx, name: "module-proc-cwd")?
  let src = fp"{root}/src"
  let out = fp"{root}/cwd.txt"
  let callee = fp"{root}/callee.xsh"
  src.mkdir()
  callee.write(r"""
##! CWD writer module.
## Writes the active runtime working directory.
export proc write_cwd(out: Path) [fs, error] -> Result[Unit, Error] {
  out.write(fs.cwd()?.display())?
}
""")
  fp"{root}/caller.xsh".write(f"""
##! CWD caller module.
type Writer = module {{
  export proc write_cwd(out: Path) [fs, error] -> Result[Unit, Error]
}}

## Loads the writer and invokes it within the requested directory.
export proc invoke(src: Path, out: Path) [env, fs, error] -> Result[Unit, Error] {{
  let module_exports = module.load(p"{callee}")?.require(Writer)?
  cd (src) {{
    module_exports.write_cwd(out)?
  }} ?
}}
""")

  let output = test.run_script(
    ctx,
    f"""
use caller as c
c.invoke(p"{src}", p"{out}")?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert out.read_text()? == src.display()
}

test test_module_path_resolves_nested_module_with_default_alias { |ctx|
  let root = test.temp_dir(ctx, name: "nested-module-path")?
  let lib = fp"{root}/lib"
  fp"{lib}/pm".mkdir()
  fp"{lib}/pm/configure.xsh".write(r"""
##! Configure fixture module.
## Provides a package label.
## Labels a package.
export pure label(name: Str) -> Str {
  return f"configured {name}"
}
""")

  let output = test.run_script(
    ctx,
    r"""
use pm.configure
print ${configure.label("pkgconf")}
""",
    [],
    {XSH_MODULE_PATH: lib},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """configured pkgconf
"""
  assert output.stderr == ""
}

test test_module_import_alias_trace_and_cycle { |ctx|
  let root = test.temp_dir(ctx, name: "module-imports")?
  fp"{root}/helper.xsh".write(r"""
##! Helper fixture module.
use package as p

let greeting = "hi"

pure line(name: Str) -> Str {
  return f"{greeting} {name}"
}

## Greets by name.
export proc greet(name: Str) -> Result[Unit, Error] {
  print ${line(name)}
  return Ok()
}

## Shows a package name.
export proc show(pkg: p.Package) -> Result[Unit, Error] {
  print ${line(pkg.name)}
  return Ok()
}
""")
  fp"{root}/package.xsh".write(r"""
##! Package fixture module.
let secret = "hidden"
## Public package type.
export type Package = {name: Str, root: Path}
## Public package value.
export let pkg: Package = {name: "demo", root: Path("src")}
""")

  let source = """\nuse helper
use package as p
helper.greet(\"world\")?
helper.greet(\"namespace\")?
helper.show(p.pkg)?
print \${p.pkg.name}
match p.get(\"Package\") {
  Err(error) => {
    test.error_kind(error, \"missing-field\")?
    print \"missing-field\"
  }
}
"""
  let module_env = {XSH_MODULE_PATH: root.display()}
  let output = test.run_script(ctx, source, [], module_env)?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """hi world
hi namespace
hi demo
demo
missing-field
"""
  assert output.stderr == ""

  let traced = test.run_xsht_trace(ctx, source, ["--raw"], [], module_env)?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = traced
    assert assertion_condition, assertion_message
  }
  assert "kind=pure.enter" in traced.stderr
  assert "greet" in traced.stderr

  fp"{root}/a.xsh".write("""##! Cycle fixture A.
## Public cycle value.
use b
export let value = 1
""")
  fp"{root}/b.xsh".write("""##! Cycle fixture B.
## Public cycle value.
use a
export let value = 2
""")
  test.expect(
    ctx,
    """use a
""",
    status: 2,
    stderr: ["parse.module-cycle"],
    args: [],
    env: module_env,
  )?
}

test test_package_hook_module_calls_keep_dynamic_and_static_cwd { |ctx|
  let root = test.temp_dir(ctx, name: "package-hook-modules")?
  let dynamic_out = fp"{root}/dynamic-out"
  let static_src = fp"{root}/static-src"
  let static_out = fp"{root}/static-out"
  static_src.mkdir()
  let package = fp"{root}/PKGBUILD.xsh"
  package.write(r"""
##! Package hook module.
## Exposes the package name.
export let name = "demo"

## Writes the package marker into the destination.
export proc build(dest: Path) [fs, error] -> Result[Unit, Error] {
  dest.mkdir()?
  fp"{dest}/ok".write(f"{name}:{fs.cwd()?.name()}\n")?
}
""")

  let dynamic = test.run_script(
    ctx,
    f"""
type Pkg = module {{
  export let name: Str
  export proc build(dest: Path) [fs, error] -> Result[Unit, Error]
}}
let pkg = module.load(p"{package}")?.require(Pkg)?
pkg.build(p"{dynamic_out}")?
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = dynamic
    assert assertion_condition, assertion_message
  }
  assert fp"{dynamic_out}/ok".read_text()? == f"""demo:{fs.cwd()?.name()}
"""

  let static_output = test.run_script(
    ctx,
    r"""
use PKGBUILD
proc main(src: Path, dest: Path) [fs, process, env, error] -> Result[Unit] {
  dest.remove(missing_ok: true)?
  dest.mkdir()?
  cd (src) {
    PKGBUILD.build(dest)?
  } ?
}
main(@args)?
""",
    [static_src, static_out],
    {XSH_MODULE_PATH: root},
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = static_output
    assert assertion_condition, assertion_message
  }
  assert fp"{static_out}/ok".read_text()? == """demo:static-src
"""
}

test test_stream_exports_are_namespace_members_not_module_contract_members { |ctx|
  let root = test.temp_dir(ctx, name: "module-stream-contract")?
  fp"{root}/stream_only.xsh".write("""
export stream numbers() [] -> Stream[Int] {
  yield 1
}
""")

  let concrete_empty = test.run_script(
    ctx,
    """
type Runner = module {
  export proc run() [error] -> Result[Unit, Error]
}

use stream_only
let _: Runner = stream_only
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let assertion_condition = ! concrete_empty.success
    let assertion_message = concrete_empty.stderr
    assert assertion_condition, assertion_message
  }

  let stream_contract = test.run_script(
    ctx,
    """
type Invalid = module {
  export stream numbers() [] -> Stream[Int]
}
""",
    [],
    {XSH_MODULE_PATH: root},
  )?
  {
    let assertion_condition = ! stream_contract.success
    let assertion_message = stream_contract.stderr
    assert assertion_condition, assertion_message
  }
}

test test_module_load_reports_module_path_and_parse_cause { |ctx|
  let root = test.temp_dir(ctx, name: "unparsable-module")?
  let broken = fp"{root}/broken.xsh"
  broken.write(
    """## Broken export.
export pure answer() -> Int {
  1 +
""",
  )

  let output = test.run_script(
    ctx,
    f"""let _ = module.load(p"{broken}")?
""",
  )?

  assert ! output.success
  assert f"module `{broken}` failed to parse" in output.stderr, output.stderr
  assert f"{broken}:4:1: parse.expected-expression" in output.stderr, output.stderr
}

test test_module_load_resolves_uses_with_configured_test_module_roots { |ctx|
  let project = test.temp_dir(ctx, name: "module-roots-project")?
  fp"{project}/lib/shared".mkdir()
  fp"{project}/plugins".mkdir()
  fp"{project}/tests".mkdir()
  fp"{project}/xsht-config.ini".write("""module_path = lib
""")
  fp"{project}/lib/shared/answers.xsh".write("""##! Shared answers.

## The shared answer.
export pure answer() -> Int {
  42
}
""")
  fp"{project}/plugins/plugin.xsh".write("""##! A plugin importing through a configured root.
use shared.answers as answers

## The answer resolved through the configured root.
export let value: Int = answers.answer()
""")
  fp"{project}/tests/loader.xsh".write("""type AnswerPlugin = module {
  export let value: Int
}

test loads_plugin_with_configured_roots {
  let plugin = module.load(p"plugins/plugin.xsh")?.require(AnswerPlugin)?
  assert plugin.value == 42
}
""")

  cd (project) {
    let output = run.capture --text "xsht" test tests/loader.xsh
    assert output.status.exited_with(0), f"{output.stdout}{output.stderr}"
  }
}

test test_spawned_xsh_children_append_configured_test_module_roots { |ctx|
  let project = test.temp_dir(ctx, name: "child-module-roots-project")?
  let inherited = test.temp_dir(ctx, name: "child-module-roots-inherited")?
  fp"{project}/lib/shared".mkdir()
  fp"{project}/tests".mkdir()
  fp"{inherited}/extra".mkdir()
  fp"{project}/xsht-config.ini".write("""module_path = lib
""")
  fp"{project}/lib/shared/answers.xsh".write("""##! Shared answers.

## The shared answer.
export pure answer() -> Int {
  42
}
""")
  fp"{inherited}/extra/greeting.xsh".write("""##! An inherited greeting.

## The greeting word.
export pure word() -> Str {
  "hi"
}
""")
  fp"{project}/tests/children.xsh".write(
    r"""const child_source = "use shared.answers as answers\nuse extra.greeting as greeting\nprint greeting.word() answers.answer()\n"

test run_script_child_finds_configured_roots { |ctx|
  let output = test.run_script(ctx, child_source)?
  assert output.success, output.stderr
  assert output.stdout == "hi 42\n", output.stdout
}

test plain_run_child_finds_configured_roots { |ctx|
  let script = fp"{test.temp_dir(ctx, name: "plain-run")?}/child.xsh"
  script.write(child_source)?
  let output = run.capture --text "xsh" $script ?
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "hi 42\n", output.stdout
}
""",
  )

  let inherited_root = inherited.display()
  env ({XSH_MODULE_PATH: inherited_root}) {
    cd (project) {
      let output = run.capture --text "xsht" test tests/children.xsh
      assert output.status.exited_with(0), f"{output.stdout}{output.stderr}"
      assert "2 passed" in output.stdout, output.stdout
    }
  }
}

# `use a.b` binds `b`; the lint drops an alias that only repeats it, and the
# program means the same afterwards.
test test_redundant_use_alias_is_reported_and_fixed { |ctx|
  let root = test.temp_dir(ctx, name: "redundant-use-alias")?
  fp"{root}/checks".mkdir()
  fp"{root}/checks/disk.xsh".write("""##! Disk checks.

## The usage threshold.
export pure threshold() -> Int {
  90
}
""")
  let script = fp"{root}/main.xsh"
  script.write(r"""use checks.disk as disk
use checks.disk as usage

print ${disk.threshold()} ${usage.threshold()}
""")

  let before = run.capture --text "xsh" $script
  assert before.status.exited_with(0), before.stderr

  let reported = run.capture --text "xsht" lint --only lint.redundant-use-alias $script
  assert "lint.redundant-use-alias" in reported.stderr, reported.stderr
  assert "`as disk` repeats the name this `use` already binds" in reported.stderr, reported.stderr
  assert "as usage" not in reported.stderr, reported.stderr

  let fixed = run.capture --text "xsht" lint --fix --only lint.redundant-use-alias $script
  assert fixed.status.exited_with(0), fixed.stderr
  assert script.read_text()? == r"""use checks.disk
use checks.disk as usage

print ${disk.threshold()} ${usage.threshold()}
"""

  let after = run.capture --text "xsh" $script
  assert after.status.exited_with(0), after.stderr
  assert after.stdout == before.stdout
  assert after.stdout == "90 90\n", after.stdout
}

# A top-level binding annotated with a module contract lowers like the same
# binding in a proc, for a static namespace and for a loaded module, and procs
# can read it.
test test_top_level_binding_takes_a_module_contract_annotation { |ctx|
  let root = test.temp_dir(ctx, name: "top-level-contract")?
  fp"{root}/service.xsh".write("""##! Service fixture.

## The service name.
export let name: Str = "cache"

## Labels a value with the service name.
export pure label(value: Str) -> Str {
  f"{name}-{value}"
}
""")

  let output = test.expect(
    ctx,
    f"""type Service = module {{
  export let name: Str
  export optional let description: Str
  export pure label(value: Str) -> Str
}}

type ExactService = exact module {{
  export let name: Str
  export pure label(value: Str) -> Str
}}

use service

let open: Service = service
let exact: ExactService = service
let loaded: Service = module.load(p"{root}/service.xsh")?.require(Service)?
var current: Service = open
current = loaded

proc describe() [io] {{
  print ${{open.label("proc")}}
}}

print ${{open.name}} ${{exact.label("exact")}} ${{loaded.label("loaded")}} ${{current.name}}
describe()
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "cache cache-exact cache-loaded cache\ncache-proc\n", output.stdout
}

test test_optional_module_calls_propagate_result_conditions { |ctx|
  let root = test.temp_dir(ctx, name: "optional-module-conditions")?
  for {name, body} in [
    {name: "yes", body: "Ok(true)"},
    {name: "no", body: "Ok(false)"},
    {name: "failed", body: "Err(ReadyError.Failed(\"not ready\"))"},
  ] {
    fp"{root}/{name}.xsh".write(f"""##! Optional readiness fixture.
error ReadyError = Failed
## Reports the fixture readiness.
export proc ready() [env, error] -> Result[Bool, Error] {{
  let _ = e"PATH"
  {body}
}}
""")
  }
  fp"{root}/absent.xsh".write("##! Module without readiness.\n## Identifies the fixture.\nexport let name: Str = \"absent\"\n")
  for propagation in ["", "?"] {
    let source = f"""type ReadyService = module {{
  export optional proc ready() [env, error] -> Result[Bool, Error]
}}
proc wait_ready(service_path: Path) -> Result[Bool] {{
  let loaded = module.load(service_path)?.require(ReadyService)?
  return true when "ready" not in loaded.keys()
  return true when loaded.ready(){propagation}
  false
}}
assert wait_ready(p"{root}/yes.xsh")? == true
assert wait_ready(p"{root}/no.xsh")? == false
assert wait_ready(p"{root}/absent.xsh")? == true
match wait_ready(p"{root}/failed.xsh") {{
  Err(error) => assert error.message == "not ready"
  Ok(_) => assert false, "module error did not propagate"
}}
print "checked"
"""
    test.expect(ctx, source, status: 0, stdout: ["checked"])?
    test.expect(ctx, f"""type ReadyService = module {{
  export optional proc ready() [env, error] -> Result[Bool, Error]
}}
let loaded = module.load(p"{root}/absent.xsh")?.require(ReadyService)?
if loaded.ready(){propagation} {{ print "unexpected" }}
""", status: 3, stderr: ["missing-field", "ready"])?
  }
}

type Deployment = module {
  export proc resources() [error] -> Result[List[Str], Error]
}

test test_module_load_passes_a_script_backed_standard_call_to_an_imported_function { |ctx|
  let root = test.temp_dir(ctx, name: "module-script-backed-call")?
  fp"{root}/declare.xsh".write("""##! Declarations the deployment imports.
## Names a rendered file.
export pure file(id: Str, text: Str) -> Result[Str, Error] {
  Ok(f"{id}:{text}")
}
""")
  fp"{root}/deployment.xsh".write("""##! A deployment that renders before it declares.
use declare

## Declares one rendered file.
export proc resources() [error] -> Result[List[Str], Error] {
  let page = template.render("hello {{.}}", "world")?
  [declare.file(id: "x", text: page)?, declare.file(id: "y", text: template.render("n", 1)?)?]
}
""")
  let deployment = module.load(fp"{root}/deployment.xsh")?.require(Deployment)?
  assert deployment.resources()? == ["x:hello world", "y:n"]
}

test test_module_load_reuses_checked_imports { |ctx|
  let root = test.temp_dir(ctx, name: "load-shared-cache")?
  fp"{root}/shared.xsh".write("""##! Shared value.
## The shared value.
export const value = 42
""")
  let plugin = """##! A plugin.
use shared
## The exported value.
export let value: Int = shared.value
"""
  for name in ["a", "b", "c", "d", "e"] {
    fp"{root}/{name}.xsh".write(plugin)
  }
  let trace = fp"{root}/trace.tsv"
  let result = test.expect(
    ctx,
    f"""type Plugin = module {{
  export let value: Int
}}
for name in ["a", "b", "c", "d", "e"] {{
  let plugin = module.load(fp"{root}/{{name}}.xsh")?.require(Plugin)?
  print ${{plugin.value}}
}}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root, XSH_W9_CACHE_TRACE: trace},
  )?
  assert result.stdout == "42\n42\n42\n42\n42\n", result.stdout
  var checked = 0
  var hits = 0
  for line in trace.lines()? {
    if f"{root}/shared.xsh" in line {
      if "\tchecked\t" in line { checked = checked + 1 }
      if "\tcheck_hit\t" in line { hits = hits + 1 }
    }
  }
  assert checked == 1, f"checked={checked} hits={hits}"
  assert hits == 4, f"checked={checked} hits={hits}"
}

test test_module_load_shared_initialization_and_changed_import { |ctx|
  let root = test.temp_dir(ctx, name: "load-shared-init")?
  let shared = fp"{root}/shared.xsh"
  let first = fp"{root}/a.xsh"
  let second = fp"{root}/b.xsh"
  let marker = fp"{root}/init.txt"
  marker.write("")
  let before = f"""##! Shared version.
## The shared version.
export const version = 1
proc mark() [fs, error] -> Result[Int, Error] {{
  let marker = p"{marker}"
  marker.write(marker.read_text()? + "x")?
  0
}}
let initialized = mark()?
"""
  let after = before.replace("version = 1", with: "version = 2")
  shared.write(before)
  let plugin = """##! A plugin.
use shared
## The exported version.
export let version: Int = shared.version
"""
  first.write(plugin)
  second.write(plugin)
  let result = test.expect(
    ctx,
    f"""use shared
type Plugin = module {{
  export let version: Int
}}
let first = p"{first}"
let second = p"{second}"
print ${{module.load(first)?.require(Plugin)?.version}}
print ${{module.load(second)?.require(Plugin)?.version}}
print ${{module.load(first)?.require(Plugin)?.version}}
p"{shared}".write(args[0])?
print ${{module.load(second)?.require(Plugin)?.version}}
print ${{module.load(first)?.require(Plugin)?.version}}
print ${{module.load(first)?.require(Plugin)?.version}}
""",
    status: 0,
    args: [after],
    env: {XSH_MODULE_PATH: root},
  )?
  assert result.stdout == "1\n1\n1\n2\n2\n2\n", result.stdout
  assert marker.read_text()? == "xxxxx", marker.read_text()?
}

test test_module_load_import_resolution_drift { |ctx|
  let root = test.temp_dir(ctx, name: "load-drift")?
  let early = fp"{root}/early"
  let late = fp"{root}/late"
  early.mkdir()
  late.mkdir()
  fp"{late}/choice.xsh".write("""##! Choice.
## Value.
export const value = 1
""")
  let replacement = """##! Choice.
## Value.
export const value = 2
"""
  fp"{root}/shared.xsh".write("""##! Shared.
use choice
## Value.
export const value = choice.value
""")
  let plugin = """##! Plugin.
use shared
## Value.
export let value: Int = shared.value
"""
  fp"{root}/a.xsh".write(plugin)
  fp"{root}/b.xsh".write(plugin)
  let result = test.expect(
    ctx,
    f"""type Plugin = module {{
  export let value: Int
}}
print ${{module.load(p"{root}/a.xsh")?.require(Plugin)?.value}}
p"{early}/choice.xsh".write(args[0])?
print ${{module.load(p"{root}/b.xsh")?.require(Plugin)?.value}}
""",
    status: 0,
    args: [replacement],
    env: {XSH_MODULE_PATH: f"{early}:{late}"},
  )?
  assert result.stdout == "1\n2\n", result.stdout
}

test test_module_load_import_cycles_report_each_edge { |ctx|
  let root = test.temp_dir(ctx, name: "load-cycles")?
  fp"{root}/x.xsh".write("##! X.\nuse y\n")
  fp"{root}/y.xsh".write("##! Y.\nuse x\n")
  fp"{root}/p.xsh".write("##! P.\nuse x\n")
  fp"{root}/q.xsh".write("##! Q.\nuse y\n")
  let result = test.expect(
    ctx,
    f"""for name in ["p", "q"] {{
  match module.load(fp"{root}/{{name}}.xsh") {{
    Ok(_) => print "unexpected success"
    Err(error) => print ${{error.message}}
  }}
}}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert f"{root}/y.xsh:2:1: parse.module-cycle" in result.stdout, result.stdout
  assert f"{root}/x.xsh:2:1: parse.module-cycle" in result.stdout, result.stdout
}

test test_module_load_initializer_cycle { |ctx|
  let root = test.temp_dir(ctx, name: "load-self-cycle")?
  let self_path = fp"{root}/self.xsh"
  self_path.write(f"""##! Self loading module.
let self = module.load(p"{self_path}")?
""")
  let result = test.run_script(ctx, f"""let _ = module.load(p"{self_path}")?
""")?
  assert ! result.success
  assert "module-cycle" in result.stderr, result.stderr
}

test test_module_load_shared_diagnostics { |ctx|
  let root = test.temp_dir(ctx, name: "load-diagnostics")?
  fp"{root}/shared.xsh".write("##! Shared.\nlet value = missing_shared\n")
  fp"{root}/a.xsh".write("##! A.\nuse shared\n")
  fp"{root}/b.xsh".write("##! B.\nuse shared\n")
  fp"{root}/c.xsh".write("##! C.\nuse shared\nlet a = missing_one\nlet b = missing_two\nlet c = missing_three\n")
  let result = test.expect(
    ctx,
    f"""for name in ["a", "b", "c"] {{
  match module.load(fp"{root}/{{name}}.xsh") {{
    Ok(_) => print "unexpected success"
    Err(error) => print ${{error.message}}
  }}
}}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert result.stdout == f"""module `{root}/a.xsh` failed to check: {root}/shared.xsh:2:13: check.unresolved-name: unresolved name `missing_shared` (unresolved name)
module `{root}/b.xsh` failed to check: {root}/shared.xsh:2:13: check.unresolved-name: unresolved name `missing_shared` (unresolved name)
module `{root}/c.xsh` failed to check: {root}/shared.xsh:2:13: check.unresolved-name: unresolved name `missing_shared` (unresolved name); {root}/c.xsh:3:9: check.unresolved-name: unresolved name `missing_one` (unresolved name); {root}/c.xsh:4:9: check.unresolved-name: unresolved name `missing_two` (unresolved name); and 1 more
""", result.stdout
}

test test_module_load_shared_parse_diagnostics { |ctx|
  let root = test.temp_dir(ctx, name: "load-parse-diagnostics")?
  fp"{root}/shared.xsh".write("##! Shared.\nlet value =\n")
  fp"{root}/a.xsh".write("##! A.\nuse shared\n")
  fp"{root}/b.xsh".write("##! B.\nuse shared\n")
  let result = test.expect(
    ctx,
    f"""for name in ["a", "b"] {{
  match module.load(fp"{root}/{{name}}.xsh") {{
    Ok(_) => print "unexpected success"
    Err(error) => print ${{error.message}}
  }}
}}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert result.stdout == f"""module `{root}/a.xsh` failed to parse: {root}/a.xsh:2:1: parse.module-load: failed to load module (`{root}/shared.xsh` has parse errors); {root}/shared.xsh:2:12: parse.expected-expression: expected expression (expected expression)
module `{root}/b.xsh` failed to parse: {root}/b.xsh:2:1: parse.module-load: failed to load module (`{root}/shared.xsh` has parse errors); {root}/shared.xsh:2:12: parse.expected-expression: expected expression (expected expression)
""", result.stdout
}

test test_module_load_shared_imports_in_parallel { |ctx|
  let root = test.temp_dir(ctx, name: "load-shared-parallel")?
  fp"{root}/shared.xsh".write("##! Shared.\n## Value.\nexport const value = 42\n")
  let plugin = "##! Plugin.\nuse shared\n## Value.\nexport let value: Int = shared.value\n"
  for i in range(16) {
    fp"{root}/p{i}.xsh".write(plugin)
  }
  let result = test.expect(
    ctx,
    f"""type Plugin = module {{
  export let value: Int
}}
let values = range(16) |> par-map(jobs: 4) {{ |i|
  module.load(fp"{root}/p{{i}}.xsh")?.require(Plugin)?.value
}} |> collect()
for value in values {{ print $value }}
""",
    status: 0,
  )?
  assert result.stdout == "42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n42\n", result.stdout
}

test test_module_load_symlinked_import_diagnostic_paths { |ctx|
  let root = test.temp_dir(ctx, name: "load-symlink-diagnostics")?
  let real = fp"{root}/real"
  real.mkdir()
  fp"{real}/shared.xsh".write("##! Shared.\nlet value = missing_shared\n")
  fp"{real}/first.xsh".write("##! First.\nuse shared\n")
  fp"{real}/second.xsh".write("##! Second.\nuse shared\n")
  fp"{root}/a".symlink(to: real)
  fp"{root}/b".symlink(to: real)
  let result = test.expect(
    ctx,
    f"""for item in [p"{root}/a/first.xsh", p"{root}/b/second.xsh"] {{
  match module.load(item) {{
    Ok(_) => print "unexpected success"
    Err(error) => print $error.message
  }}
}}
""",
    status: 0,
  )?
  assert result.stdout == f"""module `{root}/a/first.xsh` failed to check: {root}/a/shared.xsh:2:13: check.unresolved-name: unresolved name `missing_shared` (unresolved name)
module `{root}/b/second.xsh` failed to check: {root}/b/shared.xsh:2:13: check.unresolved-name: unresolved name `missing_shared` (unresolved name)
""", result.stdout
}

test test_module_contract_prepares_forwarded_guard_calls { |ctx|
  let root = test.temp_dir(ctx, name: "forwarded-guard-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Recursive suffix formatter.
pure render(name, suffix) { if suffix != null { f"{name}:{suffix}" } else { f"{name}" } }
pure live(name, suffix, depth) {
  if depth > 0 { return live(name, suffix, depth - 1) }
  render(name, suffix)
}
## Exposes the formatter.
export let callbacks = {run: live}
""")
  let output = test.expect(ctx, r"""type Callbacks = {run: pure(name: Str, suffix: Str?, depth: Int) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
print $plugin.callbacks.run("a", "gz", 2)
print $plugin.callbacks.run("b", null, 1)
""", status: 0, args: [plugin])?
  assert output.stdout == "a:gz\nb\n", output.stdout
}

test test_module_contract_accepts_scalar_annotations_on_generic_exports { |ctx|
  let root = test.temp_dir(ctx, name: "generic-scalar-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Generic callbacks with scalar annotations.
pure input(payload, name: Str) { let _ = payload; name }
pure output(payload, name) -> Str { let _ = payload; name }
type Phantom[T] = {value: Int}
pure retained(payload, items: List[Phantom[Int]]) { let _ = items; payload }
## Exposes the schema-bearing callback.
export let guarded = {run: retained}
## Exposes the callbacks.
export let callbacks = {input: input, output: output}
""")
  let output = test.expect(ctx, r"""type Select = pure(payload: Int, name: Str) -> Str
type Callbacks = {input: Select, output: Select}
type Plugin = module { export let callbacks: Callbacks }
type Phantom[T] = {value: Int}
type Guarded = {run: pure(payload: Int, items: List[Phantom[Str]]) -> Int}
type Incompatible = module { export let guarded: Guarded }
let loaded = module.load(Path(args[0]))?
match loaded.require(Incompatible) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted different phantom schema arguments"
}
let plugin = loaded.require(Plugin)?
print $plugin.callbacks.input(1, "input")
print $plugin.callbacks.output(2, "output")
""", status: 0, args: [plugin])?
  assert output.stdout == "input\noutput\n", output.stdout
}

test test_module_contract_accepts_generalized_callback_with_shared_retained_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-shared-schema-contract")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(payload: Str, items: List[rows.Row[Int]]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $plugin.callbacks.run("ok", items)
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

test test_module_contract_rejects_generalized_callback_with_different_retained_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-different-schema-contract")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  fp"{root}/other.xsh".write("##! Other schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, """use rows
use other
type ArgumentCallbacks = {run: pure(payload: Str, items: List[rows.Row[Str]]) -> Str}
type OwnerCallbacks = {run: pure(payload: Str, items: List[other.Row[Int]]) -> Str}
type WrongArgument = module { export let callbacks: ArgumentCallbacks }
type WrongOwner = module { export let callbacks: OwnerCallbacks }
let plugin = module.load(Path(args[0]))?
match plugin.require(WrongArgument) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted a different phantom argument"
}
match plugin.require(WrongOwner) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted a different schema owner"
}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "", output.stdout
}

test test_module_contract_accepts_generalized_callback_with_structural_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-structural-schema-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic structural callback.
type Row = {value: Int}
pure select(payload, items: List[Row]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, r"""type OtherRow = {value: Int}
type Callbacks = {run: pure(payload: Str, items: List[OtherRow]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[OtherRow] = [{value: 4}]
print $plugin.callbacks.run("ok", items)
""", status: 0, args: [plugin])?
  assert output.stdout == "ok\n", output.stdout
}

test test_module_contract_accepts_generalized_callback_with_shared_return_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-return-schema-contract")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload) -> rows.Row[Int] { let _ = payload; rows.Row(value: 4) }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(payload: Str) -> rows.Row[Int]}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
print $plugin.callbacks.run("ok").value
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "4\n", output.stdout
}

test test_module_contract_rejects_generalized_callback_with_different_return_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-different-return-schema")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload) -> rows.Row[Int] { let _ = payload; rows.Row(value: 4) }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, """use rows
type Callbacks = {run: pure(payload: Str) -> rows.Row[Str]}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?
match plugin.require(Plugin) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted a different phantom return argument"
}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "", output.stdout
}

test test_module_contract_does_not_reuse_schema_incompatible_callback_instance { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-cache")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callbacks.
export let callbacks = {first: select, second: select}
""")
  let output = test.expect(ctx, """use rows
type Mixed = {first: pure(payload: Str, items: List[rows.Row[Int]]) -> Str, second: pure(payload: Str, items: List[rows.Row[Str]]) -> Str}
type Plugin = module { export let callbacks: Mixed }
let loaded = module.load(Path(args[0]))?
match loaded.require(Plugin) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "reused an instance for different phantom arguments"
}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "", output.stdout
}

test test_module_contract_rejects_generalized_callback_with_defaulted_schema { |ctx|
  let root = test.temp_dir(ctx, name: "generic-defaulted-schema-contract")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic callback with schema defaults.
type Row = {value: Int = 4}
pure select(payload, items: List[Row]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, """type OtherRow = {value: Int}
type Callbacks = {run: pure(payload: Str, items: List[OtherRow]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let loaded = module.load(Path(args[0]))?
match loaded.require(Plugin) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted a schema whose defaults are not represented"
}
""", status: 0, args: [plugin])?
  assert output.stdout == "", output.stdout
}

test test_module_contract_rejects_same_named_local_phantom_schemas { |ctx|
  let root = test.temp_dir(ctx, name: "generic-local-schema-owners")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic callback with a local schema.
type Row[T] = {value: Int}
pure select(payload, items: List[Row[Int]]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, """type Row[T] = {value: Int}
type Callbacks = {run: pure(payload: Str, items: List[Row[Int]]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let loaded = module.load(Path(args[0]))?
match loaded.require(Plugin) {
  Err(failure) => assert failure is MismatchedExport
  Ok(_) => assert false, "accepted a different local schema owner"
}
""", status: 0, args: [plugin])?
  assert output.stdout == "", output.stdout
}

test test_module_contract_mixes_schema_and_plain_callbacks { |ctx|
  let root = test.temp_dir(ctx, name: "generic-mixed-schema-contract")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Mixed callbacks.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
pure plain(value: Int) -> Int { value + 1 }
## The callbacks.
export let callbacks = {run: select, plain: plain}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(payload: Str, items: List[rows.Row[Int]]) -> Str, plain: pure(value: Int) -> Int}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $plugin.callbacks.run("ok", items)
print $plugin.callbacks.plain(4)
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n5\n", output.stdout
}

test test_module_contract_retained_schema_preserves_forwarded_guard_calls { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-forwarded-guard")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Guarded callback with a retained schema.
use rows
pure render(name, suffix) { if suffix != null { f"{name}:{suffix}" } else { f"{name}" } }
pure live(name, suffix, depth, items: List[rows.Row[Int]]) {
  if depth > 0 { return live(name, suffix, depth - 1, items) }
  render(name, suffix)
}
## The callback.
export let callbacks = {run: live}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(name: Str, suffix: Str?, depth: Int, items: List[rows.Row[Int]]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 1}]
print $plugin.callbacks.run("a", "z", 2, items)
print $plugin.callbacks.run("b", null, 1, items)
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "a:z\nb\n", output.stdout
}

test test_module_contract_retained_schema_callback_crosses_programs { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-cross-program")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let producer = fp"{root}/producer.xsh"
  producer.write("""##! Callback producer.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write("""##! Callback consumer.
use rows
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
## Invokes a callback.
export pure apply(callback: Callback, items: List[rows.Row[Int]]) -> Str { callback("ok", items) }
""")
  let output = test.expect(ctx, r"""use rows
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Callbacks = {run: Callback}
type Producer = module { export let callbacks: Callbacks }
type Consumer = module { export pure apply(callback: Callback, items: List[rows.Row[Int]]) -> Str }
let producer = module.load(Path(args[0]))?.require(Producer)?
let consumer = module.load(Path(args[1]))?.require(Consumer)?
let items: List[rows.Row[Int]] = [{value: 1}]
print $consumer.apply(producer.callbacks.run, items)
""", status: 0, args: [producer, consumer], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

test test_module_contract_retained_schema_callback_rejects_cross_program_mismatch { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-cross-program-mismatch")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  fp"{root}/other.xsh".write("##! Other schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let producer = fp"{root}/producer.xsh"
  producer.write("""##! Callback producer.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write("""##! Callback consumer.
use rows
use other
type WrongArgument = pure(payload: Str, items: List[rows.Row[Str]]) -> Str
type WrongOwner = pure(payload: Str, items: List[other.Row[Int]]) -> Str
## Invokes a callback with another argument.
export pure argument(callback: WrongArgument, items: List[rows.Row[Str]]) -> Str { callback("bad", items) }
## Invokes a callback with another owner.
export pure owner(callback: WrongOwner, items: List[other.Row[Int]]) -> Str { callback("bad", items) }
""")
  for name in ["argument", "owner"] {
    let item_type = if name == "argument" { "rows.Row[Str]" } else { "other.Row[Int]" }
    let output = test.expect(ctx, f"""use rows
use other
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Callbacks = {{run: Callback}}
type Producer = module {{ export let callbacks: Callbacks }}
type WrongArgument = pure(payload: Str, items: List[rows.Row[Str]]) -> Str
type WrongOwner = pure(payload: Str, items: List[other.Row[Int]]) -> Str
type Consumer = module {{ export pure argument(callback: WrongArgument, items: List[rows.Row[Str]]) -> Str; export pure owner(callback: WrongOwner, items: List[other.Row[Int]]) -> Str }}
let producer = module.load(Path(args[0]))?.require(Producer)?
let consumer = module.load(Path(args[1]))?.require(Consumer)?
let items: List[{item_type}] = [{{value: 1}}]
print \$consumer.{name}(producer.callbacks.run, items)
""", status: 3, args: [producer, consumer], env: {XSH_MODULE_PATH: root})?
    assert "type-error" in output.stderr, output.stderr
  }
}

test test_module_contract_retained_schema_keeps_callable_alias_transparent { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-transparent-callable-alias")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Generic schema callback.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
pure twice(value: Int) -> Int { value * 2 }
## The callbacks.
export let callbacks = {run: select, plain: twice}
""")
  let output = test.expect(ctx, r"""use rows
type Callback[T] = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Plain[T] = pure(value: Int) -> Int
type Callbacks = {run: Callback[Str], plain: Plain[Int]}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $plugin.callbacks.run("ok", items)
print $plugin.callbacks.plain(4)
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n8\n", output.stdout
}

test test_module_contract_retained_schema_accepts_callback_extra_default { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-extra-default")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Callback with an extra default.
use rows
pure select(payload, items: List[rows.Row[Int]], suffix: Str = "!") { let _ = items; payload + suffix }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(payload: Str, items: List[rows.Row[Int]], suffix: Str) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $plugin.callbacks.run("ok", items, "!")
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok!\n", output.stdout
}

test test_module_contract_retained_schema_accepts_static_callback_owner { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-static-owner")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  fp"{root}/other.xsh".write("##! Other schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let consumer = fp"{root}/consumer.xsh"
  consumer.write("""##! Callback consumer.
use rows
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
## Invokes the callback.
export pure apply(callback: Callback, items: List[rows.Row[Int]]) -> Str { callback("ok", items) }
""")
  let accepted = test.expect(ctx, r"""use rows
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Consumer = module { export pure apply(callback: Callback, items: List[rows.Row[Int]]) -> Str }
pure select(payload: Str, items: List[rows.Row[Int]]) -> Str { let _ = items; payload }
pure generic(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
let consumer = module.load(Path(args[0]))?.require(Consumer)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $consumer.apply(select, items)
print $consumer.apply(generic, items)
""", status: 0, args: [consumer], env: {XSH_MODULE_PATH: root})?
  assert accepted.stdout == "ok\nok\n", accepted.stdout
  for schema in ["rows.Row[Str]", "other.Row[Int]"] {
    let rejected = test.expect(ctx, f"""use rows
use other
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Consumer = module {{ export pure apply(callback: Callback, items: List[rows.Row[Int]]) -> Str }}
pure select(payload, items: List[{schema}]) {{ let _ = items; payload }}
let consumer = module.load(Path(args[0]))?.require(Consumer)?
let items: List[rows.Row[Int]] = [{{value: 4}}]
print \$consumer.apply(select, items)
""", status: 3, args: [consumer], env: {XSH_MODULE_PATH: root})?
    assert "type-error" in rejected.stderr, rejected.stderr
  }
}

test test_module_contract_preserves_static_structural_callback { |ctx|
  let root = test.temp_dir(ctx, name: "generic-schema-static-structural")?
  let consumer = fp"{root}/consumer.xsh"
  consumer.write("""##! Structural callback consumer.
type Plain = {value: Int}
type Callback = pure(payload: Str, items: List[Plain]) -> Str
## Invokes the callback.
export pure apply(callback: Callback, items: List[Plain]) -> Str { callback("ok", items) }
""")
  let output = test.expect(ctx, r"""type Plain = {value: Int}
type Other = {value: Int}
type Callback = pure(payload: Str, items: List[Plain]) -> Str
type Consumer = module { export pure apply(callback: Callback, items: List[Plain]) -> Str }
pure select(payload: Str, items: List[Other]) -> Str { let _ = items; payload }
let consumer = module.load(Path(args[0]))?.require(Consumer)?
let items: List[Plain] = [{value: 4}]
print $consumer.apply(select, items)
""", status: 0, args: [consumer])?
  assert output.stdout == "ok\n", output.stdout
}

test test_module_contract_accepts_monomorphic_callback_with_shared_retained_schema { |ctx|
  let root = test.temp_dir(ctx, name: "monomorphic-shared-schema-contract")?
  fp"{root}/rows.xsh".write("##! Shared schema.\n## Phantom row.\nexport type Row[T] = {value: Int}\n")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Monomorphic schema callback.
use rows
pure select(payload: Str, items: List[rows.Row[Int]]) -> Str { let _ = items; payload }
## The callback.
export let callbacks = {run: select}
""")
  let output = test.expect(ctx, r"""use rows
type Callbacks = {run: pure(payload: Str, items: List[rows.Row[Int]]) -> Str}
type Plugin = module { export let callbacks: Callbacks }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
let items: List[rows.Row[Int]] = [{value: 4}]
print $plugin.callbacks.run("ok", items)
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ok\n", output.stdout
}

test test_module_contract_specializes_a_callback_in_the_error_arm { |ctx|
  let root = test.temp_dir(ctx, name: "result-error-callback")?
  fp"{root}/rows.xsh".write("""##! Shared callback schema.
## A phantom generic row.
export type Row[T] = {value: Int}
""")
  let plugin = fp"{root}/plugin.xsh"
  plugin.write("""##! Callback producer.
use rows
pure select(payload, items: List[rows.Row[Int]]) { let _ = items; payload }
## The callback in the error arm.
export let outcome = Err(select)
""")
  let output = test.expect(ctx, """use rows
type Callback = pure(payload: Str, items: List[rows.Row[Int]]) -> Str
type Plugin = module { export let outcome: Result[Int, Callback] }
let plugin = module.load(Path(args[0]))?.require(Plugin)?
match plugin.outcome {
  Err(callback) => print callback("ready", [{value: 7}])
  Ok(_) => print "unexpected success"
}
""", status: 0, args: [plugin], env: {XSH_MODULE_PATH: root})?
  assert output.stdout == "ready\n", output.stdout
}

test test_module_contract_specializes_generic_method_for_distinct_receivers { |ctx|
  let root = test.temp_dir(ctx, name: "generic-method-receivers")?
  let plugin = fp"{root}/plugin.xsh"
  plugin.write(r"""##! Generic method callback.
pure first(value) -> Int { value.byte_at(0) ?? -1 }
## Exported callback.
export let callbacks = {run: first}
""")
  let output = test.expect(ctx, r"""type TextCallbacks = {run: pure(value: Str) -> Int}
type ByteCallbacks = {run: pure(value: Bytes) -> Int}
type TextPlugin = module { export let callbacks: TextCallbacks }
type BytePlugin = module { export let callbacks: ByteCallbacks }
let loaded = module.load(Path(args[0]))?
let text = loaded.require(TextPlugin)?
let binary = loaded.require(BytePlugin)?
print $text.callbacks.run("abc")
print $binary.callbacks.run(b"\xff")
""", status: 0, args: [plugin])?
  assert output.stdout == "97\n255\n", output.stdout
}
