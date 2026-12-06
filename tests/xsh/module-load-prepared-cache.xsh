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
  for round in ["first warm", "second warm"] {
    let warm = run_loader(ctx, root, module_file, cache.display())?
    assert warm.status == fresh.status, f"{round}: {warm.stderr}"
    assert warm.stdout == fresh.stdout, f"{round}: {warm.stdout}"
    assert warm.stderr == fresh.stderr, f"{round}: {warm.stderr}"
    assert module_images(cache)? == stored, f"{round}: the warm run rewrote the cached module program"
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
