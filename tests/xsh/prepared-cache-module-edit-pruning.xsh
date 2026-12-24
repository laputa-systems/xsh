# Native public full-verifier coverage of module image independence after
# edits and imported-function pruning. Rust proof-envelope originals remain.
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
const RECIPE = """##! A recipe.
use helper

## Version.
export let ver = f"1.{helper.value()}"

## Files.
export let files = [p"usr/bin/tool", p"usr/share/doc"]

proc inner(name: Str) -> Result[Int] {
  helper.refuse(name)
}

## Builds the recipe.
export proc build(name: Str) -> Result[Int, Error] {
  let value = inner(name)?
  Ok(value + helper.value())
}
"""
const LOADER = """type Recipe = module {
  export let ver: Str
  export let files: List[Path]
  export proc build(name: Str) -> Result[Int, Error]
}
let recipe = module.load(p"RECIPE_PATH")?.require(Recipe)?
print f"ver {recipe.ver} files {recipe.files.len()}"
print (recipe.build("tool")?)
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-module-edit-pruning")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "module-edit-pruning-stdout")
  let stderr = test.temp_path(ctx, name: "module-edit-pruning-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_ORACLE: b"",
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

proc compare(ctx: TestContext, script: Path, cache: Path, expected: Run, lookup: Str, store: Str) {
  let receipt = test.temp_path(ctx, name: "module-edit-pruning-receipt")
  let cached = invoke(ctx, script, cache.display(), receipt:)?
  assert cached == expected, cached.stderr.decode_lossy()
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1 and row.policy == "directory"
  assert row.entry.lookup == lookup and row.entry.store == store
}

proc images(cache: Path, modules_only = false) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if !child.name.ends_with(".xshexe") and (!modules_only or child.name.ends_with(".module.xshprep")) {
        assert child.name.ends_with(".xshprep"), child.name
        let stat = fs.stat(child.path)?
        yield {name: child.name, ino: stat.ino, mtime_ns: stat.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

proc fill(ctx: TestContext, script: Path, cache: Path, expected: Run) -> Result[List[Image]] {
  compare(ctx, script, cache, expected, "miss", "stored")
  let stored = images(cache)?
  assert !stored.is_empty()
  compare(ctx, script, cache, expected, "hit", "none")
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_rebuilds_module_images_after_an_edit_full_verification { |ctx|
  let root = fixture(ctx)?
  let recipe = fp"{root}/recipe.xsh"
  let helper = fp"{root}/helper.xsh"
  recipe.write(RECIPE)
  let loader = fp"{root}/loader.xsh"
  loader.write(LOADER.replace("RECIPE_PATH", with: recipe.display()))
  let cache = fp"{root}/module-edit"
  let _ = fill(ctx, loader, cache, invoke(ctx, loader, "off")?)?
  var stored = images(cache, modules_only: true)?
  assert stored.len() == 1
  for case in [
    {label: "recipe edit", path: recipe, source: RECIPE, edited: RECIPE.replace("1.{", with: "2.{"), stdout: "ver 2.1 files 2\n"},
    {label: "import edit", path: helper, source: HELPER, edited: HELPER.replace("{ 1 }", with: "{ 3 }"), stdout: "ver 1.3 files 2\n"},
  ] {
    case.path.write(case.edited)
    let output = invoke(ctx, loader, cache.display())?
    assert output == invoke(ctx, loader, "off")?, case.label
    assert output.stdout.decode_lossy().starts_with(case.stdout), case.label
    let after = images(cache, modules_only: true)?
    for image in stored { assert image in after, f"{case.label}: an earlier module image changed" }
    let earlier_names = [image.name for image in stored]
    let added = [image.name for image in after if image.name not in earlier_names]
    assert added.len() == 1, f"{case.label}: the edited module should store exactly one new image"
    assert invoke(ctx, loader, cache.display())? == output, case.label
    assert images(cache, modules_only: true)? == after, f"{case.label}: the edited module did not reuse its own image"
    stored = after
    case.path.write(case.source)
  }
  assert stored.len() == 3
  assert invoke(ctx, loader, cache.display())? == invoke(ctx, loader, "off")?
  assert images(cache, modules_only: true)? == stored, "restoring the sources did not reuse the original module image"
}

proc entry_bytes(ctx: TestContext, used: Str, more: Bool) -> Result[Int] {
  let root = fixture(ctx)?
  var library = "##! Library.\n## Used.\nexport pure used() -> Int { " + used + " }\n"
  if more {
    for index in range(0, 40) {
      library += "## Unused.\n" + f"export pure unused_{index}(value: Int) -> Int " + "{ value + " + f"{index}" + " }\n"
    }
  }
  fp"{root}/library.xsh".write(library)
  let entry = fp"{root}/entry.xsh"
  entry.write("use library\nproc main() {\n  print (library.used())\n}\n")
  let stored = fill(ctx, entry, fp"{root}/pruned", invoke(ctx, entry, "off")?)?
  var total = 0
  for image in stored { total += image.data.len() }
  Ok(total)
}

test test_prepared_cache_omits_imported_functions_no_root_statement_reaches_full_verification { |ctx|
  let calls = [f" + unused_{index}({index})" for index in range(0, 40)].join("")
  let lone = entry_bytes(ctx, "1", false)?
  let unreached = entry_bytes(ctx, "1", true)? - lone
  let reached = entry_bytes(ctx, "1" + calls, true)? - lone
  assert unreached >= 0 and reached >= 0
  assert unreached * 4 < reached, f"unreached imports were prepared: 40 of them add {unreached} bytes, and {reached} once reached"
}
