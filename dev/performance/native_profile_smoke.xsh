##! Source-built profiling smoke for an explicitly selected pinned Linux native-program gate.
##! It never dispatches CI, changes a workflow, installs a kit, or times a performance ratchet.

use measure
use native_profile_receipt as validate

const TARGET = "x86_64-unknown-linux-musl"
const PINNED_LINK_FLAGS = "-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol"
const RATE = "500"
const LONG_LIMIT = "268435456"
const NO_AMBIENT_PROFILE = [
  "GIT_DIR",
  "GIT_WORK_TREE",
  "GIT_INDEX_FILE",
  "GIT_COMMON_DIR",
  "XSH_SOURCE_REVISION",
  "XSH_NATIVE_PROFILE",
  "XSH_NATIVE_PROFILE_MODE",
  "XSH_NATIVE_PROFILE_HZ",
  "XSH_PROFILE_STAGE_DIR",
  "XSH_PREPARED_CACHE_RECEIPT",
  "XSH_MODULE_PATH",
  "XSH_INTERNAL_TEST_FORCE_FRAMES",
  "XSH_NATIVE_TEST_DISPATCH",
  "XLD_TIMING",
]

proc output(argv: List[Str], root: Path, scratch: Path) -> Result[Str, Error] {
  let result = measure.launch(argv, root, {LC_ALL: "C"}, NO_AMBIENT_PROFILE, 30s, scratch)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"identity command failed: {argv[0]}" }
  (result.stdout as Str).trim()
}

proc clean_checkout(root: Path, revision: Str, scratch: Path) {
  guard revision.byte_len() == 40 and output(["git", "rev-parse", "HEAD"], root, scratch)? == revision and
    output(["git", "status", "--porcelain", "--untracked-files=all"], root, scratch)? == "" else {
    fail "profile smoke needs exact clean source revision"
  }
}

proc verify_static(file: Path, root: Path, scratch: Path) {
  let header = output(["readelf", "-h", "-lW", "-dW", file.display()], root, scratch)?
  guard "X86-64" in header and "INTERP" not in header and "(NEEDED)" not in header else {
    fail f"{file} was not a static native x86-64 executable"
  }
}

proc private_dir(path: Path) {
  guard !path.exists(follow_symlinks: false) else { fail f"work directory already exists: {path}" }
  path.mkdir()
  path.chmod(0o700)
}

proc capture_profile(argv: List[Str], cwd: Path, overlay: Map[Str], unset: List[Str], stdout: Path, stderr: Path) {
  let removal = collect {
    for name in unset {
      yield "-u"
      yield name
    }
  }
  let variables = {name: bytes.from_text(overlay[name]) for name in overlay.keys()}
  let command = process.command_argv(
    "env", ["env", @removal, "--", @argv],
    cwd:, env: variables, stdin: p"/dev/null", stdout:, stderr:, timeout: 1200s,
  )
  let status = process.run(command)?
  guard status.ok else { fail f"native profile wrapper exited {status.shell_code()?}" }
}

proc main(...argv: List[Str]) {
  guard argv.len() == 9 and argv[6] in ["native", "hybrid"] else {
    fail "usage: repo xsht interpreter fixture work revision mode shared-target cargo"
  }
  let root = fp"{argv[0]}".resolve()?
  let xsht = fp"{argv[1]}".resolve()?
  let interpreter = fp"{argv[2]}".resolve()?
  let fixture = fp"{argv[3]}".resolve()?
  let work_path = fp"{argv[4]}"
  let revision = argv[5]
  let mode = argv[6]
  let target = fp"{argv[7]}".resolve()?
  let cargo = fp"{argv[8]}".resolve()?
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" and e"CARGO_BUILD_TARGET"? == TARGET and
    e"FORGE_NO_LLVM_FALLBACK"? == "1" and e"XSH_CODEGEN"? == "forge" and
    e"FORGE_BACKEND"? == "/opt/forge/lib/librustc_codegen_forge.so" else { fail "wrong pinned profile qualification host/backend" }
  let target_flags = e"CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"?
  let target_linker = e"CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER"?
  guard target_flags == PINNED_LINK_FLAGS and target_linker == "rust-lld" else { fail "unexpected pinned profile linker settings" }
  if let Ok(_) = e"CARGO_ENCODED_RUSTFLAGS" { fail "encoded Cargo flags would supersede the pinned profile flags" }
  let inherited_generic_flags = e"RUSTFLAGS" ?? ""
  guard inherited_generic_flags == "" or inherited_generic_flags == target_flags else { fail "unexpected inherited generic Cargo flags" }
  private_dir(work_path)
  let work = work_path.resolve()?
  let scratch = fp"{work}/scratch"
  private_dir(scratch)
  guard fs.stat(target, follow_symlinks: false)?.kind == "dir" else { fail "missing owned shared profile target" }
  clean_checkout(root, revision, scratch)
  let version_suffix = f"({revision})"
  for tool in [xsht, interpreter] {
    verify_static(tool, root, scratch)
    guard output([tool.display(), "--version"], root, scratch)?.ends_with(version_suffix) else {
      fail "profile wrapper or reference interpreter mismatches clean tested revision"
    }
  }
  let original_xsht = measure.sha256_file(xsht)?
  let original_interpreter = measure.sha256_file(interpreter)?
  let cargo_hash = measure.sha256_file(cargo)?
  let cargo_version = output([cargo.display(), "--version"], root, scratch)?
  let rustc = fp"{cargo.parent()}/rustc".resolve()?
  let rustc_hash = measure.sha256_file(rustc)?
  let rustc_version = output([rustc.display(), "-vV"], root, scratch)?
  let linker = process.which(target_linker)?.resolve()?
  let linker_hash = measure.sha256_file(linker)?
  if let Ok(existing) = e"RUSTC" {
    guard existing == "" or existing == rustc.display() else { fail "unexpected inherited Rust compiler" }
  }
  for name in ["RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"] {
    guard (env.get(name) ?? "") == "" else { fail f"unexpected inherited compiler wrapper: {name}" }
  }
  let script = fp"{fixture}/main.xsh"
  let kernels = fp"{fixture}/kernels.xsh"
  let original_main = measure.sha256_file(script)?
  let original_kernels = measure.sha256_file(kernels)?
  let plain = measure.launch([interpreter.display(), script.display(), "--", "short"], fixture,
    {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}, NO_AMBIENT_PROFILE, 60s, scratch)?
  fp"{work}/reference.stdout".write(plain.stdout)
  fp"{work}/reference.stderr".write(plain.stderr)
  guard plain.status == 0 and plain.stdout as Str == "130560\n523779\n" and plain.stderr.is_empty() else {
    fail "current exact interpreter did not match the short closed-form reference"
  }
  let cache_identity = validate.CacheIdentity(
    revision:,
    target: TARGET,
    xsht_sha256: original_xsht,
    interpreter_sha256: original_interpreter,
    fixture_main_sha256: original_main,
    fixture_kernels_sha256: original_kernels,
    cargo_sha256: cargo_hash,
    cargo_version:,
    rustc_sha256: rustc_hash,
    rustc_version:,
    linker_sha256: linker_hash,
    rustflags: target_flags,
    build_profile: "profiling",
    profiling_rustflags: target_flags + " -C force-frame-pointers=yes",
  )
  validate.verify_cache(target, cache_identity)
  let cache_receipt = fp"{target}/qualification-cache-identity.json"
  let cache_receipt_sha256 = measure.sha256_file(cache_receipt)?
  let report = fp"{work}/profile.json"
  measure.write_json(fp"{work}/attempt.json", {
    status: "attempted-not-qualified",
    mode,
    revision,
    cache_identity,
    cache_receipt_sha256,
    shared_target: target.display(),
    stage_directory: fp"{work}/stages".display(),
    sample_rate_hz: RATE,
    input: "long",
    input_limit: LONG_LIMIT,
  })
  let overlay: Map[Str] = {
    LC_ALL: "C",
    XSH_SOURCE_ROOT: root.display(),
    CARGO_TARGET_DIR: target.display(),
    CARGO: cargo.display(),
    RUSTC: rustc.display(),
    RUSTFLAGS: target_flags,
    XSH_PREPARED_CACHE: "off",
    XSH_PROFILE_RATE_HZ: RATE,
    XSH_PROFILE_STAGE_DIR: fp"{work}/stages".display(),
    XSH_NATIVE_TEST_DISPATCH: "1",
  }
  let sampling_unset = [name for name in NO_AMBIENT_PROFILE if name not in ["XSH_NATIVE_TEST_DISPATCH", "XSH_PROFILE_STAGE_DIR"]]
  let stdout = fp"{work}/sampled.stdout"
  let stderr = fp"{work}/sampled.stderr"
  capture_profile([xsht.display(), "profile", "--" + mode, "--quiet", "--json", report.display(), script.display(), "--", "long"],
    fixture, overlay, sampling_unset, stdout, stderr)
  guard report.exists(follow_symlinks: false) else { fail "native profile collection produced no report" }
  let translator = fp"{target}/{TARGET}/profiling/native-lex"
  let binary = fp"{target}/{TARGET}/profiling/native-program"
  guard translator.exists(follow_symlinks: false) and binary.exists(follow_symlinks: false) else {
    fail "current native wrapper did not create its expected isolated target artifacts"
  }
  for tool in [translator, binary] { verify_static(tool, root, scratch) }
  let translator_hash = measure.sha256_file(translator)?
  let binary_hash = measure.sha256_file(binary)?
  # A later mode may reuse the same exact build cache and replace its generated
  # program. Retain this mode's observed artifact bytes before any next build.
  let snapshot = fp"{work}/artifacts"
  private_dir(snapshot)
  let translator_snapshot = fp"{snapshot}/native-lex"
  let binary_snapshot = fp"{snapshot}/native-program"
  translator.copy(to: translator_snapshot)
  binary.copy(to: binary_snapshot)
  guard translator_hash == measure.sha256_file(translator_snapshot)? and binary_hash == measure.sha256_file(binary_snapshot)? else {
    fail "profile artifact snapshot differs from the run's actual binary"
  }
  let package = fp"{work}/independent-package"
  private_dir(package)
  let hybrid_args: List[Str] = if mode == "hybrid" { ["--hybrid"] } else { [] }
  let package_args = [translator.display(), "package", @hybrid_args, script.display(), package.display()]
  let packaged = measure.launch(package_args, fixture, overlay, NO_AMBIENT_PROFILE, 180s, scratch)?
  fp"{work}/independent-package.stdout".write(packaged.stdout)
  fp"{work}/independent-package.stderr".write(packaged.stderr)
  guard packaged.status == 0 and fp"{package}/sources".exists(follow_symlinks: false) else {
    fail "independent package source bundle could not be observed"
  }
  validate.validate_files([report.display(), stdout.display(), stderr.display(), revision, mode,
    translator.display(), binary.display(), fp"{package}/sources".display(), LONG_LIMIT, RATE])
  validate.validate_stages(fp"{work}/stages")
  clean_checkout(root, revision, scratch)
  guard original_xsht == measure.sha256_file(xsht)? and original_interpreter == measure.sha256_file(interpreter)? and
    original_main == measure.sha256_file(script)? and original_kernels == measure.sha256_file(kernels)? and
    translator_hash == measure.sha256_file(translator)? and binary_hash == measure.sha256_file(binary)? and
    cargo_hash == measure.sha256_file(cargo)? and rustc_hash == measure.sha256_file(rustc)? and
    linker_hash == measure.sha256_file(linker)? and cache_receipt_sha256 == measure.sha256_file(cache_receipt)? else {
    fail "profile smoke identities changed during the run"
  }
  measure.write_json(fp"{work}/identity.json", {
    revision,
    mode,
    target: TARGET,
    target_linker,
    target_rustflags: target_flags,
    inherited_generic_rustflags: inherited_generic_flags,
    cargo_encoded_rustflags_present: false,
    build_profile: "profiling",
    requested_profile_rustflags: target_flags + " -C force-frame-pointers=yes",
    xsht_sha256: original_xsht,
    interpreter_sha256: original_interpreter,
    fixture_main_sha256: original_main,
    fixture_kernels_sha256: original_kernels,
    translator_sha256: translator_hash,
    binary_sha256: binary_hash,
    independent_sources_sha256: measure.sha256_file(fp"{package}/sources")?,
    profile_sha256: measure.sha256_file(report)?,
    stages_sha256: measure.sha256_file(fp"{work}/stages/stages.tsv")?,
    cargo_sha256: cargo_hash,
    cargo_version,
    shared_target: target.display(),
    cache_receipt_sha256,
    rustc_sha256: rustc_hash,
    linker_sha256: linker_hash,
    stdout_sha256: measure.sha256_file(stdout)?,
    stderr_sha256: measure.sha256_file(stderr)?,
    input_limit: LONG_LIMIT,
    sample_clock: "elapsed-wall-clock",
  })
}
