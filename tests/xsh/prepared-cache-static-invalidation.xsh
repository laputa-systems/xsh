# Native full-verification coverage of the static invalidation contracts.
# The Rust originals also inspect the promotion proof envelope; retain them.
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
const SETTINGS = """##! Settings.
## Settings with a default.
export type Settings = {name: Str, level: Int = 1}
## The same content under another name.
export type Same = {name: Str, level: Int = 1}
## No default.
export type Bare = {name: Str, level: Int}
"""
const TUNER = """##! Tuner.
use settings
## Tunes settings.
export pure tune(s: settings.SCHEMA) -> settings.SCHEMA { s }
"""
const CONTRACT = """use settings
use tuner
type C = module { export pure tune(s: settings.SCHEMA) -> settings.SCHEMA }
proc need(m: C) -> Int { 1 }
let n = need(tuner)
let ms: List[C] = [tuner]
print "accepted"
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Sample = {run: Run, receipt: Receipt}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "static-cache-invalidation")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "static-cache-stdout")
  let stderr = test.temp_path(ctx, name: "static-cache-stderr")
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

proc receipted(ctx: TestContext, script: Path, cache: Path) -> Result[Sample] {
  let receipt = test.temp_path(ctx, name: "static-cache-receipt")
  let output = invoke(ctx, script, cache.display(), receipt:)?
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1 and row.policy == "directory"
  Ok({run: output, receipt: row})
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

proc fill(ctx: TestContext, script: Path, cache: Path, expected: Run) -> Result[List[Image]] {
  let cold = receipted(ctx, script, cache)?
  assert cold.run == expected
  assert cold.receipt.entry.lookup == "miss" and cold.receipt.entry.store == "stored"
  let stored = images(cache)?
  assert !stored.is_empty()
  let warm = receipted(ctx, script, cache)?
  assert warm.run == expected
  assert warm.receipt.entry.lookup == "hit" and warm.receipt.entry.store == "none"
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_rechecks_static_module_contracts_after_change_full_verification { |ctx|
  let root = fixture(ctx)?
  fp"{root}/settings.xsh".write(SETTINGS)
  let tuner = fp"{root}/tuner.xsh"
  let entry = fp"{root}/contract.xsh"
  for case in [
    {label: "entry changed", filled_tuner: "Settings", filled_entry: "Same", changed_tuner: "Settings", changed_entry: "Bare"},
    {label: "module changed", filled_tuner: "Bare", filled_entry: "Bare", changed_tuner: "Settings", changed_entry: "Bare"},
  ] {
    let cache = fp"{root}/{case.label}"
    tuner.write(TUNER.replace("SCHEMA", with: case.filled_tuner))
    entry.write(CONTRACT.replace("SCHEMA", with: case.filled_entry))
    let valid = invoke(ctx, entry, "off")?
    let stored = fill(ctx, entry, cache, valid)?
    assert stored |> all ! .name.ends_with(".module.xshprep"), case.label
    tuner.write(TUNER.replace("SCHEMA", with: case.changed_tuner))
    entry.write(CONTRACT.replace("SCHEMA", with: case.changed_entry))
    let expected = invoke(ctx, entry, "off")?
    assert expected.code == 2 and "mismatched export `tune`" in expected.stderr.decode_lossy(), case.label
    let changed = receipted(ctx, entry, cache)?
    assert changed.run == expected, case.label
    assert changed.receipt.entry.lookup == "miss", case.label
  }
}

test test_prepared_cache_rebuilds_same_length_static_edit_full_verification { |ctx|
  let root = fixture(ctx)?
  let entry = fp"{root}/greet.xsh"
  entry.write("use helper\nprint (helper.value())\n")
  let helper = fp"{root}/helper.xsh"
  let cache = fp"{root}/edit"
  let original = invoke(ctx, entry, "off")?
  let before = fill(ctx, entry, cache, original)?
  let metadata = fs.stat(helper)?
  let edit = HELPER.replace("{ 1 }", with: "{ 2 }")
  assert edit.byte_len() == HELPER.byte_len()
  helper.write(edit)
  fs.set_times(helper, mtime_ns: metadata.mtime_ns)
  let after_edit = fs.stat(helper)?
  assert after_edit.size == metadata.size and after_edit.mtime_ns == metadata.mtime_ns, "the edit should keep the length and the timestamp"
  let edited = receipted(ctx, entry, cache)?
  assert edited.run == invoke(ctx, entry, "off")?
  assert edited.run.stdout == b"2\n"
  assert edited.receipt.entry.lookup == "miss" and edited.receipt.entry.store == "stored"
  let after = images(cache)?
  let earlier_names = [image.name for image in before]
  assert after |> any .name not in earlier_names, "the edited closure reused the old prepared program"
  for image in before { assert image in after, image.name }
  let warm = receipted(ctx, entry, cache)?
  assert warm.run.stdout == b"2\n"
  assert warm.receipt.entry.lookup == "hit" and warm.receipt.entry.store == "none"
  helper.write(HELPER)
  let restored = receipted(ctx, entry, cache)?
  assert restored.run.stdout == b"1\n"
  assert restored.receipt.entry.lookup == "hit" and restored.receipt.entry.store == "none"
  assert images(cache)? == after, "restoring the module did not reuse its prepared program"
}
