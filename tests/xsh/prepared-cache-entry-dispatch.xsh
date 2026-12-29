# Native public full-verifier entry dispatch and resolution identity tests.
# The Rust original covers the native-test declaration and proof-envelope
# cases which are deliberately retained; all five ordinary dispatch cases
# here run with the actual product XSH.
const SHARED = """##! Shared.
proc inner() -> Result[Int, Error] {
  fail "helper failed"
}
## Value.
export proc value() -> Result[Int, Error] {
  let v = inner()?
  Ok(v)
}
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-entry-dispatch")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, module_path: Str, args: List[Str] = [], receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-entry-dispatch-stdout")
  let stderr = test.temp_path(ctx, name: "cache-entry-dispatch-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_ORACLE: b"",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: bytes.from_text(module_path),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, @args],
    cwd: script.parent(), env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc compare(ctx: TestContext, script: Path, cache: Path, module_path: Str, expected: Run, lookup: Str, store: Str, args: List[Str] = []) {
  let receipt = test.temp_path(ctx, name: "cache-entry-dispatch-receipt")
  let cached = invoke(ctx, script, cache.display(), module_path, args:, receipt:)?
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

proc fill(ctx: TestContext, script: Path, cache: Path, module_path: Str, expected: Run, args: List[Str] = []) -> Result[List[Image]] {
  compare(ctx, script, cache, module_path, expected, "miss", "stored", args:)
  let stored = images(cache)?
  assert !stored.is_empty()
  compare(ctx, script, cache, module_path, expected, "hit", "none", args:)
  assert images(cache)? == stored, "the warm run rebuilt its prepared program"
  Ok(stored)
}

test test_prepared_cache_preserves_ordinary_terminal_main_dispatch_full_verification { |ctx|
  let root = fixture(ctx)?
  for case in [
    {name: "explicit", source: "proc main() [io] { print \"explicit\" }\nmain()\n", expected: b"explicit\n"},
    {name: "literal", source: "proc main(s: Str = \"default\") [io] { print (s) }\nmain(\"explicit\")\n", expected: b"explicit\nword\n"},
    {name: "forward", source: "proc main(...xs: List[Str]) [io] { print xs.join(\",\") }\nmain(@args)\n", expected: b"word\n"},
    {name: "exported", source: "export proc main(...xs: List[Str]) [io] { print xs.join(\",\") }\nprint \"tail\"\n", expected: b"tail\nword\n"},
    {name: "empty-splice", source: "proc main(...xs: List[Str]) [io] { print \"main\" }\nmain(@[])\n", expected: b"main\nmain\n"},
  ] {
    let script = fp"{root}/{case.name}.xsh"
    script.write(case.source)
    let args = ["word"]
    let expected = invoke(ctx, script, "off", root.display(), args:)?
    assert expected.stdout == case.expected, case.name
    let _ = fill(ctx, script, fp"{root}/{case.name}", root.display(), expected, args:)?
  }
}

test test_prepared_cache_keys_include_import_resolution_full_verification { |ctx|
  let root = fixture(ctx)?
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  for dir in [first, second] {
    dir.mkdir()
    fp"{dir}/shared.xsh".write(SHARED)
  }
  let entry_dir = fp"{root}/entry"
  entry_dir.mkdir()
  let entry = fp"{entry_dir}/main.xsh"
  entry.write("use shared\nprint (shared.value()?)\n")
  let cache = fp"{root}/resolution"
  let first_order = f"{first}:{second}"
  let second_order = f"{second}:{first}"
  let first_expected = invoke(ctx, entry, "off", first_order)?
  let second_expected = invoke(ctx, entry, "off", second_order)?
  assert first_expected.code == 3
  assert first_expected.stderr != second_expected.stderr, "the traceback should name the resolved module"
  assert invoke(ctx, entry, cache.display(), first_order)? == first_expected
  let first_stored = images(cache)?
  assert !first_stored.is_empty(), "the first resolution stored no prepared program"
  assert invoke(ctx, entry, cache.display(), second_order)? == second_expected
  assert images(cache)?.len() > first_stored.len(), "a different resolution reused the first prepared program"
  assert invoke(ctx, entry, cache.display(), first_order)? == first_expected
}
