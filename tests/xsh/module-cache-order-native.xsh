# Additive native ports of three portable prepared-cache CLI contracts from
# tests/runtime/prepared_cache.rs. Rust originals remain pending matched gates.
const TESTED_PLUGIN = """##! Plugin.
use tested_arith
## Doubles.
export pure double(n: Int) -> Int { n * 2 }
test doubles { assert tested_arith.twice(2) == 4 }
"""

const HOST = """type Plugin = module { export pure double(n: Int) -> Int }
let plugin = module.load(p"PLUGIN_SOURCE")?.require(Plugin)?
print plugin.double(21)
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}
type Entry = {lookup: Str, store: Str}
type ModuleCounts = {miss: Int, stored: Int, hit: Int, hit_checked: Int}
type Receipt = {receipt: Str, version: Int, entry: Entry, modules: ModuleCounts}

proc invoke(
  ctx: TestContext,
  script: Path,
  cache: Str,
  args: List[Str] = [],
  receipt: Path? = null,
  oracle = false,
  xsh: Path? = null,
) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "module-cache-order-stdout")
  let stderr = test.temp_path(ctx, name: "module-cache-order-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_MODULE_PATH: script.parent().bytes(),
    XSH_PREPARED_CACHE_RECEIPT: b"",
    XSH_PREPARED_CACHE_ORACLE: if oracle { b"1" } else { b"0" },
  }
  if let path = receipt { settings["XSH_PREPARED_CACHE_RECEIPT"] = path.bytes() }
  let binary = xsh ?? ctx.xsh_bin
  let command = process.command_argv(
    binary,
    [binary, script, @args],
    cwd: script.parent(),
    env: settings,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    timeout: 10s,
  )
  let status = process.run(command)?
  Ok({code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

proc module_images(cache: Path) -> Result[List[Image]] {
  guard cache.exists() else { return Ok([]) }
  let found: List[Image] = collect {
    for child in fs.children(cache, stat: false, ordered: true)? {
      if child.name.ends_with(".module.xshprep") {
        let info = fs.stat(child.path)?
        yield {name: child.name, ino: info.ino, mtime_ns: info.mtime_ns, data: child.path.read_bytes()?}
      }
    }
  }
  Ok(found)
}

proc read_receipt(path: Path) -> Result[Receipt] {
  let lines = path.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache"
  assert row.version == 1
  Ok(row)
}

test test_prepared_cache_reuses_module_images_across_load_orders { |ctx|
  let root = test.temp_dir(ctx, name: "module-cache-load-orders")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/shared.xsh".write("##! Shared.\n## Box.\nexport type Box = {n: Int}\n## Make a box.\nexport pure make(n: Int) -> Box { Box(n: n + 1) }\n")
  fp"{root}/one.xsh".write("##! Plugin.\nuse shared\ntype Extra = {text: Str}\n## Read a value.\nexport pure value(n: Int) -> Int { shared.make(n).n + 1 }\n")
  fp"{root}/two.xsh".write("##! Plugin.\nuse shared\n## Read a value.\nexport pure value(n: Int) -> Int { shared.make(n).n + 2 }\n")
  let loader = fp"{root}/order.xsh"
  loader.write(r"""type Plugin = module { export pure value(n: Int) -> Int }
for name in args {
  let p = module.load(fp"ROOT/{name}.xsh")?.require(Plugin)?
  print f"{name} {p.value(40)}"
}
""".replace("ROOT", with: root.display()))
  let cache = fp"{root}/cache"
  let forward = invoke(ctx, loader, "off", ["one", "two"])?
  let reverse = invoke(ctx, loader, "off", ["two", "one"])?
  assert forward == {code: 0, stdout: b"one 42\ntwo 43\n", stderr: b""}, forward.stderr.decode_lossy()
  assert reverse == {code: 0, stdout: b"two 43\none 42\n", stderr: b""}, reverse.stderr.decode_lossy()
  assert invoke(ctx, loader, cache.display(), ["one", "two"])? == forward
  let stored = module_images(cache)?
  assert stored.len() == 2
  for round in ["first", "second"] {
    assert invoke(ctx, loader, cache.display(), ["two", "one"])? == reverse, round
    assert module_images(cache)? == stored, f"{round}: reversed load order rewrote a module image"
  }
}

test test_prepared_cache_rejects_a_new_type_error_in_an_unexecuted_module_test { |ctx|
  let root = test.temp_dir(ctx, name: "module-cache-unexecuted-test")?.resolve()?
  let xsh = fp"{env.get_or("XSH_TEST_XSH_BIN", ctx.xsh_bin.display())?}"
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/tested_arith.xsh".write("##! Arithmetic.\n## Doubles.\nexport pure twice(n: Int) -> Int { n * 2 }\n")
  let plugin = fp"{root}/tested.xsh"
  plugin.write(TESTED_PLUGIN)
  let host = fp"{root}/test-host.xsh"
  host.write(HOST.replace("PLUGIN_SOURCE", with: plugin.display()))
  let cache = fp"{root}/cache"
  let expected = invoke(ctx, host, "off", xsh:)?
  assert expected == {code: 0, stdout: b"42\n", stderr: b""}, expected.stderr.decode_lossy()
  let cold = test.temp_path(ctx, name: "tested-module-cold-receipt")
  assert invoke(ctx, host, cache.display(), receipt: cold, xsh:)? == expected
  let cold_receipt = read_receipt(cold)?
  assert cold_receipt.modules.miss == 1
  assert cold_receipt.modules.stored == 1
  let warm = test.temp_path(ctx, name: "tested-module-warm-receipt")
  assert invoke(ctx, host, cache.display(), receipt: warm, xsh:)? == expected
  let warm_receipt = read_receipt(warm)?
  assert warm_receipt.modules.hit == 1
  assert warm_receipt.modules.hit_checked == 0
  let stored = module_images(cache)?
  assert stored.len() == 1
  plugin.write(TESTED_PLUGIN.replace("twice(2)", with: "twice(\"bad\")"))
  let rejected = invoke(ctx, host, "off", xsh:)?
  assert rejected.code == 3
  assert "failed to check" in rejected.stderr.decode_lossy(), rejected.stderr.decode_lossy()
  assert invoke(ctx, host, cache.display(), xsh:)? == rejected
  assert module_images(cache)? == stored
}

test test_prepared_cache_binds_dynamic_module_with_a_test_in_its_import { |ctx|
  let root = test.temp_dir(ctx, name: "module-cache-test-in-import")?.resolve()?
  let xsh = fp"{env.get_or("XSH_TEST_XSH_BIN", ctx.xsh_bin.display())?}"
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/tested_helper.xsh".write("##! Helper.\n## Doubles.\nexport pure double(n: Int) -> Int { n * 2 }\ntest doubles { assert double(2) == 4 }\n")
  let plugin = fp"{root}/tested_import.xsh"
  plugin.write("##! Plugin.\nuse tested_helper\n## Delegates.\nexport pure double(n: Int) -> Int { tested_helper.double(n) }\n")
  let host = fp"{root}/import-host.xsh"
  host.write(HOST.replace("PLUGIN_SOURCE", with: plugin.display()))
  let cache = fp"{root}/cache"
  let expected = invoke(ctx, host, "off", xsh:)?
  assert expected == {code: 0, stdout: b"42\n", stderr: b""}, expected.stderr.decode_lossy()
  let cold = test.temp_path(ctx, name: "tested-import-cold-receipt")
  assert invoke(ctx, host, cache.display(), receipt: cold, xsh:)? == expected
  let cold_receipt = read_receipt(cold)?
  assert cold_receipt.modules.miss == 1
  assert cold_receipt.modules.stored == 1
  let warm = test.temp_path(ctx, name: "tested-import-warm-receipt")
  assert invoke(ctx, host, cache.display(), receipt: warm, oracle: true, xsh:)? == expected
  let warm_receipt = read_receipt(warm)?
  assert warm_receipt.modules.hit == 1
  assert warm_receipt.modules.hit_checked == 0
}
