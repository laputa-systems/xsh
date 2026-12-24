# Native ports of the existing unit-linkage receipt contracts. Keep the
# Rust originals until matched cross-platform gates qualify both forms.
const ARITH = """##! Shared arithmetic.

## Scales a value.
export pure scale(x: Int) -> Int { x * FACTOR }
"""
const ARITH_PLUGIN = """##! Plugin.
use arith

## Value.
export pure value(x: Int) -> Int { arith.scale(x) + 1 }
"""
const SETTINGS = """##! Common.

## Settings with a default.
export type Settings = {name: Str, level: Int = 1}

## Reads settings.
export pure reading(x: Str) { Settings(name: x) }
"""
const SETTINGS_PLUGIN = """##! Plugin.
use common

## Returns the settings level.
export pure value(x: Str) -> Int { common.reading(x).level }
"""
const TAGS = """##! Common nominal values.

## A value with an optional payload.
export enum Column { Empty, Item(Int) }

## Return the payload or zero.
export pure total(col: Column) -> Int {
  match col {
    Empty => 0
    Item(value) => value
  }
}
"""
const TAG_PLUGIN = """##! Plugin.
use common as ALIAS

## Construct both variants and pass them to the same shared unit.
export pure value(x: Int) -> Int {
  ALIAS.total(ALIAS.Item(x + OFFSET)) + ALIAS.total(ALIAS.Empty)
}
"""
const ESCAPED = """##! Plugin.
use common as other

type Tools = module { export pure total(col: other.Column) -> Int }

pure via_tools(tools: Tools, col: other.Column) -> Int { tools.total(col) }

## Pass the whole namespace as a constructor operand's argument.
export pure value(x: Int) -> Int {
  other.total(other.Item(via_tools(other, other.Item(x)))) + other.total(other.Empty)
}
"""
const SHORTHAND = """##! Plugin.
use common as other

## A list shorthand operand still names the namespace itself as a value.
export pure value(x: Int) -> Int {
  other.total(other.Item([{other}].len() + x - 1)) + other.total(other.Empty)
}
"""
const LOADER = """type Plugin = module {
  export pure value(x: TYPE) -> Int
}
for name in NAMES {
  let plugin = module.load(fp"ROOT/{name}.xsh")?.require(Plugin)?
  print (plugin.value(VALUE))
}
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}

type Modules = {
  disabled: Int = 0,
  hit: Int = 0,
  hit_checked: Int = 0,
  miss: Int = 0,
  rejected: Int = 0,
  none: Int = 0,
  stored: Int = 0,
  store_failed: Int = 0,
  store_declined: Int = 0,
}

type Units = {
  shared: Int = 0,
  hit: Int = 0,
  built: Int = 0,
  none: Int = 0,
  stored: Int = 0,
  store_failed: Int = 0,
  store_declined: Int = 0,
}

type Row = {pid: Int, phases: Map[Any]}

type Sample = {run: Run, line: Str}

type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "unit-cache-native")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  Ok(root)
}

proc loader(root: Path, ty: Str, value: Str, names: Str) -> Result[Path] {
  let file = fp"{root}/loader.xsh"
  file.write(
    LOADER.replace("TYPE", with: ty)
      .replace("VALUE", with: value)
      .replace("NAMES", with: names)
      .replace("ROOT", with: root.display()),
  )
  Ok(file)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, args: List[Str] = []) -> Result[Sample] {
  let stdout = test.temp_path(ctx, name: "unit-cache-stdout")
  let stderr = test.temp_path(ctx, name: "unit-cache-stderr")
  let receipt = test.temp_path(ctx, name: "unit-cache-receipt")
  let settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: receipt.bytes(),
    XSH_MODULE_PATH: script.parent().bytes(),
  }
  let command = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, script, @args],
    cwd: script.parent(),
    env: settings,
    stdin: p"/dev/null",
    stdout:,
    stderr:,
    timeout: 10s,
  )
  let status = process.run(command)?
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let line = lines[0]
  let row = json.decode(line)?.require(Row)?
  # Exactly as the Rust receipt helper, remove only the process ID and the
  # trailing phase accounting; compare the remaining serialized receipt.
  let fields = line.replace(f"\"pid\":{row.pid},", with: "").split(",\"phases\":")
  assert fields.len() == 2
  Ok(
    {run: {code: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?}, line: fields[0] + "}"},
  )
}

pure expected_receipt(policy: Str, lookup: Str, store: Str, modules: Modules, units: Units) -> Str {
  let prefix = f"""{{"receipt":"xsh-prepared-cache","version":1,"policy":"{policy}","entry":{{"lookup":"{lookup}","store":"{store}","proof":"none"}}"""
  let module_row = f""","modules":{{"disabled":{modules.disabled},"hit":{modules.hit},"hit_checked":{modules.hit_checked},"miss":{modules.miss},"rejected":{modules.rejected},"none":{modules.none},"stored":{modules.stored},"store_failed":{modules.store_failed},"store_declined":{modules.store_declined}}}"""
  let unit_row = f""","units":{{"shared":{units.shared},"hit":{units.hit},"built":{units.built},"none":{units.none},"stored":{units.stored},"store_failed":{units.store_failed},"store_declined":{units.store_declined}}}}}"""
  prefix + module_row + unit_row
}

proc check_sample(
  label: Str,
  sample: Sample,
  stdout: Bytes,
  policy: Str,
  lookup: Str,
  store: Str,
  modules: Modules,
  units: Units,
) {
  assert sample.run == {code: 0, stdout, stderr: b""}, f"{label}: {sample.run.stderr.decode_lossy()}"
  assert sample.line == expected_receipt(policy, lookup, store, modules, units), f"{label}: {sample.line}"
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

test test_prepared_cache_declines_inferred_schema_unit_without_changing_results { |ctx|
  let root = fixture(ctx)?
  fp"{root}/common.xsh".write(SETTINGS)
  for file in ["first.xsh", "second.xsh"] { fp"{root}/{file}".write(SETTINGS_PLUGIN) }
  let host = loader(root, "Str", "\"hello\"", "[\"first\", \"second\"]")?
  let cache = fp"{root}/units-declined"
  let off = invoke(ctx, host, "off")?
  check_sample(
    "off",
    off,
    b"1\n1\n",
    "off",
    "disabled",
    "none",
    Modules(disabled: 2, none: 2),
    Units(built: 1, shared: 1, none: 1),
  )
  let cold = invoke(ctx, host, cache.display())?
  check_sample(
    "cold",
    cold,
    off.run.stdout,
    "directory",
    "miss",
    "stored",
    Modules(miss: 2, stored: 2),
    Units(built: 1, shared: 1, store_declined: 1),
  )
  assert cold.run == off.run
  let stored = images(cache)?
  let warm = invoke(ctx, host, cache.display())?
  check_sample(
    "warm",
    warm,
    off.run.stdout,
    "directory",
    "hit",
    "none",
    Modules(hit_checked: 2, none: 2),
    Units(),
  )
  assert warm.run == off.run
  assert images(cache)? == stored, "warm rebuilt the cache"
}

proc shared_cases(ctx: TestContext, host: Path, cache: Path, args: List[Str], stdout: Bytes) {
  check_sample(
    "off",
    invoke(ctx, host, "off", args)?,
    stdout,
    "off",
    "disabled",
    "none",
    Modules(disabled: 2, none: 2),
    Units(built: 1, shared: 1, none: 1),
  )
  check_sample(
    "cold",
    invoke(ctx, host, cache.display(), args)?,
    stdout,
    "directory",
    "miss",
    "stored",
    Modules(miss: 2, stored: 2),
    Units(built: 1, shared: 1, stored: 1),
  )
  check_sample(
    "warm",
    invoke(ctx, host, cache.display(), args)?,
    stdout,
    "directory",
    "hit",
    "none",
    Modules(hit: 2, none: 2),
    Units(hit: 1, shared: 1),
  )
}

test test_prepared_cache_receipt_counts_units_shared_between_loads { |ctx|
  let root = fixture(ctx)?
  fp"{root}/arith.xsh".write(ARITH.replace("FACTOR", with: "2"))
  for file in ["first.xsh", "second.xsh"] { fp"{root}/{file}".write(ARITH_PLUGIN) }
  let host = loader(root, "Int", "5", "[\"first\", \"second\"]")?
  let cache = fp"{root}/units"
  shared_cases(ctx, host, cache, [], b"11\n11\n")
  fp"{root}/arith.xsh".write(ARITH.replace("FACTOR", with: "3"))
  check_sample(
    "edited",
    invoke(ctx, host, cache.display())?,
    b"16\n16\n",
    "directory",
    "hit",
    "none",
    Modules(miss: 2, stored: 2),
    Units(built: 1, shared: 1, stored: 1),
  )
}

test test_prepared_cache_shares_units_for_qualified_enum_constructors { |ctx|
  let root = fixture(ctx)?
  fp"{root}/common.xsh".write(TAGS)
  fp"{root}/first.xsh".write(TAG_PLUGIN.replace("ALIAS", with: "common").replace("OFFSET", with: "0"))
  fp"{root}/second.xsh".write(TAG_PLUGIN.replace("ALIAS", with: "other").replace("OFFSET", with: "3"))
  let host = loader(root, "Int", "5", "args")?
  let cache = fp"{root}/qualified-tag-units"
  shared_cases(ctx, host, cache, ["first", "second"], b"5\n8\n")
  fp"{root}/escaped.xsh".write(ESCAPED)
  fp"{root}/shorthand.xsh".write(SHORTHAND)
  for escaped in ["escaped", "shorthand"] {
    let escaped_cache = fp"{root}/{escaped}"
    check_sample(
      f"{escaped} off",
      invoke(ctx, host, "off", [escaped])?,
      b"5\n",
      "off",
      "disabled",
      "none",
      Modules(disabled: 1, none: 1),
      Units(),
    )
    check_sample(
      f"{escaped} cold",
      invoke(ctx, host, escaped_cache.display(), [escaped])?,
      b"5\n",
      "directory",
      "miss",
      "stored",
      Modules(miss: 1, stored: 1),
      Units(),
    )
    check_sample(
      f"{escaped} warm",
      invoke(ctx, host, escaped_cache.display(), [escaped])?,
      b"5\n",
      "directory",
      "hit",
      "none",
      Modules(hit: 1, none: 1),
      Units(),
    )
  }
}
