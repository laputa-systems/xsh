# Native public full-verifier coverage of static import and entry symlink
# identity. Keep Rust originals, including copied-cache proof-envelope checks.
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
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-static-symlink")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-static-symlink-stdout")
  let stderr = test.temp_path(ctx, name: "cache-static-symlink-stderr")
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
  let receipt = test.temp_path(ctx, name: "cache-static-symlink-receipt")
  let cached = invoke(ctx, script, cache.display(), receipt:)?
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

proc fill(ctx: TestContext, script: Path, cache: Path, expected: Run) -> Result[List[Image]] {
  compare(ctx, script, cache, expected, "miss", "stored")
  let stored = images(cache)?
  assert !stored.is_empty()
  compare(ctx, script, cache, expected, "hit", "none")
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_rechecks_every_path_to_a_shared_module_full_verification { |ctx|
  let root = fixture(ctx)?
  let shared = fp"{root}/helper.xsh"
  let right = fp"{root}/right.xsh"
  fp"{root}/left.xsh".symlink(to: shared)
  right.symlink(to: shared)
  let entry = fp"{root}/main.xsh"
  entry.write("use left\nuse right\nprint (left.value()) (right.value())\n")
  let cache = fp"{root}/alias"
  let initial = fill(ctx, entry, cache, invoke(ctx, entry, "off")?)?
  let independent = fp"{root}/independent.xsh"
  independent.write(HELPER.replace("{ 1 }", with: "{ 3 }"))
  right.remove()
  right.symlink(to: independent)
  let expected = invoke(ctx, entry, "off")?
  assert expected.stdout == b"1 3\n"
  let after = fill(ctx, entry, cache, expected)?
  assert after != initial
}

test test_prepared_cache_tracks_entry_bytes_and_direct_symlink_target_full_verification { |ctx|
  let root = fixture(ctx)?
  let a = fp"{root}/a"
  let b = fp"{root}/b"
  let operand = fp"{root}/entry.xsh"
  let cache = fp"{root}/entry-identity"
  let source = "use helper\nprint (1 + helper.value())\n"
  for case in [{dir: a, helper: HELPER}, {dir: b, helper: HELPER.replace("{ 1 }", with: "{ 3 }")}] {
    case.dir.mkdir()
    fp"{case.dir}/main.xsh".write(source)
    fp"{case.dir}/helper.xsh".write(case.helper)
  }
  let target = fp"{a}/main.xsh"
  operand.symlink(to: target)
  let initial = fill(ctx, operand, cache, invoke(ctx, operand, "off")?)?
  let original_time = fs.stat(target)?.mtime_ns
  # Edit the file the entry symlink names, keeping the link itself unchanged.
  target.write(source.replace("1 +", with: "2 +"))
  fs.set_times(target, mtime_ns: original_time)
  assert fs.stat(target)?.mtime_ns == original_time
  let expected = invoke(ctx, operand, "off")?
  assert expected.stdout == b"3\n"
  let edited = fill(ctx, operand, cache, expected)?
  assert [image.name for image in edited] != [image.name for image in initial]
  target.write(source)
  assert invoke(ctx, operand, cache.display())?.stdout == b"2\n"
  assert images(cache)? == edited
  operand.remove()
  operand.symlink(to: fp"{b}/main.xsh")
  let repointed_expected = invoke(ctx, operand, "off")?
  assert repointed_expected.stdout == b"4\n"
  let repointed = fill(ctx, operand, cache, repointed_expected)?
  assert [image.name for image in repointed] != [image.name for image in edited]
}
