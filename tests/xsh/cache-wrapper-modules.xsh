type CacheEntryReceipt = {lookup: Str, store: Str}
type CacheModuleReceipt = {disabled: Int, hit: Int, hit_checked: Int, miss: Int, rejected: Int, stored: Int}
type CachePhaseCount = {count: Int}
type CachePhaseReceipt = {full: CachePhaseCount}
type WrapperCacheReceipt = {entry: CacheEntryReceipt, modules: CacheModuleReceipt, phases: CachePhaseReceipt}

test test_cache_wrapper_static_and_dynamic_modules_across_cache_policies { |ctx|
  let root = test.temp_dir(ctx, name: "cache-wrapper-modules")?
  let inferred = fp"{root}/cache_helpers.xsh"
  let explicit = fp"{root}/explicit.xsh"
  let plugin = """##! Cached callback helpers.
## Invokes a callback with an integer and caches its result.
export proc k(f) -> Int { utils.cache(f, [1]).require(Int)? }
"""
  inferred.write(plugin)
  explicit.write(plugin.replace("k(f)", with: "k(f: Any)"))
  let static_script = fp"{root}/static.xsh"
  static_script.write("""use cache_helpers
pure bump(value: Int) -> Int { value + 1 }
let out = cache_helpers.k(bump)
print $out
""")
  let dynamic_script = fp"{root}/dynamic.xsh"
  dynamic_script.write("""type CacheWrapper = module { export proc k(f: Any) -> Int }
let loaded = module.load(Path(args[0]))?.require(CacheWrapper)?
pure bump(value: Int) -> Int { value + 1 }
let out = loaded.k(bump)
print $out
""")
  for fixture in [
    {name: "static", script: static_script, plugin: inferred},
    {name: "inferred", script: dynamic_script, plugin: inferred},
    {name: "explicit", script: dynamic_script, plugin: explicit},
  ] {
    let cache = fp"{root}/cache-{fixture.name}"
    assert !cache.exists()?
    for phase in ["off", "cold", "warm"] {
      let policy = if phase == "off" { "off" } else { cache.display() }
      let receipt_path = fp"{root}/{fixture.name}-{phase}.jsonl"
      let result = run.capture --text XSH_MODULE_PATH=$root XSH_PREPARED_CACHE=$policy XSH_PREPARED_CACHE_VERIFY=full XSH_PREPARED_CACHE_RECEIPT=$receipt_path ${ctx.xsh_bin} ${fixture.script} ${fixture.plugin}
      assert result.status.exited_with(0), result.stderr
      assert result.stdout == "2\n", result.stdout
      assert result.stderr == "", result.stderr
      let lines = receipt_path.read_lines()?
      assert lines.len() == 1
      let receipt = json.decode(lines[0])?.require(WrapperCacheReceipt)?
      let lookup = if phase == "off" { "disabled" } else if phase == "cold" { "miss" } else { "hit" }
      assert receipt.entry.lookup == lookup, lines[0]
      assert receipt.entry.store == (if phase == "cold" { "stored" } else { "none" }), lines[0]
      assert receipt.modules.rejected == 0, lines[0]
      if phase == "warm" { assert receipt.phases.full.count >= 1, lines[0] }
      if fixture.name == "static" {
        assert receipt.modules.disabled + receipt.modules.miss + receipt.modules.hit + receipt.modules.hit_checked == 0, lines[0]
      } else if phase == "off" {
        assert receipt.modules.disabled == 1, lines[0]
      } else if phase == "cold" {
        assert receipt.modules.miss == 1 and receipt.modules.stored == 1, lines[0]
      } else if fixture.name == "explicit" {
        assert receipt.modules.hit == 1 and receipt.modules.hit_checked == 0, lines[0]
      } else {
        # A generalized export may need its checked interface rebuilt, but it
        # must reuse the module image and run identically.
        assert receipt.modules.hit + receipt.modules.hit_checked == 1, lines[0]
        assert receipt.modules.miss == 0, lines[0]
      }
    }
  }
}

test test_cache_wrapper_static_import_refuses_uninstantiated_callback { |ctx|
  let root = test.temp_dir(ctx, name: "cache-wrapper-static-rejection")?
  fp"{root}/cache_helpers.xsh".write("""##! Cached callback helpers.
## Invokes a callback with an integer and caches its result.
export proc k(f) -> Int { utils.cache(f, [1]).require(Int)? }
""")
  test.expect(ctx, """use cache_helpers
pure render(value) { value }
let out = cache_helpers.k(render)
print $out
""", status: 2, stdout: [], stderr: ["check.callable-mismatch", "utils.cache", "cache_helpers.k(render)"],
    env: {XSH_MODULE_PATH: root, XSH_PREPARED_CACHE: "off"})?
}
