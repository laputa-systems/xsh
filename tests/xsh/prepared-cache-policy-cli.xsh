# These are subprocess tests: the evaluator running XSHT does not use the
# prepared cache for the test bodies themselves.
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

proc inner(name: Str) -> Result[Int, Error] {
  helper.refuse(name)
}

## Builds the recipe.
export proc build(name: Str) -> Result[Int, Error] {
  let value = inner(name)?
  Ok(value + helper.value())
}
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}

type Entry = {lookup: Str, store: Str, proof: Str}

type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}

type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "prepared-cache-policy")?.resolve()?
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(
  ctx: TestContext,
  script: Path,
  home: Path,
  setting: Str? = null,
  xdg: Path? = null,
  receipt: Path? = null,
) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-stdout")
  let stderr = test.temp_path(ctx, name: "cache-stderr")
  var settings: Map[Str, Bytes] = {HOME: home.bytes(), LC_ALL: b"C", XSH_PREPARED_CACHE_VERIFY: b"full"}
  if let value = setting { settings["XSH_PREPARED_CACHE"] = bytes.from_text(value) }
  if let path = xdg { settings["XDG_CACHE_HOME"] = path.bytes() }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, script],
    cwd: script.parent(),
    env: settings,
    env_clear: true,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc names(root: Path) -> Result[List[Str]] {
  fs.children(root, stat: false)? |> map .name |> sort |> collect()
}

proc images(cache: Path) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if ! child.name.ends_with(".xshexe") {
        assert child.name.ends_with(".xshprep"), child.name
        let stat = fs.stat(child.path)?
        yield {name: child.name, ino: stat.ino, mtime_ns: stat.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

proc read_receipt(path: Path) -> Result[Receipt] {
  let lines = path.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache"
  assert row.version == 1
  Ok(row)
}

proc require_receipt(path: Path, policy: Str, lookup: Str, store: Str) {
  let row = read_receipt(path)?
  assert row.policy == policy
  assert row.entry == {lookup, store, proof: "none"}
}

test test_prepared_cache_empty_setting_writes_nothing { |ctx|
  let root = fixture(ctx)?
  let home = test.temp_dir(ctx, name: "empty-setting-home")?
  let script = fp"{root}/greet.xsh"
  script.write("print \"plain\"\n")
  let off = invoke(ctx, script, home, setting: "off")?
  assert off == {code: 0, stdout: b"plain\n", stderr: b""}, off.stderr.decode_lossy()
  assert invoke(ctx, script, home, setting: "")? == off
  assert names(root)? == ["greet.xsh", "helper.xsh", "plugin.xsh"]
  assert names(home)?.is_empty()
}

test test_raw_dynamic_module_paths_have_distinct_initializers { |ctx|
  let root = test.temp_dir(ctx, name: "dynamic-module-raw-keys")?.resolve()?
  let first = bytes.concat([root.bytes(), b"/plugin-\xff.xsh"]) as Path
  let second = bytes.concat([root.bytes(), b"/plugin-\xfe.xsh"]) as Path
  let plugin = r"""##! A plugin with observable initialization.
proc announce() -> Int {
  let ledger = p"init.log"
  ledger.write(ledger.read_text()? + "MARK\n")
  NUMBER
}
## The value computed by initialization.
export let value = announce()
"""
  if let Err(failure) = first.write(plugin.replace("MARK", with: "first").replace("NUMBER", with: "101")) {
    assert (failure.errno ?? 0) in [84, 92, 95, 45], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  second.write(plugin.replace("MARK", with: "second").replace("NUMBER", with: "202"))
  fp"{root}/alias.xsh".symlink(to: first)
  let script = fp"{root}/main.xsh"
  script.write(r"""
type Plugin = module { export let value: Int }
let a = b"plugin-\xff.xsh" as Path
let b = b"plugin-\xfe.xsh" as Path
let first = module.load(a)?.require(Plugin)?
let second = module.load(b)?.require(Plugin)?
let alias_value = module.load(p"alias.xsh")?.require(Plugin)?
let repeated_first = module.load(a)?.require(Plugin)?
let repeated_second = module.load(b)?.require(Plugin)?
print f"{first.value} {second.value} {alias_value.value} {repeated_first.value} {repeated_second.value}"
""")
  let cache = fp"{root}/cache"
  cache.mkdir()
  let ledger = fp"{root}/init.log"
  for setting in ["off", cache.display(), cache.display()] {
    ledger.write("")
    let result = invoke(ctx, script, root, setting:)?
    assert result.code == 0, result.stderr.decode_lossy()
    assert result.stdout == b"101 202 101 101 202\n", result.stdout.decode_lossy()
    assert result.stderr == b"", result.stderr.decode_lossy()
    assert ledger.read_text()? == "first\nsecond\n"
  }
}

test test_prepared_cache_default_home_and_xdg_policy { |ctx|
  let root = fixture(ctx)?
  let home = fp"{root}/home"
  home.mkdir()
  let xdg = fp"{root}/xdg"
  let requested = fp"{root}/receipt.jsonl"
  let script = fp"{root}/greet.xsh"
  script.write("use helper\nprint (helper.value())\n")
  let off = invoke(ctx, script, home, setting: "off")?
  assert off == {code: 0, stdout: b"1\n", stderr: b""}, off.stderr.decode_lossy()

  for disabled in ["off", "", "relative/cache"] {
    if requested.exists() { requested.remove() }
    assert invoke(ctx, script, home, setting: disabled, receipt: requested)? == off, disabled
    require_receipt(requested, "off", "disabled", "none")
    assert names(home)?.is_empty(), disabled
    assert ! fp"{root}/relative".exists()?
  }

  let platform = system.uname()?.sysname
  assert platform in ["Linux", "Darwin"]
  let cache = if platform == "Darwin" { fp"{home}/Library/Caches/xsh/prepared" } else { fp"{home}/.cache/xsh/prepared" }
  requested.remove()
  assert invoke(ctx, script, home, receipt: requested)? == off
  require_receipt(requested, "default", "miss", "stored")
  let cold = images(cache)?
  assert ! cold.is_empty()
  assert fs.stat(cache)?.mode.bit_and(0o777) == 0o700

  requested.remove()
  assert invoke(ctx, script, home, receipt: requested)? == off
  require_receipt(requested, "default", "hit", "none")
  assert images(cache)? == cold, "warm default cache changed"

  if platform == "Linux" {
    requested.remove()
    assert invoke(ctx, script, home, xdg:, receipt: requested)? == off
    require_receipt(requested, "default", "miss", "stored")
    assert ! images(fp"{xdg}/xsh/prepared")?.is_empty()
  }
}

test test_prepared_cache_never_creates_missing_home { |ctx|
  let root = fixture(ctx)?
  let home = fp"{root}/missing-home"
  let script = fp"{root}/greet.xsh"
  script.write("print \"plain\"\n")
  let off = invoke(ctx, script, home, setting: "off")?
  assert off == {code: 0, stdout: b"plain\n", stderr: b""}, off.stderr.decode_lossy()
  assert invoke(ctx, script, home)? == off
  assert ! home.exists()?
}

test test_prepared_cache_rejected_program_stores_no_image { |ctx|
  let root = fixture(ctx)?
  let home = test.temp_dir(ctx, name: "reject-home")?
  let cache = fp"{root}/caches/rejected"
  let script = fp"{root}/rejected.xsh"
  script.write("let count: Int = \"many\"\nprint count\n")
  let off = invoke(ctx, script, home, setting: "off")?
  assert off.code == 2
  assert off.stdout == b""
  assert ! off.stderr.is_empty()
  for attempt in [1, 2] {
    assert invoke(ctx, script, home, setting: cache.display())? == off, f"attempt {attempt}"
    assert images(cache)?.is_empty()
  }
}

test test_prepared_cache_receipt_does_not_change_the_run_or_cache { |ctx|
  let root = fixture(ctx)?
  let home = test.temp_dir(ctx, name: "receipt-home")?
  let plain = fp"{root}/caches/plain"
  let observed = fp"{root}/caches/observed"
  let receipt = fp"{root}/receipt.jsonl"
  let recipe = fp"{root}/recipe.xsh"
  let script = fp"{root}/loader.xsh"
  recipe.write(RECIPE)
  script.write(f"""type Recipe = module {{
  export let ver: Str
  export let files: List[Path]
  export proc build(name: Str) -> Result[Int, Error]
}}
let recipe = module.load(p"{recipe}")?.require(Recipe)?
print f"ver {{recipe.ver}} files {{recipe.files.len()}}"
print (recipe.build("tool")?)
""")
  let off = invoke(ctx, script, home, setting: "off")?
  assert off.code == 3
  assert off.stdout == b"ver 1.1 files 2\n", off.stderr.decode_lossy()
  assert "cannot build tool" in off.stderr.decode_lossy()
  for state in ["cold", "warm"] {
    let without = invoke(ctx, script, home, setting: plain.display())?
    assert without == off, state
    if receipt.exists() { receipt.remove() }
    assert invoke(ctx, script, home, setting: observed.display(), receipt:)? == without, state
    let lookup = if state == "cold" { "miss" } else { "hit" }
    let store = if state == "cold" { "stored" } else { "none" }
    require_receipt(receipt, "directory", lookup, store)
    let a = images(plain)?
    let b = images(observed)?
    assert ! a.is_empty()
    # Independent directories have different inodes and timestamps, but must
    # contain the exact same named images and serialized bytes.
    assert [{name: image.name, data: image.data} for image in a] == [{name: image.name, data: image.data} for image in b], state
  }

  let before = images(observed)?
  let inside = fp"{observed}/receipt.jsonl"
  assert invoke(ctx, script, home, setting: observed.display(), receipt: inside)? == off
  assert ! inside.exists()?
  assert images(observed)? == before
  let unwritable = fp"{root}/missing-directory/receipt.jsonl"
  assert invoke(ctx, script, home, setting: observed.display(), receipt: unwritable)? == off
  assert ! unwritable.exists()?
  assert images(observed)? == before
}
