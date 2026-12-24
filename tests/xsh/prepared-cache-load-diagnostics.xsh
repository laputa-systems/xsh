# Native public diagnostics coverage for cached module loading and imported
# runtime errors. Keep the Rust originals (including proof-envelope checks).
const PLUGIN = """##! Plugin.
## Value.
export pure value() -> Int { 7 }
"""
const CAUGHT = """match module.load(p"PLUGIN_PATH") {
  Ok(_) => print "loaded"
  Err(e) => print f"caught {e.message}"
}
print "after"
"""
const RAISED = """proc open_plugin() {
  let _ = module.load(p"PLUGIN_PATH")?
}
open_plugin()
"""
const QUOTIENT = """##! Helper.
## Quotient.
export pure quotient(n: Int) -> Int {
  42 / n
}
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-diagnostics")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-diagnostic-stdout")
  let stderr = test.temp_path(ctx, name: "cache-diagnostic-stderr")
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
  let receipt = test.temp_path(ctx, name: "cache-diagnostic-receipt")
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

test test_prepared_cache_reports_module_failures_at_the_load_site_full_verification { |ctx|
  let root = fixture(ctx)?
  let plugin = fp"{root}/checked.xsh"
  plugin.write(PLUGIN)
  let caught = fp"{root}/caught.xsh"
  caught.write(CAUGHT.replace("PLUGIN_PATH", with: plugin.display()))
  let raised = fp"{root}/raised.xsh"
  raised.write(RAISED.replace("PLUGIN_PATH", with: plugin.display()))
  let cache = fp"{root}/load-errors"
  let valid = invoke(ctx, caught, "off")?
  let _ = fill(ctx, caught, cache, valid)?
  for case in [
    {label: "syntax", source: "##! P.\nexport let value = [\n", diagnostic: "failed to parse", initialized: false},
    {label: "type", source: "##! P.\n## Value.\nexport let value: Int = \"bad\"\n", diagnostic: "failed to check", initialized: false},
    {label: "missing import", source: "##! P.\nuse absent\n## Value.\nexport let value = absent.x\n", diagnostic: "absent", initialized: false},
    {label: "initializer", source: "##! P.\nlet zero = 0\n## Value.\nexport let value = 1 / zero\n", diagnostic: "division by zero", initialized: true},
  ] {
    let before = images(cache, modules_only: true)?
    plugin.write(case.source)
    let expected_caught = invoke(ctx, caught, "off")?
    assert expected_caught.code == 0, case.label
    let stdout = expected_caught.stdout.decode_lossy()
    assert stdout.starts_with("caught ") and case.diagnostic in stdout and stdout.ends_with("\nafter\n"), case.label
    for script in [caught, raised] {
      let expected = invoke(ctx, script, "off")?
      if script == raised {
        let stderr = expected.stderr.decode_lossy()
        assert expected.code == 3 and case.diagnostic in stderr and "raised.xsh:" in stderr, case.label
      }
      assert invoke(ctx, script, cache.display())? == expected, case.label
      let stored = images(cache, modules_only: true)?
      assert invoke(ctx, script, cache.display())? == expected, case.label
      assert images(cache, modules_only: true)? == stored, f"{case.label}: the warm run rewrote an image"
    }
    let published = images(cache, modules_only: true)? != before
    assert published == case.initialized, f"{case.label}: unexpected module publication"
  }
}

test test_prepared_cache_renders_imported_source_excerpt_and_traceback_full_verification { |ctx|
  let root = fixture(ctx)?
  fp"{root}/helper.xsh".write(QUOTIENT)
  let entry = fp"{root}/main.xsh"
  entry.write("use helper\nprint (helper.quotient(0))\n")
  let fresh = invoke(ctx, entry, "off")?
  assert fresh.code == 3
  let stderr = fresh.stderr as Str
  assert "42 / n\n    ^^^^^^" in stderr, stderr
  assert "helper.xsh:4:3-4:9" in stderr, stderr
  let files = fill(ctx, entry, fp"{root}/excerpt", fresh)?
  assert files |> any .name.ends_with(".manifest.xshprep")
}
