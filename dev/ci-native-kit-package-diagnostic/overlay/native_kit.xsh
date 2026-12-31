##! Consumer-side native kit compilation on an independently provisioned toolchain envelope.
##! Archive acquisition and extraction are Buildlib's responsibility. The caller
##! supplies an installed immutable tree and independent identity from its lock.
##! Only the qualified Linux x86-64 verification profile is admitted here.

use native_kit_timing as timing

const triple = "x86_64-unknown-linux-musl"
const profile = "verification"
const entry = "experiments/native-lex/program.rs"
# Verification kit feature identity matches the source-Cargo default build plus native-lex.
const features = ["allocator-bun", "default", "native-lex", "native-tests", "net", "ssh", "tools"]

const crabc_files = [
  "sysroot/share/crabc/manifest.json", "sysroot/usr/lib/rcrt1.o",
  "sysroot/usr/lib/crti.o", "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libc.a",
  "sysroot/usr/lib/libcrabc-builtins.a", "unwind/libcrabc-unwind.a",
]

## Identity of one regular file in the immutable native kit or generated package.
export type Member = {name: Str, size: Int, sha256: Str, mode: Int}
## External executable identity in the independent toolchain envelope.
export type Tool = {path: Str, sha256: Str}
## The captured producer compiler recipe and member inventory.
export type Recipe = {
  source_revision: Str, target: Str, profile: Str, features: Str,
  source_root: Str, target_root: Str, crabc_root: Str, crabc_archive_sha256: Str,
  compiler: Tool, backend: Tool, linker: Tool, compiler_version: Str, sysroot: Str,
  envelope: Str, argv: List[Str], output_name: Str, producer_output_sha256: Str, members: List[Member],
  crabc: List[Member],
}

## Independent caller identity, not metadata inferred from the kit.
export type Pin = {
  runtime_revision: Str, target: Str, profile: Str,
  manifest_sha256: Str, toolchain_envelope: Str, translator_sha256: Str,
}

## Build result before atomic executable publication.
export type Compiled = {
  built: Path, output: Path, package_report: Str, package_members: List[Member],
  program_sha256: Str, output_sha256: Str, package_format: Str,
  phases: timing.BuildPhases? = null,
}

proc identity(path: Path) -> Result[Tool, Error] {
  let real = path.resolve()?
  guard fs.stat(real, follow_symlinks: false)?.kind == "file" else { fail "not a tool file" }
  Tool(path: real.display(), sha256: hash.sha256(real)?.hex())
}

proc regular(path: Path) {
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and path.resolve()? == path else {
    fail f"expected canonical regular file: {path}"
  }
  ()
}

pure relative(root: Path, path: Path) -> Result[Str, Error] {
  let prefix = f"{root}/"
  let name = path.display()
  guard name.starts_with(prefix) else { fail f"path is outside admitted root: {path}" }
  let result = name[prefix.byte_len()..]
  guard !result.is_empty() and (result.split("/") |> all . != "" and . != "." and . != "..") and
    "\n" not in result and "\r" not in result and "\t" not in result and "@" not in result else { fail "noncanonical member" }
  result
}

proc member(root: Path, path: Path) -> Result[Member, Error] {
  regular(path)
  let stat = fs.stat(path, follow_symlinks: false)?
  Member(name: relative(root, path)?, size: stat.size, sha256: hash.sha256(path)?.hex(), mode: stat.mode.bit_and(0o7777))
}

proc members(root: Path, omit_manifest = false) -> Result[List[Member], Error] {
  let rows: List[Member] = collect {
    for item in fs.walk(root, gitignore: false, hidden: true)? {
      if item.kind == "dir" {
        guard item.path.resolve()? == item.path else { fail "noncanonical member directory" }
        continue
      }
      continue when omit_manifest and item.path == fp"{root}/manifest.json"
      yield member(root, item.path)?
    }
  }
  rows |> sort-by .name |> collect
}


proc trace_ok(trace: Str, crabc: Str, allowed: List[Str]) {
  var inputs = []
  for raw in trace.lines() {
    let line = raw.trim()
    continue when line == ""
    let path = (if line.starts_with("trace: ") { line[7..] } else { line }).split("(")[0]
    guard path.starts_with(f"{crabc}/") or (allowed |> any { |prefix| path.starts_with(f"{prefix}/") }) else {
      fail f"link read an unadmitted input: {path}"
    }
    inputs += [path] when path not in inputs
  }
  for name in ["rcrt1.o", "crti.o", "crtn.o", "libc.a"] {
    guard f"{crabc}/sysroot/usr/lib/{name}" in inputs else { fail "missing canonical Crabc link input" }
  }
  ()
}


proc captured_tool(path: Str) -> Result[Tool, Error] {
  let tool = identity(fp"{path}")?
  guard tool.path == path else { fail "compiler capture must name the resolved executable" }
  tool
}


## Reject an incomplete or foreign pin before any tool invocation.
export pure validate_pin(pin: Pin) -> Result[Unit, Error] {
  guard pin.target == triple and pin.profile == profile and
    rx"^[0-9a-f]{40}$".matches(pin.runtime_revision) and
    rx"^[0-9a-f]{64}$".matches(pin.manifest_sha256) and
    rx"^[0-9a-f]{64}$".matches(pin.toolchain_envelope) and
    rx"^[0-9a-f]{64}$".matches(pin.translator_sha256) else {
    fail "native kit requires a complete qualified target and pin"
  }
  ()
}

## Verifies the complete installed member set, before reading or running tools.
export proc verify_members(kit: Path, pin: Pin) [fs, error] -> Result[Recipe, Error] {
  validate_pin(pin)
  guard fs.stat(kit, follow_symlinks: false)?.kind == "dir" and kit.resolve()? == kit else {
    fail "native kit must be a canonical installed directory"
  }
  let path = fp"{kit}/manifest.json"
  regular(path)
  guard fs.stat(path, follow_symlinks: false)?.mode.bit_and(0o7777) == 0o644 and
    hash.sha256(path)?.hex() == pin.manifest_sha256 else { fail "kit manifest digest mismatch" }
  let manifest = json.read(path)?.require(Recipe)?
  guard manifest.source_revision == pin.runtime_revision and manifest.target == pin.target and
    manifest.profile == pin.profile and manifest.envelope == pin.toolchain_envelope and
    manifest.features == features.join(",") and rx"^[0-9a-f]{64}$".matches(manifest.crabc_archive_sha256) else {
    fail "native kit identity mismatch"
  }
  let actual = members(kit, omit_manifest: true)?
  guard actual == manifest.members else { fail "kit member identity mismatch" }
  for item in fs.walk(kit, gitignore: false, hidden: true)? {
    if item.kind == "dir" and item.path != kit {
      let name = relative(kit, item.path)?
      guard actual |> any .name.starts_with(f"{name}/") else { fail "unlisted kit directory" }
    }
  }
  for row in actual {
    guard row.mode in [0o644, 0o755] else { fail "native kit member mode outside qualification" }
  }
  for name in [f"source/{entry}", "source/src/entrypoints/xsh.rs", "source/src/entrypoints/owned-help.txt",
               "source/Cargo.lock", "source/rust-toolchain.toml", "source/dev/crabc.lock",
               "source/.github/tools.lock.json", "source/dev/crabc-linker.sh", "bin/xsh", "bin/native-lex"] {
    guard actual |> any .name == name else { fail f"missing native kit member: {name}" }
  }
  let translator = fp"{kit}/bin/native-lex"
  guard hash.sha256(translator)?.hex() == pin.translator_sha256 and translator.executable() and
    fp"{kit}/bin/xsh".executable() and fp"{kit}/source/dev/crabc-linker.sh".executable() else {
    fail "native kit translator or executable identity mismatch"
  }
  guard (manifest.crabc |> map .name |> collect) == crabc_files else { fail "wrong Crabc member inventory" }
  guard rx"^native_program(-[0-9a-f]+)?$".matches(manifest.output_name) else { fail "unexpected generated output name" }
  manifest
}

pure paired(argv: List[Str], flag: Str, expected: Str) -> Bool {
  var matches = 0
  var position = 0
  while position < argv.len() {
    if argv[position] == flag {
      return false when position + 1 == argv.len() or argv[position + 1] != expected
      matches += 1
    }
    position += 1
  }
  matches == 1
}

pure validate_recipe(manifest: Recipe) -> Result[Unit, Error] {
  let argv = manifest.argv
  guard paired(argv, "--target", triple) and paired(argv, "--crate-name", "native_program") and
    paired(argv, "--out-dir", "@OUT@") and f"@KIT@/source/{entry}" in argv and
    f"-Zcodegen-backend={manifest.backend.path}" in argv and "linker=@KIT@/source/dev/crabc-linker.sh" in argv and
    "opt-level=2" in argv and "codegen-units=64" in argv and "embed-bitcode=no" in argv else {
    fail "native kit recipe differs from qualified compile/link shape"
  }
  let suffix = manifest.output_name["native_program".byte_len()..]
  let extras = [arg for arg in argv if arg.starts_with("extra-filename=")]
  guard (if suffix == "" { extras.is_empty() } else { extras == [f"extra-filename={suffix}"] }) and
    (argv |> any .starts_with("--emit=") and "link" in .) else { fail "native kit output recipe mismatch" }
  let feature_flags = [arg for arg in argv if arg.starts_with("feature=\"")]
  guard (feature_flags |> sort |> collect) == ([f"feature=\"{name}\"" for name in features] |> sort |> collect) else {
    fail "native kit recipe features mismatch"
  }
  ()
}

proc verified_tools(kit: Path, pin: Pin) -> Result[Recipe, Error] {
  let manifest = verify_members(kit, pin)?
  validate_recipe(manifest)
  guard !fp"{manifest.source_root}".exists(follow_symlinks: false) and
    !fp"{manifest.target_root}".exists(follow_symlinks: false) else { fail "producer checkout/build path reachable" }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else { fail "native kit host is Linux x86_64 only" }
  for tool in [manifest.compiler, manifest.backend, manifest.linker] {
    guard captured_tool(tool.path)? == tool else { fail "compiler/backend/linker identity mismatch" }
  }
  guard identity(process.which("mold")?)? == manifest.linker else { fail "PATH selects a different linker" }
  let compiler = manifest.compiler.path
  guard (run.text $compiler -vV) == manifest.compiler_version and
    (run.text $compiler --print sysroot).trim() == manifest.sysroot else { fail "toolchain mismatch" }
  let crabc = fp"{manifest.crabc_root}"
  guard crabc.resolve()? == crabc and [member(crabc, fp"{crabc}/{row.name}")? for row in manifest.crabc] == manifest.crabc else {
    fail "Crabc input mismatch"
  }
  let interpreter = fp"{kit}/bin/xsh"
  guard (run.text $interpreter --version).trim().ends_with(f"({pin.runtime_revision})") else {
    fail "kit interpreter revision mismatch"
  }
  manifest
}

proc output_path(output: Path, kit: Path, manifest: Recipe, work: Path) -> Result[Path, Error] {
  guard output.starts_with(p"/") and (output.components() |> all . != p"..") else {
    fail "native kit output must name a canonical absolute path"
  }
  var ancestor = output.parent()
  while !ancestor.exists(follow_symlinks: false) { ancestor = ancestor.parent() }
  guard ancestor.resolve()? == ancestor and fs.stat(ancestor, follow_symlinks: false)?.kind == "dir" else {
    fail "native output parent is not canonical"
  }
  for protected in [kit, work, fp"{manifest.crabc_root}", fp"{manifest.sysroot}",
                    fp"{manifest.compiler.path}", fp"{manifest.backend.path}", fp"{manifest.linker.path}",
                    fp"{manifest.source_root}", fp"{manifest.target_root}"] {
    guard output != protected and !output.starts_with(protected) else {
      fail "native output aliases a protected kit or toolchain path"
    }
  }
  output
}

## Compile in an owned, fresh build directory. There is no Cargo or network
## acquisition route here, and no substitution of a mismatched runtime.
export proc compile(kit: Path, pin: Pin, program: Path, work: Path, out: Path, observe = false) [fs, process, env, time, error, io] -> Result[Compiled, Error] {
  let verify_started = timing.stamp(observe)?
  let manifest = verified_tools(kit, pin)?
  let initial_verify_ns = timing.elapsed(observe, verify_started)?
  let output = output_path(out, kit, manifest, work)?
  let script = program.resolve()?
  regular(script)
  let program_sha256 = hash.sha256(script)?.hex()
  guard work.resolve()? == work and fs.stat(work, follow_symlinks: false)?.kind == "dir" and
    [item.path for item in fs.children(work)?].is_empty() and !work.starts_with(kit) and !work.starts_with(fp"{manifest.crabc_root}") else { fail "expected fresh independent native build work" }
  let pack = fp"{work}/package"
  let objects = fp"{work}/objects"
  pack.mkdir()
  objects.mkdir()
  let translator = fp"{kit}/bin/native-lex"
  let tool = manifest.compiler.path
  var package_report = ""
  var package_members: List[Member] = []
  var package_format = "full-verification"
  var package_ns = 0
  var package_validation_ns = 0
  var rustc_link_ns = 0
  env ({LC_ALL: "C", XSH_PREPARED_CACHE: "off", CARGO_PKG_VERSION: "0.0.1",
        XSH_NATIVE_PROGRAM: pack.display(), XSH_CRABC: manifest.crabc_root,
        FORGE_LTO: "0", FORGE_LAZY_LIBS: "0", FORGE_NO_LLVM_FALLBACK: "1", TMPDIR: work.display()}) {
    let package_started = timing.stamp(observe)?
    package_report = run.text $translator package $script $pack
    package_ns = timing.elapsed(observe, package_started)?
    let package_validation_started = timing.stamp(observe)?
    package_members = members(pack)?
    for file in ["compiled.rs", "image", "sources"] {
      guard package_members |> any .name == file and .size > 0 else { fail f"native package omitted {file}" }
    }
    let proof = [row for row in package_members if row.name == "proof"]
    guard proof.is_empty() or (proof.len() == 1 and proof[0].size > 0) else { fail "empty embedded proof member" }
    package_format = if proof.is_empty() { "full-verification" } else { "embedded-proof" }
    package_validation_ns = timing.elapsed(observe, package_validation_started)?
    let command = [tool, @[arg.replace("@KIT@", with: kit.display()).replace("@OUT@", with: objects.display())
                          for arg in manifest.argv]]
    guard command |> all { |arg| "@KIT@" not in arg and "@OUT@" not in arg } else { fail "unresolved native recipe placeholder" }
    let argv = command.require(NonEmpty[Str])?
    let rustc_started = timing.stamp(observe)?
    cd (work) {
      run @argv
    }
    rustc_link_ns = timing.elapsed(observe, rustc_started)?
  }
  let validation_started = timing.stamp(observe)?
  let built = fp"{objects}/{manifest.output_name}"
  regular(built)
  let header = run.text readelf -h -lW -dW $built
  guard "X86-64" in header and "DYN " in header and "INTERP" not in header and "(NEEDED)" not in header else {
    fail "generated artifact is not a static x86-64 PIE"
  }
  trace_ok(fp"{built}.crabc-link-trace".read_text()?, manifest.crabc_root, [f"{kit}/artifacts", work.display()])
  guard members(pack)? == package_members and hash.sha256(script)?.hex() == program_sha256 else {
    fail "native package or direct source changed during compile"
  }
  let final_validation_ns = timing.elapsed(observe, validation_started)?
  let reverify_started = timing.stamp(observe)?
  let _ = verified_tools(kit, pin)?
  let final_verify_ns = timing.elapsed(observe, reverify_started)?
  guard output_path(output, kit, manifest, work)? == output else { fail "native output path changed during compile" }
  let phases = if observe { timing.BuildPhases(initial_verify_ns:, package_ns:, package_validation_ns:, rustc_link_ns:, final_validation_ns:, final_verify_ns:) } else { null }
  Compiled(built:, output:, package_report:, package_members:, program_sha256:, output_sha256: hash.sha256(built)?.hex(), package_format:, phases:)
}
