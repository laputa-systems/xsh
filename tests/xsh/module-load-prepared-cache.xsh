const SHARED = "##! Shared.\n## Value.\nexport const value = 42\n"

const CHECKED = """##! Checked module.
use shared

## The shared value.
export let value: Int = shared.value

## Twice the shared value.
export proc doubled() -> Int {
  shared.value * 2
}
"""

const REJECTED = """##! Checked module.
use shared

## The shared value.
export let value: Int = "many"
"""

const ROWS = """##! Row streams.
stream counted(n: Int) -> Stream[Int] {
  yield n
  yield n + 1
}

## Two rows from `n`.
export proc rows(n: Int) [] -> Stream[Int] { counted(n) }

## Two rows from `n`, failing below zero.
export proc checked_rows(n: Int) [error] -> Result[Stream[Int], Error] {
  fail "negative" when n < 0
  Ok(counted(n))
}
"""

const DELEGATING = """type Rows = module {
  export proc rows(n: Int) [] -> Stream[Int]
  export proc checked_rows(n: Int) [error] -> Result[Stream[Int], Error]
}
let m = module.load(Path(args[0]))?.require(Rows)?
stream delegated(n: Int) -> Stream[Int] {
  yield @m.rows(n)
}
stream held(n: Int) -> Stream[Int] {
  let s = m.rows(n)
  yield @s
  for k in [n + 10, -1] {
    if k > 0 { yield @m.rows(k) }
  }
}
stream checked(n: Int) -> Stream[Int] {
  yield @m.checked_rows(n)?
}
let rows = [delegated(3).collect(), held(5).collect(), checked(7).collect()]
print json.encode(rows)?
let failed = try { checked(-1).collect() }
print (failed is Err(_))
"""

const PRIVATE_FAMILY = """##! A module with a private error family that shares a name.

error SameName = Invalid | Failed

## Fails with the module's own family.
export pure theirs() -> Result[Int, Error] {
  Err(SameName.Failed("theirs"))
}

## Whether `failure` is the module's own `SameName.Failed`.
export pure is_theirs(failure: Error) -> Bool {
  failure is SameName.Failed
}

## The arm that matches `failure` inside the module.
export pure arm(failure: Error) -> Str {
  match failure {
    SameName.Failed => "theirs"
    else => "other"
  }
}
"""

const SAME_NAME_IMPORTER = """use private_family

error SameName = Usage | Failed

pure mine() -> Result[Int, Error] {
  Err(SameName.Failed("mine"))
}

pure here(failure: Error) -> Str {
  match failure {
    SameName.Failed => "mine"
    SameName.Usage => "usage"
    else => "other"
  }
}

proc report(result: Result[Int, Error]) [error] -> Str {
  match result {
    Ok(_) => "ok"
    Err(failure) => f"{failure is SameName.Failed} {here(failure)} {private_family.is_theirs(failure)} {private_family.arm(failure)}"
  }
}

print (report(mine()))
print (report(private_family.theirs()))
print (report(Err(SameName.Usage("usage"))))
"""

const SAME_NAME_LOADER = """error SameName = Usage | Failed

type Private = module {
  export pure theirs() -> Result[Int, Error]
  export pure is_theirs(failure: Error) -> Bool
}

let loaded = module.load(Path(args[0]))?.require(Private)?
match loaded.theirs() {
  Ok(_) => print "ok"
  Err(failure) => print f"{failure is SameName.Failed} {loaded.is_theirs(failure)}"
}
let mine: Result[Int, Error] = Err(SameName.Failed("mine"))
match mine {
  Ok(_) => print "ok"
  Err(failure) => print f"{failure is SameName.Failed} {loaded.is_theirs(failure)}"
}
"""

const EXPORTED_FAMILY = """##! A module that exports its own error family.

## Family.
export error E = A

## Fails with the module's family.
export pure f() -> Result[Int, E] {
  Err(E.A("x"))
}
"""

const SAME_FAMILY_CONTRACT = """error E = A

type P = module {
  export pure f() -> Result[Int, E]
}

match module.load(Path(args[0]))?.require(P) {
  Ok(_) => print "required"
  Err(failure) => print $failure.message
}
"""

type LoaderRun = {status: Int, stdout: Str, stderr: Str}

type StoredImage = {path: Path, ino: Int, mtime_ns: Int}

pure load_and_continue(module_file: Path) -> Str {
  f"""type Checked = module {{
  export let value: Int
  export proc doubled() -> Int
}}
match module.load(p"{module_file}") {{
  Ok(loaded) => {{
    let checked = loaded.require(Checked)?
    print f"loaded {{checked.value}} {{checked.doubled()}}"
  }}
  Err(error) => print f"error {{error.message}}"
}}
print "after"
"""
}

# The native harness prepares programs without the prepared cache, so the
# loader runs as its own `xsh` process.
proc run_loader(ctx: TestContext, root: Path, module_file: Path, cache: Str) [fs, process, env, error] -> Result[LoaderRun] {
  let output = test.run_script(ctx, load_and_continue(module_file), env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: cache}, name: "loader.xsh")?
  {status: output.status, stdout: output.stdout, stderr: output.stderr}
}

proc module_images(cache: Path) [fs, error] -> Result[List[StoredImage]] {
  let images: List[StoredImage] = collect {
    for image in cache.glob("*.module.xshprep")? {
      let stat = fs.stat(image)?
      yield {path: image, ino: stat.ino, mtime_ns: stat.mtime_ns}
    }
  }
  images
}

test test_module_load_reuses_a_cached_module_program { |ctx|
  let root = test.temp_dir(ctx, name: "module-load-cache-reuse")?
  let cache = fp"{root}/cache"
  let module_file = fp"{root}/checked.xsh"
  fp"{root}/shared.xsh".write(SHARED)
  module_file.write(CHECKED)
  let fresh = run_loader(ctx, root, module_file, "off")?
  assert fresh.status == 0, fresh.stderr
  assert fresh.stdout == "loaded 42 84\nafter\n", fresh.stdout
  let cold = run_loader(ctx, root, module_file, cache.display())?
  assert cold.status == fresh.status, cold.stderr
  assert cold.stdout == fresh.stdout, cold.stdout
  assert cold.stderr == fresh.stderr, cold.stderr
  let stored = module_images(cache)?
  assert stored.len() == 1, "the cold run should cache one module program"
  var kept = stored
  for round in ["first hit", "first warm", "second warm"] {
    let warm = run_loader(ctx, root, module_file, cache.display())?
    assert warm.status == fresh.status, f"{round}: {warm.stderr}"
    assert warm.stdout == fresh.stdout, f"{round}: {warm.stdout}"
    assert warm.stderr == fresh.stderr, f"{round}: {warm.stderr}"
    let images = module_images(cache)?
    if round == "first hit" {
      assert [image.path for image in images] == [image.path for image in stored], "the first hit added or removed a module program"
      kept = images
    }
    assert images == kept, f"{round}: the warm run rewrote the cached module program"
  }
}

test test_module_load_build_failures_stay_catchable_with_a_warm_cache { |ctx|
  let root = test.temp_dir(ctx, name: "module-load-cache-failure")?
  let cache = fp"{root}/cache"
  let module_file = fp"{root}/checked.xsh"
  fp"{root}/shared.xsh".write(SHARED)
  module_file.write(CHECKED)
  let loaded = run_loader(ctx, root, module_file, cache.display())?
  assert loaded.stdout == "loaded 42 84\nafter\n", loaded.stdout
  let stored = module_images(cache)?
  assert stored.len() == 1

  module_file.write(REJECTED)
  let fresh = run_loader(ctx, root, module_file, "off")?
  assert fresh.status == 0, fresh.stderr
  assert fresh.stdout.starts_with(f"error module `{module_file}` failed to check: "), fresh.stdout
  assert fresh.stdout.ends_with("\nafter\n"), fresh.stdout
  for round in ["first warm", "second warm"] {
    let cached = run_loader(ctx, root, module_file, cache.display())?
    assert cached.status == fresh.status, f"{round}: {cached.stderr}"
    assert cached.stdout == fresh.stdout, f"{round}: {cached.stdout}"
    assert cached.stderr == fresh.stderr, f"{round}: {cached.stderr}"
    assert module_images(cache)? == stored, f"{round}: a module that failed to check changed the cache"
  }
}

# A stream producer delegates to a stream export of a module held in a
# top-level `let`, with the prepared cache off on both routes, cold and warm.
test test_stream_producer_delegates_to_a_loaded_module_export { |ctx|
  let root = test.temp_dir(ctx, name: "module-load-stream-delegation")?
  let rows = fp"{root}/rows.xsh"
  rows.write(ROWS)
  let script = test.temp_file(ctx, name: "delegating.xsh", contents: bytes.from_text(DELEGATING))?
  let cache = fp"{root}/cache"
  let xsh = ctx.xsh_bin
  let expected = "[[3,4],[5,6,15,16],[7,8]]\ntrue\n"
  let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script $rows
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script $rows
  let cold = run.capture --text XSH_PREPARED_CACHE=$cache env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script $rows
  let warm = run.capture --text XSH_PREPARED_CACHE=$cache env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script $rows
  for output in [direct, frames, cold, warm] {
    assert output.status.ok, output.stderr
    assert output.stdout == expected, output.stdout + output.stderr
  }
  assert module_images(cache)?.len() == 1, "the cold run should cache the loaded module program"
}

# A module's private error family keeps its identity beside an importer's
# family of the same name, in both directions, with the prepared cache off,
# cold and warm, and through `module.load`.
test test_private_error_families_do_not_enter_the_importer_namespace { |ctx|
  let root = test.temp_dir(ctx, name: "private-error-family")?
  let cache = fp"{root}/cache"
  let module_file = fp"{root}/private_family.xsh"
  module_file.write(PRIVATE_FAMILY)
  let script = fp"{root}/importer.xsh"
  script.write(SAME_NAME_IMPORTER)
  let loader = fp"{root}/loader.xsh"
  loader.write(SAME_NAME_LOADER)
  let xsh = ctx.xsh_bin
  let imported = "true mine false other\nfalse other true theirs\nfalse usage false other\n"
  let loaded = "false true\ntrue false\n"
  for setting in ["off", cache.display(), cache.display()] {
    let direct = run.capture --text XSH_PREPARED_CACHE=$setting env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
    assert direct.status.ok, direct.stderr
    assert direct.stdout == imported, direct.stdout + direct.stderr
    let dynamic = run.capture --text XSH_PREPARED_CACHE=$setting env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $loader $module_file
    assert dynamic.status.ok, dynamic.stderr
    assert dynamic.stdout == loaded, dynamic.stdout + dynamic.stderr
  }
}

# A loader's own `error E` is a different family from a loaded module's
# exported `E`, so a contract that names the loader's family refuses the
# module at `require` instead of letting its failure match the loader's arms.
test test_a_contract_family_does_not_meet_a_loaded_module_family_of_the_same_name { |ctx|
  let root = test.temp_dir(ctx, name: "contract-family")?
  let cache = fp"{root}/cache"
  let module_file = fp"{root}/fam.xsh"
  module_file.write(EXPORTED_FAMILY)
  let loader = fp"{root}/loader.xsh"
  loader.write(SAME_FAMILY_CONTRACT)
  let xsh = ctx.xsh_bin
  let refused = "module does not satisfy its contract: mismatched export `f`: expected `export pure f() -> Result[Int, E]`, found `export pure f() -> Result[Int, fam.E]` (the return type is Result[Int, fam.E], the contract declares Result[Int, E])"
  for setting in ["off", cache.display(), cache.display()] {
    let loaded = run.capture --text XSH_PREPARED_CACHE=$setting env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $loader $module_file
    assert loaded.status.ok, loaded.stderr
    assert refused in loaded.stdout, loaded.stdout + loaded.stderr
    assert "required" not in loaded.stdout, loaded.stdout
  }
}

# Dynamic module preparation may omit non-callable tests. Direct XSHT
# execution must still run their bodies, including a failing assertion.
test test_loaded_module_declarations_still_run_as_native_tests { |ctx|
  let root = test.temp_dir(ctx, name: "module-native-tests")?
  fp"{root}/tests".mkdir()
  fp"{root}/tests/plugin.xsh".write("""##! Plugin.
## Doubles a number.
export pure double(n: Int) -> Int { n * 2 }

test doubles { assert double(2) == 4 }
test sentinel { assert false, "fixture sentinel" }
""")
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  cd (root) {
    let passing = run.capture --text $xsht test --jobs 1 --exact-id "tests/plugin.xsh::doubles"
    assert passing.status.exited_with(0), passing.stdout + passing.stderr
    assert "1 passed; 0 failed; 0 skipped" in passing.stdout, passing.stdout
    let failing = run.capture --text $xsht test --jobs 1 --exact-id "tests/plugin.xsh::sentinel"
    assert failing.status.exited_with(1), failing.stdout + failing.stderr
    assert "fixture sentinel" in failing.stdout, failing.stdout + failing.stderr
    assert "0 passed; 1 failed; 0 skipped" in failing.stdout, failing.stdout
  }
}
