# Native ports of the declared-help projection and shared selected-command
# prepared-cache contracts. Keep the Rust originals until matched gates pass.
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

const PROJECTED_TOOL = """use helper

const DEFAULT_REPO = "/srv/repo"

## Check a repository.
cli main repo check(repo: Str = DEFAULT_REPO, deep_scan: Bool = false) with {
  help: "usage: tool repo check [--repo R] [--deep-scan]",
} {
  print f"check {repo} {deep_scan} {helper.value()}"
}

## Synchronize a repository with its mirrors.
cli main repo sync_all(target: Str, jobs: Int = 2) {
  print f"sync {target} {jobs}"
}

cli main status(...names: List[Str]) {
  print f"status {names.join(",")}"
}
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Entry = {lookup: Str, store: Str, proof: Str}
type Receipt = {receipt: Str, version: Int, policy: Str, entry: Entry}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "selected-cache-cli")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  fp"{root}/declared.xsh".write(PROJECTED_TOOL)
  fp"{root}/selected.xsh".write("# xsh: selected-cli\n" + PROJECTED_TOOL)
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, args: List[Str], receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "selected-cache-stdout")
  let stderr = test.temp_path(ctx, name: "selected-cache-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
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

pure tags(rows: List[Image]) -> List[Str] {
  [row.name[65..row.name.byte_len() - 8] for row in rows] |> sort |> collect()
}

proc check_run(
  ctx: TestContext, label: Str, script: Path, args: List[Str], cache: Path, lookup: Str, store: Str, code = 0,
) {
  let receipt = test.temp_path(ctx, name: "selected-cache-receipt")
  let cached = invoke(ctx, script, cache.display(), args, receipt:)?
  let fresh = invoke(ctx, script, "off", args)?
  assert fresh.code == code, f"{label}: {fresh.stderr.decode_lossy()}"
  assert cached == fresh, f"{label}: {cached.stderr.decode_lossy()}"
  let lines = receipt.read_lines()?
  assert lines.len() == 1, label
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  assert row.policy == "directory"
  assert row.entry.lookup == lookup and row.entry.store == store, label
  Ok(())
}

test test_prepared_cache_projects_declared_help_and_selected_commands_away_from_unused_imports { |ctx|
  let root = fixture(ctx)?
  let helper = fp"{root}/helper.xsh"
  let declared = fp"{root}/declared.xsh"
  let selected = fp"{root}/selected.xsh"
  let cache = fp"{root}/declared-help"
  check_run(ctx, "declared help cold", declared, ["repo", "check", "--help"], cache, "miss", "stored")
  assert tags(images(cache)?) == ["cli", "command-none", "manifest"]
  check_run(ctx, "declared help warm", declared, ["repo", "check", "--help"], cache, "hit", "none")
  check_run(ctx, "complete run cold", declared, ["status", "a"], cache, "miss", "stored")
  helper.write("let =\n")
  check_run(ctx, "declared help without the import", declared, ["repo", "check", "--help"], cache, "hit", "none")
  check_run(ctx, "complete run needs the import", declared, ["status", "a"], cache, "miss", "store_declined", code: 2)
  helper.write(HELPER)
  check_run(ctx, "complete run restored", declared, ["status", "a"], cache, "hit", "none")

  let selected_cache = fp"{root}/selected-closure"
  check_run(ctx, "alpha cold", selected, ["repo", "check"], selected_cache, "miss", "stored")
  check_run(ctx, "beta cold", selected, ["status", "a"], selected_cache, "miss", "stored")
  let primed = images(selected_cache)?
  assert [tag for tag in tags(primed) if tag == "manifest"].len() == 3
  helper.write("let =\n")
  check_run(ctx, "command without the import", selected, ["status", "a"], selected_cache, "hit", "none")
  check_run(ctx, "command with the import", selected, ["repo", "check"], selected_cache, "miss", "store_declined", code: 2)
  check_run(ctx, "new command without the import", selected, ["repo", "sync-all", "m"], selected_cache, "miss", "stored")
  let prior_names = [row.name for row in primed]
  let added = [row for row in images(selected_cache)? if row.name not in prior_names]
  assert tags(added) == ["cli", "command-1", "command-1", "manifest"], "only the new command should be added"
  helper.write(HELPER)
  check_run(ctx, "command with the import restored", selected, ["repo", "check"], selected_cache, "hit", "none")
}

proc checked_images(
  ctx: TestContext, label: Str, script: Path, args: List[Str], cache: Path, lookup: Str, store: Str,
) -> Result[List[Image]] {
  check_run(ctx, label, script, args, cache, lookup, store)
  images(cache)
}

proc assert_kept(label: Str, earlier: List[Image], later: List[Image]) {
  for image in earlier {
    if ! image.name.ends_with(".cli.xshprep") {
      assert image in later, f"{label}: rewrote {image.name}"
    }
  }
}

test test_prepared_cache_shares_one_directory_between_selected_commands { |ctx|
  let root = fixture(ctx)?
  let selected = fp"{root}/selected.xsh"
  let cache = fp"{root}/shared"
  let first = checked_images(ctx, "status", selected, ["status", "z"], cache, "miss", "stored")?
  assert tags(first) == ["cli", "cli", "command-2", "command-2", "manifest", "manifest"]
  let second = checked_images(ctx, "sync", selected, ["repo", "sync-all", "m"], cache, "miss", "stored")?
  assert tags(second) == ["cli", "cli", "cli", "command-1", "command-1", "command-2", "command-2", "manifest", "manifest", "manifest"]
  assert_kept("a second command", first, second)
  assert checked_images(ctx, "status again", selected, ["status", "z"], cache, "hit", "none")? == second, "a hit changed the shared directory"

  let third = checked_images(ctx, "check", selected, ["repo", "check"], cache, "miss", "stored")?
  assert [tag for tag in tags(third) if tag == "manifest"].len() == 4
  assert [tag for tag in tags(third) if tag == "command-0"].len() == 2
  assert_kept("a command with its own closure", second, third)
  assert checked_images(ctx, "sync again", selected, ["repo", "sync-all", "m"], cache, "hit", "none")? == third
  assert checked_images(ctx, "check again", selected, ["repo", "check"], cache, "hit", "none")? == third
  let help = checked_images(ctx, "help", selected, ["--help"], cache, "miss", "stored")?
  assert_kept("root help", third, help)
  assert checked_images(ctx, "help again", selected, ["--help"], cache, "hit", "none")? == help
}
