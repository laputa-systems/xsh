# Native additive port of the dynamic alias revalidation contract. Retain
# the Rust original until matched native platform qualification.
const SHARED = """##! Shared.
## Value.
export pure value() -> Int { 1 }
"""
const PEER = """##! Peer.
use DEPENDENCY
## Value.
export pure value() -> Int { DEPENDENCY.value() }
"""
const PLUGIN = """##! Plugin.
IMPORTS
## Value.
export pure value() -> Int { CALLS }
"""
const LOADER = """type Plugin = module { export pure value() -> Int }
let plugin = module.load(p"ROOT/plugin.xsh")?.require(Plugin)?
print plugin.value()
"""
type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Counts = {miss: Int, hit: Int}
type Receipt = {receipt: Str, version: Int, modules: Counts}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "alias-revalidation-stdout")
  let stderr = test.temp_path(ctx, name: "alias-revalidation-stderr")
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

proc compare(ctx: TestContext, loader: Path, cache: Path, label: Str, expected: Bytes, miss: Bool) {
  let uncached = invoke(ctx, loader, "off")?
  let receipt = test.temp_path(ctx, name: "alias-revalidation-receipt")
  let cached = invoke(ctx, loader, cache.display(), receipt:)?
  assert cached == uncached, label
  assert cached.code == 0 and cached.stdout == expected, f"{label}: {cached.stderr.decode_lossy()}"
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  if miss {
    assert row.modules.miss == 1, label
  } else {
    assert row.modules.hit == 1, label
  }
}

test test_prepared_cache_rechecks_dynamic_aliases_after_same_length_edits_and_retargeting { |ctx|
  let root = test.temp_dir(ctx, name: "cache-alias-revalidation")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  let shared = fp"{root}/shared.xsh"
  shared.write(SHARED)
  let alias = fp"{root}/other.xsh"
  alias.symlink(to: shared)
  var imports = []
  var calls = []
  for index in range(0, 8) {
    let name = f"m{index}"
    let dependency = if index == 7 { "other" } else { "shared" }
    fp"{root}/{name}.xsh".write(PEER.replace("DEPENDENCY", with: dependency))
    imports += [f"use {name}"]
    calls += [f"{name}.value()"]
  }
  fp"{root}/plugin.xsh".write(PLUGIN.replace("IMPORTS", with: imports.join("\n")).replace("CALLS", with: calls.join(" + ")))
  let loader = fp"{root}/loader.xsh"
  loader.write(LOADER.replace("ROOT", with: root.display()))
  let cache = fp"{root}/dynamic-aliases"
  compare(ctx, loader, cache, "cold", b"8\n", true)
  compare(ctx, loader, cache, "warm", b"8\n", false)

  let before = fs.stat(shared)?
  shared.write(SHARED.replace("{ 1 }", with: "{ 2 }"))
  fs.set_times(shared, mtime_ns: before.mtime_ns)
  let edited = fs.stat(shared)?
  assert edited.size == before.size and edited.mtime_ns == before.mtime_ns, "the edit should preserve length and mtime"
  compare(ctx, loader, cache, "same-length edit", b"16\n", true)
  compare(ctx, loader, cache, "edited warm", b"16\n", false)

  let independent = fp"{root}/independent.xsh"
  independent.write(SHARED.replace("{ 1 }", with: "{ 3 }"))
  alias.remove()
  alias.symlink(to: independent)
  compare(ctx, loader, cache, "retargeted alias", b"17\n", true)
  compare(ctx, loader, cache, "retargeted warm", b"17\n", false)
}
