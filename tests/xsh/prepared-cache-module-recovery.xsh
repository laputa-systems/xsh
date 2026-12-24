# Additive native ports of the existing dynamic-module cache recovery
# contracts. Keep the Rust originals until matched platform gates pass.
const HELPER = """##! Helper.
## Value.
export pure value() -> Int { 1 }

proc deny(name: Str) -> Result[Int, Error] {
  fail f"cannot build {name}"
}

## Refuses a build.
export proc refuse(name: Str) -> Result[Int, Error] {
  let value = deny(name)?
  Ok(value)
}
"""
const GOOD = """##! Checked.
use helper

## Value.
export let value: Int = helper.value()
"""
const BAD = """##! Checked.
use helper

## Value.
export let value: Int = "many"
"""
const CATCH = """match module.load(p"MODULE") {
  Ok(_) => print "loaded"
  Err(error) => print f"error {error.message}"
}
print "after"
"""
const PLUGIN_LOADER = """type Plugin = module { export pure value() -> Int }
print "entry-start"
match module.load(p"MODULE") {
  Ok(loaded) => {
    print "loaded"
    print (loaded.require(Plugin)?.value())
  }
  Err(error) => print f"recovered {error.message}"
}
print "entry-end"
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}

type Entry = {lookup: Str, store: Str, proof: Str}

type Receipt = {receipt: Str, version: Int, entry: Entry, modules: Map[Int]}

type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

type PluginRun = {stdout: Str, images: List[Image]}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "module-cache-repair")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "module-repair-stdout")
  let stderr = test.temp_path(ctx, name: "module-repair-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: script.parent().bytes(),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, script],
    cwd: script.parent(),
    env: settings,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc module_images(cache: Path) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if child.name.ends_with(".module.xshprep") {
        let info = fs.stat(child.path)?
        yield {name: child.name, ino: info.ino, mtime_ns: info.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

test test_prepared_cache_keeps_module_build_errors_catchable { |ctx|
  let root = fixture(ctx)?
  let source = fp"{root}/checked.xsh"
  let loader = fp"{root}/catch.xsh"
  loader.write(CATCH.replace("MODULE", with: source.display()))
  let cache = fp"{root}/module-errors"
  source.write(BAD)
  let rejected = invoke(ctx, loader, "off")?
  assert rejected.code == 0
  assert rejected.stdout.decode_lossy().starts_with(f"error module `{source}` failed to check: "), rejected.stdout.decode_lossy()
  for label in ["broken cold", "broken warm"] {
    assert invoke(ctx, loader, cache.display())? == rejected, label
    assert module_images(cache)?.is_empty(), f"{label}: a module that failed to check stored an image"
  }

  source.write(GOOD)
  assert invoke(ctx, loader, "off")? == invoke(ctx, loader, cache.display())?, "repaired"
  assert module_images(cache)?.len() == 1, "the repaired module stored no image"
  source.write(BAD)
  assert invoke(ctx, loader, cache.display())? == rejected, "broken after a stored image"
}

pure plugin_source(value: Int, unused: Str) -> Str {
  f"##! Plugin.\n## Value.\nexport pure value() -> Int {{ {value} }}\n\npure unused() -> Int {{ {unused} }}\n"
}

pure loaded(value: Int) -> Str {
  f"entry-start\nloaded\n{value}\nentry-end\n"
}

proc plugin_run(
  ctx: TestContext,
  label: Str,
  source: Path,
  script: Path,
  cache: Path,
  text: Str,
  lookup: Str,
  store: Str,
  wanted: Map[Int],
) -> Result[PluginRun] {
  source.write(text)
  let fresh = invoke(ctx, script, "off")?
  let receipt = test.temp_path(ctx, name: "module-repair-receipt")
  let cached = invoke(ctx, script, cache.display(), receipt:)?
  assert cached == fresh, label
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  assert row.entry.lookup == lookup and row.entry.store == store, label
  for {key, value} in wanted {
    assert row.modules.get(key)? == value, f"{label}: {key} in {lines[0]}"
  }

  Ok({stdout: cached.stdout as Str, images: module_images(cache)?})
}

test test_prepared_cache_follows_a_dynamic_plugin_through_edits_and_build_errors_under_a_warm_entry { |ctx|
  let root = fixture(ctx)?
  let plugin = fp"{root}/plugin.xsh"
  let script = fp"{root}/plugin-loader.xsh"
  script.write(PLUGIN_LOADER.replace("MODULE", with: plugin.display()))
  let cache = fp"{root}/plugin"
  let first = plugin_run(
    ctx,
    "first load",
    plugin,
    script,
    cache,
    plugin_source(7, "1"),
    "miss",
    "stored",
    {miss: 1, stored: 1},
  )?
  assert first.stdout == loaded(7)
  assert first.images.len() == 1
  let warm = plugin_run(ctx, "warm", plugin, script, cache, plugin_source(7, "1"), "hit", "none", {hit: 1, none: 1})?
  assert warm == first
  let edited = plugin_run(
    ctx,
    "edited plugin under a warm entry",
    plugin,
    script,
    cache,
    plugin_source(8, "1"),
    "hit",
    "none",
    {miss: 1, stored: 1},
  )?
  assert edited.stdout == loaded(8)
  assert edited.images.len() == 2
  for {label, broken, diagnostic} in [
    {label: "type error in an uncalled function", broken: plugin_source(8, "\"text\""), diagnostic: "failed to check"},
    {label: "syntax error in an uncalled function", broken: plugin_source(8, "["), diagnostic: "failed to parse"},
  ] {
    for state in ["cold", "warm"] {
      let case_label = f"{label} ({state})"
      let rejected = plugin_run(
        ctx,
        case_label,
        plugin,
        script,
        cache,
        broken,
        "hit",
        "none",
        {hit: 0, miss: 0, stored: 0},
      )?
      assert rejected.stdout.starts_with("entry-start\nrecovered module ") and rejected.stdout.ends_with(
        "\nentry-end\n",
      ), f"{case_label}: {rejected.stdout}"
      assert diagnostic in rejected.stdout and "loaded" not in rejected.stdout, f"{case_label}: {rejected.stdout}"
      assert rejected.images == edited.images, f"{case_label}: a plugin that failed to build changed the stored images"
    }
  }

  let repaired = plugin_run(
    ctx,
    "repaired plugin",
    plugin,
    script,
    cache,
    plugin_source(8, "1"),
    "hit",
    "none",
    {hit: 1, none: 1},
  )?
  assert repaired == edited
  let next = plugin_run(
    ctx,
    "plugin edited again",
    plugin,
    script,
    cache,
    plugin_source(9, "1"),
    "hit",
    "none",
    {miss: 1, stored: 1},
  )?
  assert next.stdout == loaded(9)
  assert next.images.len() == 3
}
