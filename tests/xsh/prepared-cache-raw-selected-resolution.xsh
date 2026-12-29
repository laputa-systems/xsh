# Native public resolution contracts for raw module cwd and selected
# command closure isolation. Retain all Rust originals and proof checks.
const COUNTED = """##! Counted.

proc bump() [fs, error] -> Result[Int] {
  let file = p"COUNT_PATH"
  let count = if file.exists() { file.read_text()? as Int } else { 0 }
  file.write(f"{count + 1}")?
  Ok(count + 1)
}

## Times initialized.
export let value: Int = bump()?
"""
const LOADER = """type Counted = module { export let value: Int }
for file in [p"counted.xsh", p"./counted.xsh"] {
  print module.load(file)?.require(Counted)?.value
}
"""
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
const SELECTED = """# xsh: selected-cli
use helper
use neighbor
cli main alpha() { print (helper.value()) }
cli main beta() { print (neighbor.value()) }
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-raw-selected-resolution")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, cwd: Path, script: Path, cache: Str, args: List[Str] = [], receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-resolution-stdout")
  let stderr = test.temp_path(ctx, name: "cache-resolution-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_ORACLE: b"",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: cwd.bytes(),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, @args],
    cwd:, env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc compare(ctx: TestContext, script: Path, cache: Path, expected: Run, args: List[Str], lookup: Str, store: Str) {
  let receipt = test.temp_path(ctx, name: "cache-resolution-receipt")
  let cached = invoke(ctx, script.parent(), script, cache.display(), args:, receipt:)?
  assert cached == expected, cached.stderr.decode_lossy()
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1 and row.policy == "directory"
  assert row.entry.lookup == lookup and row.entry.store == store
}

proc images(cache: Path) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if !child.name.ends_with(".xshexe") {
        assert child.name.ends_with(".xshprep"), child.name
        let stat = fs.stat(child.path)?
        yield {name: child.name, ino: stat.ino, mtime_ns: stat.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

proc fill(ctx: TestContext, script: Path, cache: Path, args: List[Str]) -> Result[List[Image]] {
  let expected = invoke(ctx, script.parent(), script, "off", args:)?
  compare(ctx, script, cache, expected, args, "miss", "stored")
  let stored = images(cache)?
  assert !stored.is_empty()
  compare(ctx, script, cache, expected, args, "hit", "none")
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_initializes_a_module_in_a_non_utf8_directory_once { |ctx|
  let root = fixture(ctx)?
  let count = fp"{root}/COUNT"
  let raw = b"plugins-\xff" as Path
  let directory = fp"{root}/{raw}"
  match directory.mkdir() {
    Ok(_) => {}
    Err(failure) => {
      # The Rust original permits only an actual Darwin EILSEQ rejection.
      if system.uname()?.sysname == "Darwin" and failure.errno == 92 {
        test.skip("host filesystem rejected invalid UTF-8 directory name")
        return
      }
      assert false, failure.message
    }
  }
  assert directory.bytes().ends_with(b"/plugins-\xff")
  fp"{directory}/counted.xsh".write(COUNTED.replace("COUNT_PATH", with: count.display()))
  fp"{directory}/loader.xsh".write(LOADER)
  let cache = fp"{root}/non-utf8"
  for case in [{label: "off", setting: "off"}, {label: "cold", setting: cache.display()}, {label: "warm", setting: cache.display()}] {
    if count.exists() { count.remove() }
    let output = invoke(ctx, directory, p"loader.xsh", case.setting)?
    assert output.code == 0 and output.stdout == b"1\n1\n", f"{case.label}: {output.stderr.decode_lossy()}"
  }
}

test test_prepared_cache_validates_the_selected_command_closure_full_verification { |ctx|
  let root = fixture(ctx)?
  let peer = fp"{root}/neighbor.xsh"
  peer.write(HELPER.replace("{ 1 }", with: "{ 2 }"))
  let entry = fp"{root}/tool.xsh"
  entry.write(SELECTED)
  let cache = fp"{root}/projection"
  let _ = fill(ctx, entry, cache, ["alpha"])?
  let before = fill(ctx, entry, cache, ["beta"])?
  assert invoke(ctx, root, entry, cache.display(), args: ["beta"])?.stdout == b"2\n"
  peer.write("let =\n")
  assert invoke(ctx, root, entry, cache.display(), args: ["alpha"])?.stdout == b"1\n"
  let rejected = invoke(ctx, root, entry, "off", args: ["beta"])?
  assert rejected.code == 2
  assert invoke(ctx, root, entry, cache.display(), args: ["beta"])? == rejected
  assert images(cache)? == before
}
