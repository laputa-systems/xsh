# Additive native coverage of the receipt-visible warm module interface and
# entry-image phase contracts. Retain both Rust originals for matched gates.
const SHARED = """##! Shared.

## A reading.
export type Reading = {source: Str, value: Int}

## Settings with a default.
export type Settings = {name: Str, level: Int = 1}

## Settings of the same shape with another default.
export type Other = {name: Str, level: Int = 2}

## Reads a value.
export pure reading(x: Int) -> Reading { Reading(source: "shared", value: x) }
"""
const SCHEMAS = """##! Plugin.
use shared

pure tune(settings: shared.Settings) -> shared.Settings { shared.Settings(name: settings.name, level: settings.level + 1) }

## Reads a value.
export pure read(x: Int) -> shared.Reading { shared.reading(x + 1) }

## Tunes settings.
export let tuned = tune
"""
const HOST = """use shared
type Plugin = module {
  export pure read(x: Int) -> shared.Reading
  export let tuned: pure(settings: shared.Settings) -> shared.Settings
}
type Wrong = module {
  export let tuned: pure(settings: shared.Other) -> shared.Other
}
let loaded = module.load(p"ROOT/schemas.xsh")?
let plugin = loaded.require(Plugin)?
let reading = plugin.read(41)
print f"{reading.source} {reading.value} {plugin.tuned(shared.Settings(name: "a")).level}"
match loaded.require(Wrong) {
  Ok(_) => print "wrong contract accepted"
  Err(error) => print f"rejected: {error.message}"
}
"""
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
type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}
type ModuleCounts = {miss: Int, stored: Int, hit: Int, hit_checked: Int}
type Phase = {count: Int, ns: Int}
type Phases = {decode: Phase, structure: Phase, proof: Phase, full: Phase}
type Receipt = {receipt: Str, version: Int, modules: ModuleCounts, phases: Phases}
type Sample = {run: Run, receipt: Receipt, line: Str}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "cache-verification-receipts")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, receipt: Path? = null, full = true) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "cache-verification-stdout")
  let stderr = test.temp_path(ctx, name: "cache-verification-stderr")
  var settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: if full { b"full" } else { b"" },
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

proc receipted(ctx: TestContext, script: Path, cache: Path, full = true) -> Result[Sample] {
  let receipt = test.temp_path(ctx, name: "cache-verification-receipt")
  let output = invoke(ctx, script, cache.display(), receipt:, full:)?
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  let row = json.decode(lines[0])?.require(Receipt)?
  assert row.receipt == "xsh-prepared-cache" and row.version == 1
  Ok({run: output, receipt: row, line: lines[0]})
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

test test_prepared_cache_installs_schema_typed_module_interfaces_without_checking { |ctx|
  let root = fixture(ctx)?
  fp"{root}/shared.xsh".write(SHARED)
  fp"{root}/schemas.xsh".write(SCHEMAS)
  let host = fp"{root}/schema-host.xsh"
  host.write(HOST.replace("ROOT", with: root.display()))
  let expected = invoke(ctx, host, "off")?
  assert expected.stdout.decode_lossy().starts_with("shared 42 2\nrejected: "), expected.stderr.decode_lossy()
  let cache = fp"{root}/schemas"
  let cold = receipted(ctx, host, cache)?
  assert cold.run == expected, "schema module cold"
  assert cold.receipt.modules.miss == 1 and cold.receipt.modules.stored == 1
  let stored = module_images(cache)?
  for label in ["first warm", "second warm"] {
    let warm = receipted(ctx, host, cache)?
    assert warm.run == expected, label
    assert warm.receipt.modules.hit == 1 and warm.receipt.modules.hit_checked == 0, label
    assert module_images(cache)? == stored, f"{label}: the warm run rebuilt the module image"
  }
}

proc check_phases(label: Str, sample: Sample, expected: List[Int]) {
  assert sample.run.code == 0, f"{label}: {sample.run.stderr.decode_lossy()}"
  let phases = sample.receipt.phases
  assert [phases.decode.count, phases.structure.count, phases.proof.count, phases.full.count] == expected, label
  # The Rust helper also checks the serialized phase-name sequence, while
  # deliberately leaving the time values out of the comparison.
  let sections = sample.line.split("\"phases\":{")
  assert sections.len() == 2
  let chunks = sections[1].split("},")
  assert chunks.len() == 4, label
  let names = ["decode", "structure", "proof", "full"]
  for index, name in names {
    assert chunks[index].starts_with(f"\"{name}\":{{\"count\":{expected[index]},"), f"{label}: {chunks[index]}"
  }
}

test test_prepared_cache_receipt_counts_each_image_load_phase { |ctx|
  let root = fixture(ctx)?
  fp"{root}/helper.xsh".write(HELPER)
  let script = fp"{root}/greet.xsh"
  script.write("use helper\nprint (helper.value())\n")
  let cache = fp"{root}/phases"
  # An empty verification setting is the same default policy as an unset
  # setting, per PreparedCache::from_env; it isolates inherited test overlays.
  check_phases("cold", receipted(ctx, script, cache, full: false)?, [0, 0, 0, 0])
  check_phases("first hit", receipted(ctx, script, cache, full: false)?, [1, 1, 0, 1])
  let platform = system.uname()?.sysname
  let trusted = if platform == "Linux" or platform == "Darwin" { [1, 1, 1, 0] } else { [1, 1, 0, 1] }
  check_phases("trusted hit", receipted(ctx, script, cache, full: false)?, trusted)
}
