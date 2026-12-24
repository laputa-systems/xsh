# Native ports of dynamic module identity and entry argument-mode cache
# contracts. Rust originals remain pending matched platform qualification.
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
const COUNTED = """##! Counted.

proc bump() [fs, error] -> Result[Int] {
  let file = p"ROOT/COUNT"
  let count = if file.exists() { file.read_text()? as Int } else { 0 }
  file.write(f"{count + 1}")?
  Ok(count + 1)
}

## Times initialized.
export let value: Int = bump()?
"""
const SPELLINGS = """type Counted = module { export let value: Int }
for file in [p"ROOT/counted.xsh", p"ROOT/./counted.xsh", p"ROOT/alias.xsh", p"ROOT/nested/../counted.xsh", p"ROOT/counted.xsh"] {
  print module.load(file)?.require(Counted)?.value
}
"""
const ALTERNATE = """##! Counted.
use helper

proc bump() [fs, error] -> Result[Int] {
  let file = p"ROOT/COUNT"
  let count = if file.exists() { file.read_text()? as Int } else { 0 }
  file.write(f"{count + 1}")?
  Ok((count + 1) * 10 + helper.value())
}

## Initialization and relative import witness.
export let value: Int = bump()?
"""
const REMOVED = """type Counted = module { export let value: Int }
print module.load(p"ROOT/alias/../counted.xsh")?.require(Counted)?.value
run rm -- "ROOT/alias"
print module.load(p"ROOT/actual/counted.xsh")?.require(Counted)?.value
"""
const ARGUMENT_READER = """##! Script argument reader.

## Names the script argument element type and the first argument.
export proc describe() -> Str {
  let a: Any = args
  match a {
    words is List[Bytes] => f"bytes {words.len()} {words[0].utf8() ?? "invalid"}"
    words is List[Str] => f"strs {words.len()} {words[0]}"
    else => "other"
  }
}
"""
const TEXT_ENTRY = """type Reader = module { export proc describe() -> Str }
let reader = module.load(Path(args[0]))?.require(Reader)?
print reader.describe()
"""
const BYTE_ENTRY = """type Reader = module { export proc describe() -> Str }
proc main(...argv: List[Bytes]) {
  let reader = module.load(Path(argv[0].utf8()?))?.require(Reader)?
  print reader.describe()
}
"""

type Run = {code: Int, stdout: Bytes, stderr: Bytes}

type Image = {name: Str, ino: Int, mtime_ns: Int, data: Bytes}

proc fixture(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "module-cache-identity")?.resolve()?
  fp"{root}/xsht-config.ini".write("module_path = .\n")
  fp"{root}/helper.xsh".write(HELPER)
  fp"{root}/plugin.xsh".write("##! Plugin.\n## Value.\nexport pure value() -> Int { 7 }\n")
  Ok(root)
}

proc invoke(ctx: TestContext, script: Path, cache: Str, args: List[Str] = []) -> Result[Run] {
  let stdout = test.temp_path(ctx, name: "module-identity-stdout")
  let stderr = test.temp_path(ctx, name: "module-identity-stderr")
  let settings: Map[Str, Bytes] = {
    XSH_PREPARED_CACHE: bytes.from_text(cache),
    XSH_PREPARED_CACHE_VERIFY: b"full",
    XSH_PREPARED_CACHE_RECEIPT: b"",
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

test test_prepared_cache_initializes_a_module_once_under_every_spelling { |ctx|
  let root = fixture(ctx)?
  let counted = fp"{root}/counted.xsh"
  counted.write(COUNTED.replace("ROOT", with: root.display()))
  fp"{root}/alias.xsh".symlink(to: counted)
  fp"{root}/nested".mkdir()
  let loader = fp"{root}/spellings.xsh"
  loader.write(SPELLINGS.replace("ROOT", with: root.display()))
  let count = fp"{root}/COUNT"
  let cache = fp"{root}/spellings"
  var stored: List[Image] = []
  for {label, setting} in [
    {label: "off", setting: "off"},
    {label: "cold", setting: cache.display()},
    {label: "warm", setting: cache.display()},
  ] {
    if count.exists() { count.remove() }
    let output = invoke(ctx, loader, setting)?
    assert output.code == 0 and output.stdout == b"1\n1\n1\n1\n1\n", f"{label}: {output.stderr.decode_lossy()}"
    if label == "cold" { stored = module_images(cache)? }
    if label == "warm" { assert module_images(cache)? == stored, "the warm run rebuilt the module image" }
  }

  assert stored.len() == 1, "the cold run should store one module image"
}

test test_prepared_cache_reuses_a_module_after_its_alternate_path_is_removed { |ctx|
  let root = fixture(ctx)?
  let actual = fp"{root}/actual"
  let deep = fp"{actual}/deep"
  actual.mkdir()
  deep.mkdir()
  fp"{actual}/helper.xsh".write(HELPER.replace("{ 1 }", with: "{ 7 }"))
  fp"{actual}/counted.xsh".write(ALTERNATE.replace("ROOT", with: root.display()))
  let alias = fp"{root}/alias"
  let loader = fp"{root}/removed-spelling.xsh"
  loader.write(REMOVED.replace("ROOT", with: root.display()))
  let count = fp"{root}/COUNT"
  let cache = fp"{root}/removed-spelling"
  var stored: List[Image] = []
  for {label, setting} in [
    {label: "off", setting: "off"},
    {label: "cold", setting: cache.display()},
    {label: "warm", setting: cache.display()},
  ] {
    if count.exists() { count.remove() }
    alias.symlink(to: deep)
    let output = invoke(ctx, loader, setting)?
    assert output.code == 0, f"{label}: {output.stderr.decode_lossy()}"
    assert ! alias.exists()?, f"{label}: alternate spelling was not removed"
    assert output.stdout == b"17\n17\n", f"{label}: {output.stdout.decode_lossy()}"
    if label == "cold" { stored = module_images(cache)? }
    if label == "warm" { assert module_images(cache)? == stored, "the warm run rebuilt a module image" }
  }

  assert ! stored.is_empty(), "the cold run did not store a module image"
}

test test_prepared_cache_keeps_module_images_apart_for_text_and_byte_entries { |ctx|
  let root = fixture(ctx)?
  let reader = fp"{root}/argument-reader.xsh"
  reader.write(ARGUMENT_READER)
  let text = fp"{root}/text-entry.xsh"
  text.write(TEXT_ENTRY)
  let byte_entry = fp"{root}/byte-entry.xsh"
  byte_entry.write(BYTE_ENTRY)
  let args = [reader.display(), "x"]
  let cache = fp"{root}/arguments"
  let expected = [
    {script: text, stdout: bytes.from_text(f"strs 2 {reader}\n")},
    {script: byte_entry, stdout: bytes.from_text(f"bytes 2 {reader}\n")},
  ]
  for {script, stdout} in expected {
    let off = invoke(ctx, script, "off", args)?
    assert off.stdout == stdout, off.stderr.decode_lossy()
  }

  var stored: List[Image] = []
  for state in ["cold", "warm"] {
    for {script, stdout} in expected {
      let output = invoke(ctx, script, cache.display(), args)?
      assert output.code == 0 and output.stdout == stdout, f"{state} {script}: {output.stderr.decode_lossy()}"
    }

    if state == "cold" { stored = module_images(cache)? }
    if state == "warm" { assert module_images(cache)? == stored, "a warm run rebuilt a module image" }
  }

  assert stored.len() == 2, "text and byte entries should store separate module images"
}
