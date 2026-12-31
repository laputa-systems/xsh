##! Runtime kit staging and historical smoke replay. The canonical builder consumes
##! the same revision-bound Recipe manifest and regular-file inventory.
const historical_revision = "1686b0f62c31e0207204fd186e3462ca664cea28"
const triple = "x86_64-unknown-linux-musl"
const historical_crabc_digest = "2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888"
const entry = "experiments/native-lex/program.rs"
const crabc_files = [
  "sysroot/share/crabc/manifest.json", "sysroot/usr/lib/rcrt1.o",
  "sysroot/usr/lib/crti.o", "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libc.a",
  "sysroot/usr/lib/libcrabc-builtins.a", "unwind/libcrabc-unwind.a",
]

type Member = {name: Str, size: Int, sha256: Str, mode: Int}
type Tool = {path: Str, sha256: Str}
type Recipe = {
  source_revision: Str, target: Str, profile: Str, features: Str,
  source_root: Str, target_root: Str, crabc_root: Str, crabc_archive_sha256: Str,
  compiler: Tool, backend: Tool, linker: Tool, compiler_version: Str, sysroot: Str,
  envelope: Str, argv: List[Str], output_name: Str, producer_output_sha256: Str, members: List[Member],
  crabc: List[Member],
}
type CargoOutputs = {files: List[Str], native_dirs: List[Str], program: Str, native: Str, interpreter: Str}
type Plan = {argv: List[Str], output_name: Str, producer_out: Str}
const historical_features = ["allocator-bun", "native-lex", "net", "ssh", "tools"]
const distribution_features = ["allocator-bun", "default", "native-lex", "native-tests", "net", "ssh", "tools"]

proc identity(path: Path) [fs, error] -> Result[Tool, Error] {
  let real = path.resolve()?
  guard fs.stat(real, follow_symlinks: false)?.kind == "file" else { fail "not a tool file" }
  Tool(path: real.display(), sha256: hash.sha256(real)?.hex())
}

proc regular(path: Path) [fs, error] -> Result[Unit, Error] {
  guard fs.stat(path, follow_symlinks: false)?.kind == "file" and path.resolve()? == path else {
    fail f"expected canonical regular file: {path}"
  }
  ()
}

proc fresh(path: Path) [fs, error] {
  guard !path.exists(follow_symlinks: false) else { fail f"refusing existing path: {path}" }
  guard path.parent().resolve()? == path.parent() else { fail "noncanonical stage parent" }
  path.mkdir()
  path.chmod(0o700)
}

pure relative(root: Path, path: Path) -> Result[Str, Error] {
  let prefix = f"{root}/"
  let name = path.display()
  guard name.starts_with(prefix) else { fail f"path is outside admitted root: {path}" }
  let result = name[prefix.byte_len()..]
  guard !result.is_empty() and (result.split("/") |> all . != "" and . != "." and . != "..") and
    "\n" not in result and "\t" not in result and "@" not in result else { fail "noncanonical member" }
  result
}

proc member(root: Path, path: Path) [fs, error] -> Result[Member, Error] {
  regular(path)?
  let stat = fs.stat(path, follow_symlinks: false)?
  Member(name: relative(root, path)?, size: stat.size, sha256: hash.sha256(path)?.hex(), mode: stat.mode % 512)
}

proc members(root: Path, omit_manifest: Bool = false) [fs, error] -> Result[List[Member], Error] {
  let rows: List[Member] = collect {
    for item in fs.walk(root, gitignore: false, hidden: true)? {
      continue when item.kind == "dir"
      continue when omit_manifest and item.path == fp"{root}/manifest.json"
      yield member(root, item.path)?
    }
  }
  rows |> sort-by .name |> collect
}

proc copy_file(input: Path, destination: Path, mode: Int = 0o644) [fs, error] {
  regular(input)?
  if destination.exists(follow_symlinks: false) {
    regular(destination)?
    guard hash.sha256(input)? == hash.sha256(destination)? else { fail "different bytes for same kit member" }
  } else {
    fs.install(input, destination, mode, parents: true)
  }
}

proc cargo_outputs(path: Path, root: Path, distribution: Bool) [fs, error] -> Result[CargoOutputs, Error] {
  var files: List[Str] = []
  var dirs: List[Str] = []
  var program = ""
  var native = ""
  var interpreter = ""
  var xsh_libraries = 0
  var finished = 0
  for line in path.read_lines()? {
    let row = json.decode(line)?.require(Map[Any])?
    let reason = row.get("reason")?.require(Str)?
    if reason == "compiler-artifact" {
      let descriptor = row.get("target")?.require(Map[Any])?
      let name = descriptor.get("name")?.require(Str)?
      if distribution and name in ["xsh", "native-lex", "native-program"] {
        let kind = descriptor.get("kind")?.require(List[Str])?
        guard row.get("package_id")?.require(Str)? == f"path+file://{root}#xsh@0.0.1" and
          (row.get("features")?.require(List[Str])? |> sort |> collect) == distribution_features else {
          fail f"producer {name} feature set differs from verification source-Cargo"
        }
        if name == "xsh" and kind == ["lib"] { xsh_libraries += 1 } else {
          guard kind == ["bin"] else { fail "unexpected runtime Cargo target kind" }
        }
      }
      if name == "native-program" {
        guard program == "" and !row.get("fresh")?.require(Bool)? else { fail "missing unique actual generated compile" }
        program = row.get("executable")?.require(Str)?
      } else if name == "native-lex" {
        guard native == "" else { fail "ambiguous translator artifact" }
        native = row.get("executable")?.require(Str)?
      } else if name == "xsh" and row.get("executable")? is Str {
        guard interpreter == "" else { fail "ambiguous interpreter artifact" }
        interpreter = row.get("executable")?.require(Str)?
      }
      for file in row.get("filenames")?.require(List[Str])? {
        files += [file] when file not in files
      }
    } else if reason == "build-finished" {
      guard row.get("success")?.require(Bool)? else { fail "producer Cargo build failed" }
      finished += 1
    } else if reason == "build-script-executed" {
      for item in row.get("linked_paths")?.require(List[Str])? {
        let dir = if item.starts_with("native=") { item[7..] } else { item }
        dirs += [dir] when dir not in dirs
      }
    }
  }
  guard finished == 1 and program != "" and native != "" and interpreter != "" and
    (!distribution or xsh_libraries == 1) else { fail "producer lacks complete Cargo success evidence" }
  CargoOutputs(files:, native_dirs: dirs, program:, native:, interpreter:)
}

pure library(name: Str) -> Bool {
  name.ends_with(".rlib") or name.ends_with(".rmeta") or name.ends_with(".so")
}

proc artifact(target: Path, kit: Path, value: Str, outputs: CargoOutputs) [fs, error] -> Result[Str, Error] {
  guard value in outputs.files and library(value) else { fail f"extern lacks selected Cargo artifact receipt: {value}" }
  let input = fp"{value}"
  let rel = relative(target, input)?
  copy_file(input, fp"{kit}/artifacts/{rel}")
  f"@KIT@/artifacts/{rel}"
}

pure own_out_search(target: Path, producer_dir: Str, value: Str) -> Bool {
  let prefix = f"{target}/{triple}/"
  return false unless producer_dir.starts_with(prefix)
  value == f"dependency={target}/{producer_dir[prefix.byte_len()..]}"
}

proc search_path(target: Path, kit: Path, value: Str, outputs: CargoOutputs, crabc: Path) [fs, error] -> Result[Str, Error] {
  let parts = value.split("=")
  guard parts.len() == 2 and parts[0] in ["dependency", "native"] else { fail f"unfamiliar link search: {value}" }
  let kind = parts[0]
  let dir = fp"{parts[1]}"
  guard dir.resolve()? == dir else { fail "noncanonical selected search path" }
  if kind == "native" and dir.display().starts_with(f"{crabc}/") {
    return value
  }
  let rel = relative(target, dir)?
  var count = 0
  if kind == "dependency" {
    for file in outputs.files {
      if library(file) and fp"{file}".parent() == dir {
        let _ = artifact(target, kit, file, outputs)?
        count += 1
      }
    }
  } else {
    guard dir.display() in outputs.native_dirs else { fail f"native search path lacks build-script receipt: {dir}" }
    for item in fs.children(dir)? {
      continue unless item.name.ends_with(".a") or item.name.ends_with(".o")
      copy_file(item.path, fp"{kit}/artifacts/{rel}/{item.name}")
      count += 1
    }
  }
  guard count > 0 else { fail f"empty admitted search path: {dir}" }
  f"{kind}=@KIT@/artifacts/{rel}"
}

pure plain_value(value: Str) -> Bool {
  value != "" and "@" not in value and "\n" not in value and "\r" not in value
}

pure json_flag(arg: Str) -> Bool {
  if !arg.starts_with("--json=") { return false }
  let allowed = ["diagnostic-rendered-ansi", "artifacts", "future-incompat", "unused-externs-silent"]
  let tokens = arg[7..].split(",")
  tokens.len() > 0 and (tokens |> all { |token| token in allowed })
}

pure no_path_flag(arg: Str, previous: Str, expected_features: List[Str]) -> Bool {
  if previous == "--crate-type" { return arg == "bin" }
  if previous == "--cfg" { return arg == "rustix_use_libc" or (expected_features |> any { |name| arg == f"feature=\"{name}\"" }) }
  if previous == "--check-cfg" { return arg.starts_with("cfg(") and arg.ends_with(")") }
  if previous == "-C" {
    return arg in ["opt-level=2", "codegen-units=64", "embed-bitcode=no", "debuginfo=0", "debug-assertions=off",
      "strip=debuginfo", "strip=none", "panic=immediate-abort", "panic=abort", "force-unwind-tables=no",
      "link-self-contained=no", "target-cpu=x86-64-v3", "target-feature=+crt-static",
      "link-arg=--defsym=__isoc23_sscanf=sscanf", "link-arg=--defsym=__isoc23_strtol=strtol",
      "link-arg=--build-id=sha1", "link-arg=--icf=safe"] or rx"^metadata=[0-9a-f]+$".matches(arg)
  }
  if previous == "-Z" { return arg in ["unstable-options", "location-detail=none", "force-unstable-if-unmarked"] or rx"^threads=[0-9]+$".matches(arg) }
  # Forge injects `-Aclippy::forge_config_<id>` where the 16-char id is the
  # unit's Forge config fingerprint (see forge wrapper forge_config_lint_flag).
  arg in ["--crate-type", "--cfg", "--check-cfg", "-C", "-Z", "--edition=2024", "--error-format=json",
    "--emit=dep-info,link", "--emit=link", "--cap-lints=allow", "--force-warn=unused_crate_dependencies",
    "-Zlocation-detail=none", "-Zunstable-options", "-Cpanic=immediate-abort", "-Cforce-unwind-tables=no",
    "-Zforce-unstable-if-unmarked", "--cfg=rustix_use_libc"] or rx"^-Zthreads=[0-9]+$".matches(arg) or
    rx"^-Aclippy::forge_config_[0-9A-Za-z]{16}$".matches(arg) or json_flag(arg)
}

## Record exact selected flags. Known path-bearing forms are relocated, not
## reconstructed. Anything unfamiliar fails closed.
proc plan(root: Path, target: Path, kit: Path, raw: List[Str], outputs: CargoOutputs, crabc: Path, backend: Tool, expected_features: List[Str]) [fs, error] -> Result[Plan, Error] {
  var argv: List[Str] = []
  var index = 0
  var input = 0
  var out_dirs = 0
  var backend_count = 0
  var linker_count = 0
  var own_target = 0
  var crate = 0
  var extra = ""
  var producer_dir = ""
  var previous = ""
  while index < raw.len() {
    let arg = raw[index]
    index += 1
    guard plain_value(arg) else { fail "unsupported response-file or template marker" }
    if arg in ["--extern", "-L", "--out-dir", "--target", "--crate-name"] {
      guard index < raw.len() else { fail "missing paired compiler argument" }
      let value = raw[index]
      index += 1
      guard plain_value(value) else { fail "invalid paired compiler value" }
      match arg {
        "-L" => {
          # Cargo emits the generated unit's own out dir as a dependency search in the
          # host layout (no triple segment); it holds no libraries, so the pair is dropped.
          if !own_out_search(target, producer_dir, value) {
            argv += [arg, search_path(target, kit, value, outputs, crabc)?]
          }
        }
        "--extern" => {
          argv += [arg]
          let parts = value.split("=")
          guard parts.len() == 2 and !parts[0].is_empty() else { fail "unfamiliar extern" }
          let path = artifact(target, kit, parts[1], outputs)?
          argv += [f"{parts[0]}={path}"]
        }
        "--out-dir" => {
          let _ = relative(target, fp"{value}")?
          out_dirs += 1
          producer_dir = value
          argv += [arg, "@OUT@"]
        }
        "--target" => {
          guard value == triple else { fail "wrong target" }
          own_target += 1
          argv += [arg, value]
        }
        "--crate-name" => {
          guard value == "native_program" else { fail "wrong generated crate" }
          crate += 1
          argv += [arg, value]
        }
        else => { fail "unreachable compiler option" }
      }
    } else if arg == entry or arg == f"{root}/{entry}" {
      input += 1
      argv += [f"@KIT@/source/{entry}"]
    } else if arg.starts_with("-Zcodegen-backend=") {
      guard arg == f"-Zcodegen-backend={backend.path}" else { fail "unexpected backend" }
      backend_count += 1
      argv += [arg]
    } else if arg.starts_with("linker=") {
      guard argv.len() > 0 and argv[argv.len() - 1] == "-C" and arg == f"linker={root}/dev/crabc-linker.sh" else {
        fail "unexpected link path"
      }
      linker_count += 1
      argv += ["linker=@KIT@/source/dev/crabc-linker.sh"]
    } else if arg.starts_with("extra-filename=") {
      guard argv.len() > 0 and argv[argv.len() - 1] == "-C" and rx"^extra-filename=-[0-9a-f]+$".matches(arg) else {
        fail "unfamiliar generated output suffix"
      }
      extra = arg["extra-filename=".byte_len()..]
      argv += [arg]
    } else if arg.starts_with("--remap-path-prefix=") {
      let value = arg["--remap-path-prefix=".byte_len()..]
      let parts = value.split("=")
      guard parts.len() == 2 and (parts[0] == root.display() or parts[0] == target.display()) else {
        fail f"unfamiliar remap prefix: {arg}"
      }
      let base = if parts[0] == root.display() { "@KIT@/source" } else { "@KIT@/artifacts" }
      guard "@" not in parts[1] else { fail "ambiguous remap destination" }
      argv += [f"--remap-path-prefix={base}={parts[1]}"]
    } else {
      guard "/" not in arg and no_path_flag(arg, previous, expected_features) else {
        fail f"unfamiliar path or compiler option: {arg}"
      }
      argv += [arg]
    }
    previous = arg
  }
  guard input == 1 and out_dirs == 1 and own_target == 1 and crate == 1 and backend_count == 1 and linker_count == 1 else {
    fail "capture is not a single selected native-program compile/link"
  }
  guard argv |> any { |part| part.starts_with("--emit=") and "link" in part } else { fail "capture lacks link emission" }
  guard "opt-level=2" in argv and "codegen-units=64" in argv else { fail "not verification profile" }
  let feature_flags = [arg for arg in argv if arg.starts_with("feature=\"")]
  guard (feature_flags |> sort |> collect) == ([f"feature=\"{name}\"" for name in expected_features] |> sort |> collect) else {
    fail "unexpected build feature set"
  }
  guard "embed-bitcode=no" in argv else { fail "capture lacks native no-LTO library mode" }
  Plan(argv:, output_name: f"native_program{extra}", producer_out: f"{producer_dir}/native_program{extra}")
}

proc trace_ok(trace: Str, crabc: Str, allowed: List[Str]) -> Result[Unit, Error] {
  var inputs: List[Str] = []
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

proc tool_trace(target: Path, product: Path, digest: Str) [fs, error] -> Result[Str, Error] {
  let suffix = ".crabc-link-trace"
  var matches: List[Path] = []
  for item in fs.walk(target, gitignore: false, hidden: true)? {
    continue unless item.kind == "file" and item.name.ends_with(suffix)
    let name = item.path.display()
    let output = fp"{name[..name.byte_len() - suffix.byte_len()]}"
    if output.exists() and hash.sha256(output)?.hex() == digest { matches += [item.path] }
  }
  guard matches.len() == 1 else { fail f"missing or ambiguous matching Crabc trace: {product}" }
  matches[0].read_text()?
}

proc captured_tool(path: Str) [fs, error] -> Result[Tool, Error] {
  let tool = identity(fp"{path}")?
  guard tool.path == path else { fail "compiler capture must name the resolved executable" }
  tool
}

proc stage(args: List[Str]) [fs, process, env, error, io] {
  guard args.len() in [8, 11] else { fail "stage SOURCE TARGET CAPTURE JSONL KIT CRABC BACKEND ENVELOPE_SHA256 [REVISION CRABC_SHA256 CRABC_REVISION]" }
  let root = fp"{args[0]}".resolve()?
  let target = fp"{args[1]}".resolve()?
  let kit = fp"{args[4]}"
  let crabc = fp"{args[5]}".resolve()?
  let backend = captured_tool(args[6])?
  let envelope = args[7]
  let revision = if args.len() == 11 { args[8] } else { historical_revision }
  let crabc_digest = if args.len() == 11 { args[9] } else { historical_crabc_digest }
  let crabc_revision = if args.len() == 11 { args[10] } else { "" }
  guard rx"^[0-9a-f]{40}$".matches(revision) and rx"^[0-9a-f]{64}$".matches(crabc_digest) else { fail "invalid revision or Crabc identity" }
  guard rx"^[0-9a-f]{64}$".matches(envelope) else { fail "missing pinned toolchain envelope digest" }
  cd (root) {
    guard (run.text git rev-parse HEAD).trim() == revision and
      (run.text git status --porcelain --untracked-files=no).trim() == "" else { fail "source revision mismatch" }
  }
  let raw = fp"{args[2]}".read_lines()?
  guard raw.len() > 1 else { fail "missing generated compiler capture" }
  let compiler = captured_tool(raw[0])?
  let linker = identity(process.which("mold")?)?
  let compiler_path = compiler.path
  let compiler_version = run.text $compiler_path -vV
  let sysroot = (run.text $compiler_path --print sysroot).trim()
  let distribution = args.len() == 11
  let expected_features = if distribution { distribution_features } else { historical_features }
  let outputs = cargo_outputs(fp"{args[3]}", root, distribution)?
  fresh(kit)
  for file in [entry, "src/entrypoints/xsh.rs", "src/entrypoints/owned-help.txt", "Cargo.lock",
               "rust-toolchain.toml", "dev/crabc.lock", ".github/tools.lock.json"] {
    copy_file(fp"{root}/{file}", fp"{kit}/source/{file}")
  }
  copy_file(fp"{root}/dev/crabc-linker.sh", fp"{kit}/source/dev/crabc-linker.sh", 0o755)
  for name in ["native-lex", "xsh"] {
    let built_tool = fp"{target}/{triple}/verification/{name}"
    let cargo_tool = fp"{if name == "native-lex" { outputs.native } else { outputs.interpreter }}"
    guard hash.sha256(built_tool)? == hash.sha256(cargo_tool)? else { fail "builder tool differs from Cargo output" }
    let header = run.text readelf -h -lW -dW $built_tool
    guard "X86-64" in header and "DYN " in header and "INTERP" not in header and "(NEEDED)" not in header else {
      fail "producer tool is not a static x86-64 PIE"
    }
    let trace = tool_trace(target, built_tool, hash.sha256(built_tool)?.hex())?
    trace_ok(trace, crabc.display(), [target.display()])?
    fp"{kit}/evidence".mkdir(parents: true)
    fp"{kit}/evidence/{name}.elf.txt".write(header)
    fp"{kit}/evidence/{name}.link-trace.txt".write(trace)
    if name == "xsh" {
      guard (run.text $built_tool --version).trim().ends_with(f"({revision})") else { fail "interpreter revision mismatch" }
      if args.len() == 11 {
        guard rx"^[0-9a-f]{40}$".matches(crabc_revision) else { fail "invalid Crabc revision" }
        let info = (run.text $built_tool --build-info).trim()
        guard info.ends_with(f"({revision}) crabc {crabc_revision} sysroot {crabc_digest}") else { fail "interpreter Crabc build identity mismatch" }
        fp"{kit}/evidence/xsh-build-info.txt".write(info + "\n")
      }
    }
    copy_file(built_tool, fp"{kit}/bin/{name}", 0o755)
  }
  copy_file(fp"{args[2]}", fp"{kit}/evidence/rustc-argv.txt")
  copy_file(fp"{args[3]}", fp"{kit}/evidence/cargo.jsonl")
  let selected = plan(root, target, kit, raw[1..], outputs, crabc, backend, expected_features)?
  let produced = fp"{selected.producer_out}"
  regular(produced)?
  guard hash.sha256(produced)? == hash.sha256(fp"{outputs.program}")? else { fail "captured generated output differs from Cargo output" }
  let producer_header = run.text readelf -h -lW -dW $produced
  guard "X86-64" in producer_header and "DYN " in producer_header and "INTERP" not in producer_header and "(NEEDED)" not in producer_header else {
    fail "producer generated artifact is not a static x86-64 PIE"
  }
  fp"{kit}/evidence/producer-elf.txt".write(producer_header)
  let producer_trace = fp"{produced}.crabc-link-trace".read_text()?
  trace_ok(producer_trace, crabc.display(), [target.display()])?
  fp"{kit}/evidence/producer-link-trace.txt".write(producer_trace)
  let crabc_rows = [member(crabc, fp"{crabc}/{name}")? for name in crabc_files]
  let manifest = Recipe(source_revision: revision, target: triple, profile: "verification",
    features: expected_features.join(","), source_root: root.display(), target_root: target.display(),
    crabc_root: crabc.display(), crabc_archive_sha256: crabc_digest,
    compiler:, backend:, linker:, compiler_version:, sysroot:, envelope:,
    argv: selected.argv, output_name: selected.output_name, producer_output_sha256: hash.sha256(produced)?.hex(),
    members: members(kit)?, crabc: crabc_rows)
  fp"{kit}/manifest.json".write(json.encode(manifest)? + "\n", mode: 0o644)
  print f"manifest_sha256={hash.sha256(fp"{kit}/manifest.json")?.hex()}"
}

proc verified(kit: Path, expected: Str, envelope: Str) [fs, process, env, error] -> Result[Recipe, Error] {
  let manifest_path = fp"{kit}/manifest.json"
  regular(manifest_path)?
  guard hash.sha256(manifest_path)?.hex() == expected else { fail "kit manifest digest mismatch" }
  let manifest = json.read(manifest_path)?.require(Recipe)?
  guard manifest.source_revision == historical_revision and manifest.target == triple and
    manifest.profile == "verification" and manifest.envelope == envelope and
    manifest.crabc_archive_sha256 == historical_crabc_digest and manifest.features == historical_features.join(",") else { fail "kit identity mismatch" }
  guard members(kit, omit_manifest: true)? == manifest.members else { fail "kit member identity mismatch" }
  guard !fp"{manifest.source_root}".exists(follow_symlinks: false) and
    !fp"{manifest.target_root}".exists(follow_symlinks: false) else { fail "producer checkout/build path reachable" }
  for tool in [manifest.compiler, manifest.backend, manifest.linker] {
    guard captured_tool(tool.path)? == tool else { fail "compiler/backend/linker identity mismatch" }
  }
  guard identity(process.which("mold")?)? == manifest.linker else { fail "PATH selects a different linker" }
  let compiler = manifest.compiler.path
  guard (run.text $compiler -vV) == manifest.compiler_version and
    (run.text $compiler --print sysroot).trim() == manifest.sysroot else { fail "toolchain mismatch" }
  let crabc = fp"{manifest.crabc_root}"
  guard [member(crabc, fp"{crabc}/{row.name}")? for row in manifest.crabc] == manifest.crabc else {
    fail "Crabc input mismatch"
  }
  manifest
}

proc replay(args: List[Str]) [fs, process, env, error, io] {
  guard args.len() == 6 else { fail "replay KIT MANIFEST_SHA256 ENVELOPE_SHA256 SCRIPT WORK OUT" }
  let kit = fp"{args[0]}".resolve()?
  let manifest = verified(kit, args[1], args[2])?
  let script = fp"{args[3]}".resolve()?
  regular(script)?
  let work = fp"{args[4]}"
  let out = fp"{args[5]}"
  guard !out.exists(follow_symlinks: false) and !work.exists(follow_symlinks: false) else { fail "refusing existing output/work" }
  fresh(work)
  let pack = fp"{work}/package"
  fresh(pack)
  let objects = fp"{work}/objects"
  fresh(objects)
  let translator = fp"{kit}/bin/native-lex"
  let tool = manifest.compiler.path
  env ({LC_ALL: "C", XSH_PREPARED_CACHE: "off", CARGO_PKG_VERSION: "0.0.1",
        XSH_NATIVE_PROGRAM: pack.display(), XSH_CRABC: manifest.crabc_root,
        FORGE_LTO: "0", FORGE_LAZY_LIBS: "0", FORGE_NO_LLVM_FALLBACK: "1", TMPDIR: work.display()}) {
    let receipt = run.text $translator package $script $pack
    fp"{work}/package.log".write(receipt)
    let command = [tool, @[arg.replace("@KIT@", with: kit.display()).replace("@OUT@", with: objects.display())
                          for arg in manifest.argv]]
    fp"{work}/replay-argv.json".write(json.encode(command)? + "\n")
    let argv = command.require(NonEmpty[Str])?
    run @argv
  }
  let built = fp"{objects}/{manifest.output_name}"
  regular(built)?
  let header = run.text readelf -h -lW -dW $built
  guard "X86-64" in header and "DYN " in header and "INTERP" not in header and "(NEEDED)" not in header else {
    fail "generated artifact is not a static x86-64 PIE"
  }
  fp"{work}/elf.txt".write(header)
  let trace = fp"{built}.crabc-link-trace".read_text()?
  trace_ok(trace, manifest.crabc_root, [f"{kit}/artifacts", work.display()])?
  fp"{work}/link-trace.txt".write(trace)
  # Revalidate immutable kit after actual use; this proof assumes snapshots
  # mounted read-only and explicit isolated toolchain envelope.
  let _ = verified(kit, args[1], args[2])?
  fs.install(built, out, 0o755, parents: true, overwrite: false)
  print f"native-kit proof output={out} sha256={hash.sha256(out)?.hex()}"
}

proc main(...args: List[Str]) [fs, process, env, error, io] {
  guard !args.is_empty() else { fail "expected stage or replay" }
  match args[0] {
    "stage" => { stage(args[1..]) }
    "replay" => { replay(args[1..]) }
    else => { fail "expected stage or replay" }
  }
}
