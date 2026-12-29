# Native counterparts of the manifest-resolution and nearer-candidate
# cache contracts, with the Rust originals retained for matched gates.
const SHARED = """##! Helper.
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
const MAIN = "use shared\nprint (shared.value())\n"
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str, proof: Str}
type Receipt = {receipt: Str, version: Int, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-manifest-resolution")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cwd: Path, roots: Str, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "manifest-stdout")
  let stderr = test.temp_path(ctx, name: "manifest-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_MODULE_PATH: bytes.from_text(roots),
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script],
    cwd:, env: settings, stdin: p"/dev/null", stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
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

# Match the Rust fixture's actual open attempt; do not infer permission
# denial from mode bits or manufacture a skip on a privileged host.
proc unreadable(path: Path) -> Result[Bool] {
  if let Ok(fd) = unix.open_fd(path) {
    unix.close_fd(fd)
    Ok(false)
  } else {
    Ok(true)
  }
}

proc manifest_case(
  ctx: TestContext, label: Str, script: Path, cwd: Path, roots: Str, cache: Path, want: Bytes?, store: Bool,
) {
  let start = images(cache)?
  let fresh = invoke(ctx, script, cwd, roots, "off")?
  if let stdout = want {
    assert fresh.code == 0 and fresh.stdout == stdout, label
  } else {
    assert fresh.code == 2 and ! fresh.stderr.is_empty(), label
  }
  assert invoke(ctx, script, cwd, roots, cache.display())? == fresh, label
  let after = images(cache)?
  let published = after != start
  assert published == store, f"{label}: unexpected cache publication"
  if store {
    assert ! [image for image in after if image.name.ends_with(".manifest.xshprep")].is_empty(), label
  }
  assert invoke(ctx, script, cwd, roots, cache.display())? == fresh, label
  assert images(cache)? == after, f"{label}: repeat changed the cache"
}

test test_prepared_cache_validates_manifest_resolution_before_reuse { |ctx|
  let root = fixture(ctx)?
  let entry_dir = fp"{root}/bin"
  let first = fp"{root}/work-a"
  let second = fp"{root}/work-b"
  let far = fp"{root}/far"
  for dir in [entry_dir, first, second, far] { dir.mkdir() }
  let script = fp"{entry_dir}/main.xsh"
  script.write(MAIN)
  fp"{far}/shared.xsh".write(SHARED)
  for dir in [first, second] { fp"{dir}/lib".symlink(to: far) }
  let cache = fp"{root}/manifest"
  let good = b"1\n"
  manifest_case(ctx, "original", script, first, "lib:missing", cache, good, true)
  manifest_case(ctx, "order with same winner", script, first, "missing:lib", cache, good, true)
  manifest_case(ctx, "different cwd with same winner", script, second, "lib:missing", cache, good, true)
  let config = fp"{entry_dir}/xsht-config.ini"
  config.write("module_path = extra\n")
  manifest_case(ctx, "nearer project config", script, first, "lib:missing", cache, good, true)
  manifest_case(ctx, "secondary path with project config", script, first, "lib:absent", cache, good, true)
  config.remove()
  manifest_case(ctx, "project config removed", script, first, "lib:absent", cache, good, true)
  manifest_case(ctx, "restore earlier project roots", script, first, "lib:missing", cache, good, false)
  let near = fp"{entry_dir}/shared.xsh"
  near.write(SHARED.replace("{ 1 }", with: "{ 2 }"))
  manifest_case(ctx, "new preferred source", script, first, "lib:missing", cache, b"2\n", true)
  near.chmod(0o000)
  if unreadable(near) {
    manifest_case(ctx, "unreadable preferred source", script, first, "lib:missing", cache, null, false)
    print "manifest: actual unreadable preferred source exercised"
  } else {
    print "manifest: mode-zero file remains readable on this host"
  }
  near.chmod(0o600)
  near.write("let =")
  manifest_case(ctx, "unparseable preferred source", script, first, "lib:missing", cache, null, false)
  near.write(SHARED.replace("{ 1 }", with: "{ false }"))
  manifest_case(ctx, "ill-typed preferred source", script, first, "lib:missing", cache, null, false)
  near.remove()
  manifest_case(ctx, "preferred source removed", script, first, "lib:missing", cache, good, true)
  let other = fp"{root}/other"
  other.mkdir()
  fp"{other}/shared.xsh".write(SHARED)
  fp"{first}/lib".remove()
  fp"{first}/lib".symlink(to: other)
  manifest_case(ctx, "symlink to identical source bytes", script, first, "lib:missing", cache, good, true)
  let renamed = fp"{root}/renamed"
  entry_dir.rename(to: renamed)
  manifest_case(ctx, "renamed entry directory", fp"{renamed}/main.xsh", first, "lib:missing", cache, good, true)
}

proc candidate_case(
  ctx: TestContext, label: Str, script: Path, far: Path, cache: Path, want: Bytes?, lookup: Str, store: Str,
) -> Result[List[Image]] {
  let fresh = invoke(ctx, script, script.parent(), far.display(), "off")?
  if let stdout = want {
    assert fresh.code == 0 and fresh.stdout == stdout, label
  } else {
    assert fresh.code == 2 and fresh.stdout.is_empty() and ! fresh.stderr.is_empty(), label
  }
  let receipt = test.temp_path(ctx, name: "candidate-receipt")
  let cached = invoke(ctx, script, script.parent(), far.display(), cache.display(), receipt:)?
  assert cached == fresh, label
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  assert row.entry.lookup == lookup and row.entry.store == store, label
  images(cache)
}

test test_prepared_cache_follows_a_nearer_import_candidate_through_unreadable_and_removed_states { |ctx|
  let root = fixture(ctx)?
  let entry_dir = fp"{root}/bin"
  let far = fp"{root}/far"
  entry_dir.mkdir()
  far.mkdir()
  let script = fp"{entry_dir}/main.xsh"
  script.write(MAIN)
  fp"{far}/shared.xsh".write(SHARED)
  let near = fp"{entry_dir}/shared.xsh"
  let cache = fp"{root}/candidates"
  let _ = candidate_case(ctx, "far winner", script, far, cache, b"1\n", "miss", "stored")?
  let far_only = candidate_case(ctx, "far winner warm", script, far, cache, b"1\n", "hit", "none")?
  near.write(SHARED.replace("{ 1 }", with: "{ 2 }"), mode: 0o000)
  let denied = unreadable(near)?
  if denied {
    assert candidate_case(ctx, "unreadable nearer candidate over a warm far winner", script, far, cache, null, "miss", "store_declined")? == far_only
    print "candidate: actual unreadable nearer source over warm far winner exercised"
  } else {
    print "candidate: mode-zero file remains readable on this host"
  }
  near.chmod(0o600)
  let _ = candidate_case(ctx, "nearer candidate", script, far, cache, b"2\n", "miss", "stored")?
  let near_stored = candidate_case(ctx, "nearer candidate warm", script, far, cache, b"2\n", "hit", "none")?
  if denied {
    near.chmod(0o000)
    assert candidate_case(ctx, "unreadable nearer candidate over a warm nearer winner", script, far, cache, null, "miss", "store_declined")? == near_stored
    print "candidate: actual unreadable nearer source over warm nearer winner exercised"
    near.chmod(0o600)
  }
  near.remove()
  let restored = candidate_case(ctx, "nearer candidate removed", script, far, cache, b"1\n", "miss", "stored")?
  for image in far_only {
    if image.name.ends_with(".whole.xshprep") {
      let matches = [current for current in restored if current.name == image.name]
      assert matches.len() == 1 and matches[0].data == image.data, f"the far winner's program was not rebuilt identically: {image.name}"
    }
  }
  let _ = candidate_case(ctx, "nearer candidate removed warm", script, far, cache, b"1\n", "hit", "none")?
}
