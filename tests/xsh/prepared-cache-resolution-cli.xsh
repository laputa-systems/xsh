# Additive native ports of prepared-cache search-context and negative-candidate
# CLI contracts. The Rust originals remain pending matched platform receipts.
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

type Entry = {lookup: Str, store: Str, proof: Str}

type Receipt = {receipt: Str, version: Int, entry: Entry}

type Sample = {run: Run, lookup: Str, store: Str}

type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "prepared-cache-resolution")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cwd: Path, roots: Str, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-resolution-stdout")
  let stderr = test.temp_path(ctx, name: "cache-resolution-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: bytes.from_text(roots),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, script],
    cwd:,
    env: settings,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc receipted(ctx: TestContext, script: Path, cwd: Path, roots: Str, cache: Str) -> Result[Sample] {
  let receipt = test.temp_path(ctx, name: "cache-resolution-receipt")
  let output = invoke(ctx, script, cwd, roots, cache, receipt:)?
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  Ok({run: output, lookup: row.entry.lookup, store: row.entry.store})
}

proc images(cache: Path) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if ! child.name.ends_with(".xshexe") {
        assert child.name.ends_with(".xshprep"), child.name
        let info = fs.stat(child.path)?
        yield {name: child.name, ino: info.ino, mtime_ns: info.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

test test_prepared_cache_reuses_an_absolute_entry_from_another_working_directory { |ctx|
  let root = fixture(ctx)?
  let library = fp"{root}/library"
  let first = fp"{root}/work-a"
  let second = fp"{root}/work-b"
  for directory in [library, first, second] {
    directory.mkdir()
    fp"{directory}/near".mkdir()
  }

  fp"{library}/shared.xsh".write(HELPER)
  fp"{first}/near/local.xsh".write(HELPER)
  fp"{second}/near/local.xsh".write(HELPER.replace("{ 1 }", with: "{ 2 }"))
  let absolute = fp"{root}/absolute.xsh"
  absolute.write("use shared\nprint (shared.value())\n")
  let relative = fp"{root}/relative.xsh"
  relative.write("use local\nprint (local.value())\n")
  let cache = fp"{root}/working-directory"

  let roots = library.display()
  let expected = (receipted(ctx, absolute, first, roots, "off")?).run
  assert expected.code == 0 and expected.stdout == b"1\n"
  let cold = receipted(ctx, absolute, first, roots, cache.display())?
  assert cold.run == expected, "absolute cold"
  assert cold.lookup == "miss" and cold.store == "stored"
  let stored = images(cache)?
  let moved = receipted(ctx, absolute, second, roots, cache.display())?
  assert moved.run == expected, "absolute from another directory"
  assert moved.lookup == "hit" and moved.store == "none"
  assert images(cache)? == stored, "a hit from another directory changed the cache"

  for {cwd, stdout} in [{cwd: first, stdout: b"1\n"}, {cwd: second, stdout: b"2\n"}] {
    let fresh = (receipted(ctx, relative, cwd, "near", "off")?).run
    assert fresh.code == 0 and fresh.stdout == stdout, cwd.display()
    let initial = receipted(ctx, relative, cwd, "near", cache.display())?
    assert initial.run == fresh, cwd.display()
    assert initial.lookup == "miss" and initial.store == "stored", cwd.display()
    let warm = receipted(ctx, relative, cwd, "near", cache.display())?
    assert warm.run == fresh, cwd.display()
    assert warm.lookup == "hit" and warm.store == "none", cwd.display()
  }
}

proc compare_nested(ctx: TestContext, script: Path, root: Path, cache: Path, stdout: Bytes) {
  let fresh = invoke(ctx, script, root, root.display(), "off")?
  assert fresh.code == 0 and fresh.stdout == stdout, fresh.stderr.decode_lossy()
  assert invoke(ctx, script, root, root.display(), cache.display())? == fresh, "nested import"
}

test test_prepared_cache_validates_nested_candidates_and_skips_dangling_links { |ctx|
  let root = fixture(ctx)?
  let nested = fp"{root}/nested"
  nested.mkdir()
  fp"{nested}/child.xsh".write("##! Child.\nuse helper\n## Value.\nexport pure value() -> Int { helper.value() }\n")
  let script = fp"{root}/nested-entry.xsh"
  script.write("use nested.child\nprint (child.value())\n")
  let cache = fp"{root}/nested-cache"
  compare_nested(ctx, script, root, cache, b"1\n")
  let before = images(cache)?
  assert ! [image for image in before if image.name.ends_with(".whole.xshprep")].is_empty()
  let preferred = fp"{nested}/helper.xsh"
  preferred.symlink(to: p"absent.xsh")
  compare_nested(ctx, script, root, cache, b"1\n")
  assert images(cache)? == before, "a dangling candidate shadowed the winner"
  preferred.remove()
  preferred.mkdir()
  let rejected = invoke(ctx, script, root, root.display(), "off")?
  assert rejected.code == 2
  assert invoke(ctx, script, root, root.display(), cache.display())? == rejected, "directory replacing a negative candidate"
  assert images(cache)? == before
  preferred.remove_dir()
  preferred.write(HELPER.replace("{ 1 }", with: "{ 3 }"))
  compare_nested(ctx, script, root, cache, b"3\n")
  let after = images(cache)?
  assert [image.name for image in after] != [image.name for image in before]
  compare_nested(ctx, script, root, cache, b"3\n")
  assert images(cache)? == after
}
