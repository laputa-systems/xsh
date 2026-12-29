# Native public full-verifier coverage of module image reuse after unrelated
# failed loads and named record access. Rust proof-envelope originals remain.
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
const PRELUDE = """match module.load(p"BROKEN_PATH") {
  Ok(_) => print "unexpected"
  Err(error) => print f"error {error.message}"
}
"""
const CHILD_RECORDS = """##! Records.

## A row.
export type Row = {lane57_row_a: Int, lane57_row_b: Int}

## Builds a row.
export pure make(n: Int) -> Row { {lane57_row_a: n, lane57_row_b: n * 10} }

## Builds a record whose field only this module names.
export pure secret(n: Int) -> Record { {lane57_child_secret: n} }

## A held row.
export let row: Row = make(4)

## A held record whose field only this module names.
export let hidden: Record = {lane57_child_hidden: 9}
"""
const RECORD_READER = """type Row = {lane57_row_a: Int, lane57_row_b: Int}
type Records = module {
  export pure make(n: Int) -> Row
  export pure secret(n: Int) -> Record
  export let row: Row
  export let hidden: Record
}
let child = module.load(Path(args[0]))?.require(Records)?
let made = child.make(2)
print f"{child.row.lane57_row_a} {child.row.lane57_row_b} {made.lane57_row_a} {made.lane57_row_b}"
let secret_key = ["lane57", "child", "secret"].join("_")
let hidden_key = ["lane57", "child", "hidden"].join("_")
let secret = child.secret(3).get(secret_key)?.require(Int)?
let hidden = child.hidden.get(hidden_key)?.require(Int)?
print f"{secret} {hidden} {child.hidden.keys().join(",")}"
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-module-image-reuse")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, args: List[Str] = [], receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "module-reuse-stdout")
  let stderr = test.temp_path(ctx, name: "module-reuse-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_ORACLE: b"",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: script.parent().bytes(),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, @args],
    cwd: script.parent(), env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc compare(ctx: TestContext, script: Path, cache: Path, expected: Run, lookup: Str, store: Str, args: List[Str]) {
  let receipt = test.temp_path(ctx, name: "module-reuse-receipt")
  let cached = invoke(ctx, script, cache.display(), args:, receipt:)?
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

proc fill(ctx: TestContext, script: Path, cache: Path, expected: Run, args: List[Str] = []) -> Result[List[Image]] {
  compare(ctx, script, cache, expected, "miss", "stored", args)
  let stored = images(cache)?
  assert !stored.is_empty()
  compare(ctx, script, cache, expected, "hit", "none", args)
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_reuses_module_load_preparations_full_verification { |ctx|
  let root = fixture(ctx)?
  let recipe = fp"{root}/recipe.xsh"
  recipe.write(RECIPE)
  let loader_text = LOADER.replace("RECIPE_PATH", with: recipe.display())
  let loader = fp"{root}/loader.xsh"
  loader.write(loader_text)
  let cache = fp"{root}/modules"
  let uncached = invoke(ctx, loader, "off")?
  assert uncached.stdout.decode_lossy().starts_with("ver 1.1 files 2\n")
  let stderr = uncached.stderr.decode_lossy()
  assert "cannot build tool" in stderr and "helper.xsh:" in stderr and "recipe.xsh:" in stderr, stderr
  let _ = fill(ctx, loader, cache, uncached)?
  assert images(cache, modules_only: true)?.len() == 1
  for index, case in [
    {label: "import-free failure", source: "##! Broken.\n## Value.\nexport let value: Int = \"many\"\n"},
    {label: "failure with an import", source: "##! Broken.\nuse helper\n\n## Value.\nexport let value: Int = \"many\"\n"},
  ] {
    let broken = fp"{root}/broken-{index}.xsh"
    broken.write(case.source)
    let shifted = fp"{root}/shifted-{index}.xsh"
    shifted.write(PRELUDE.replace("BROKEN_PATH", with: broken.display()) + loader_text)
    let expected = invoke(ctx, shifted, "off")?
    assert "failed to check" in expected.stdout.decode_lossy(), case.label
    let before = images(cache, modules_only: true)?
    assert invoke(ctx, shifted, cache.display())? == expected, case.label
    let after = images(cache, modules_only: true)?
    assert after == before, f"{case.label}: loading an unrelated failing module rebuilt the recipe"
    assert invoke(ctx, shifted, cache.display())? == expected, case.label
    assert images(cache, modules_only: true)? == after, f"{case.label}: the warm run prepared the recipe again"
  }
}

test test_prepared_cache_reads_module_records_by_field_from_the_image_tail_full_verification { |ctx|
  let root = fixture(ctx)?
  let child = fp"{root}/records.xsh"
  child.write(CHILD_RECORDS)
  let reader = fp"{root}/record-reader.xsh"
  reader.write(RECORD_READER)
  let args = [child.display()]
  let off = invoke(ctx, reader, "off", args:)?
  assert off.stdout == b"4 40 2 20\n3 9 lane57_child_hidden\n", off.stderr.decode_lossy()
  let stored = fill(ctx, reader, fp"{root}/records", off, args:)?
  assert [image for image in stored if image.name.ends_with(".module.xshprep")].len() == 1
}
