##! Source-built profiling smoke for an explicitly selected pinned Linux native-program gate.
##! It never dispatches CI, changes a workflow, installs a kit, or times a performance ratchet.

use measure
use native_profile_receipt as validate

const TARGET = "x86_64-unknown-linux-musl"
const PINNED_LINK_FLAGS = "-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol"
const RATE = "500"
const NO_AMBIENT_PROFILE = [
  "GIT_DIR",
  "GIT_WORK_TREE",
  "GIT_INDEX_FILE",
  "GIT_COMMON_DIR",
  "XSH_SOURCE_REVISION",
  "XSH_NATIVE_PROFILE",
  "XSH_NATIVE_PROFILE_MODE",
  "XSH_NATIVE_PROFILE_HZ",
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

proc main(...argv: List[Str]) {
  guard argv.len() == 7 and argv[6] in ["native", "hybrid"] else {
    fail "usage: repo xsht interpreter fixture work revision mode"
  }
  let root = fp"{argv[0]}".resolve()?
  let xsht = fp"{argv[1]}".resolve()?
  let interpreter = fp"{argv[2]}".resolve()?
  let fixture = fp"{argv[3]}".resolve()?
  let work_path = fp"{argv[4]}"
  let revision = argv[5]
  let mode = argv[6]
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
  let target = fp"{work}/target"
  private_dir(target)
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
  let report = fp"{work}/profile.json"
  let overlay: Map[Str] = {
    LC_ALL: "C",
    XSH_SOURCE_ROOT: root.display(),
    CARGO_TARGET_DIR: target.display(),
    RUSTFLAGS: target_flags,
    XSH_PREPARED_CACHE: "off",
    XSH_PROFILE_RATE_HZ: RATE,
    XSH_NATIVE_TEST_DISPATCH: "1",
  }
  let sampling_unset = [name for name in NO_AMBIENT_PROFILE if name != "XSH_NATIVE_TEST_DISPATCH"]
  let sampled = measure.launch([xsht.display(), "profile", "--" + mode, "--quiet", "--json", report.display(), script.display(), "--", "long"],
    fixture, overlay, sampling_unset, 1200s, scratch)?
  let stdout = fp"{work}/sampled.stdout"
  let stderr = fp"{work}/sampled.stderr"
  stdout.write(sampled.stdout)
  stderr.write(sampled.stderr)
  guard sampled.status == 0 and report.exists(follow_symlinks: false) else { fail "native profile collection failed; do not qualify" }
  let translator = fp"{target}/{TARGET}/debug/native-lex"
  let binary = fp"{target}/{TARGET}/profiling/native-program"
  guard translator.exists(follow_symlinks: false) and binary.exists(follow_symlinks: false) else {
    fail "current native wrapper did not create its expected isolated target artifacts"
  }
  for tool in [translator, binary] { verify_static(tool, root, scratch) }
  let translator_hash = measure.sha256_file(translator)?
  let binary_hash = measure.sha256_file(binary)?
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
    translator.display(), binary.display(), fp"{package}/sources".display(), "16777216", RATE])
  clean_checkout(root, revision, scratch)
  guard original_xsht == measure.sha256_file(xsht)? and original_interpreter == measure.sha256_file(interpreter)? and
    original_main == measure.sha256_file(script)? and original_kernels == measure.sha256_file(kernels)? and
    translator_hash == measure.sha256_file(translator)? and binary_hash == measure.sha256_file(binary)? else {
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
    requested_profile_rustflags: target_flags + " -C force-frame-pointers=yes",
    xsht_sha256: original_xsht,
    interpreter_sha256: original_interpreter,
    fixture_main_sha256: original_main,
    fixture_kernels_sha256: original_kernels,
    translator_sha256: translator_hash,
    binary_sha256: binary_hash,
    independent_sources_sha256: measure.sha256_file(fp"{package}/sources")?,
    profile_sha256: measure.sha256_file(report)?,
    stdout_sha256: measure.sha256_file(stdout)?,
    stderr_sha256: measure.sha256_file(stderr)?,
    sample_clock: "elapsed-wall-clock",
  })
}
