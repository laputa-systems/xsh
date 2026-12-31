##! Revision-bound runtime kit producer. Run only in an independently pinned native
##! toolchain environment. The historical proof uses the same build and capture path.
use libc
use targets

const historical_revision = "1686b0f62c31e0207204fd186e3462ca664cea28"
const triple = "x86_64-unknown-linux-musl"
const historical_features = "native-lex,allocator-bun,net,ssh,tools"
const historical_crabc_sha = "2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888"
type CrabcEnv = {XSH_CRABC: Str, XSH_CRABC_COMMIT: Str, XSH_CRABC_SYSROOT_SHA256: Str, CARGO_UNSTABLE_TARGET_APPLIES_TO_HOST: Str, CARGO_TARGET_APPLIES_TO_HOST: Str,
  CARGO_UNSTABLE_HOST_CONFIG: Str, CARGO_HOST_LINKER: Str, CFLAGS_x86_64_unknown_linux_musl: Str,
  CC_x86_64_unknown_linux_musl: Str, CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: Str,
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: Str}

proc child(tool: Path, args: List[Str], root: Path, work: Path, name: Str) [fs, process, error] {
  let command = process.command_argv(tool.display(), [tool.display(), @args], cwd: root,
    stdout: fp"{work}/{name}.stdout", stderr: fp"{work}/{name}.stderr", timeout: 1800s)
  let result = process.run(command)?
  guard result.ok else { fail f"{name} failed; preserve its raw receipts" }
}

proc fresh(path: Path) [fs, error] {
  guard !path.exists(follow_symlinks: false) and path.parent().resolve()? == path.parent() else {
    fail "expected absent work path with canonical parent"
  }
  path.mkdir()
  path.chmod(0o700)
}

proc main(...args: List[Str]) [fs, process, env, error, io] {
  guard args.len() in [10, 14] else {
    fail "SOURCE WORK CRABC_ROOT CRABC_ARCHIVE PROOF_DIR FORGE BACKEND BOOTSTRAP ENVELOPE_SHA256 HOST_LINKER [REVISION CRABC_SHA256 CRABC_SIZE CRABC_REVISION]"
  }
  let root = fp"{args[0]}".resolve()?
  let work = fp"{args[1]}"
  let crabc = fp"{args[2]}".resolve()?
  let archive = fp"{args[3]}"
  let proof = fp"{args[4]}".resolve()?
  let forge = fp"{args[5]}".resolve()?
  let backend = fp"{args[6]}".resolve()?
  let bootstrap = fp"{args[7]}".resolve()?
  let envelope = args[8]
  let host_linker = fp"{args[9]}".resolve()?
  let distribution_mode = args.len() == 14
  let revision = if distribution_mode { args[10] } else { historical_revision }
  let crabc_sha = if distribution_mode { args[11] } else { historical_crabc_sha }
  let crabc_size = if distribution_mode { args[12].parse_int() ?? 0 } else { 2000916 }
  let crabc_revision = if distribution_mode { args[13] } else { "" }
  guard rx"^[0-9a-f]{40}$".matches(revision) and rx"^[0-9a-f]{64}$".matches(crabc_sha) and crabc_size > 0 and
    (!distribution_mode or rx"^[0-9a-f]{40}$".matches(crabc_revision)) else {
    fail "invalid revision or Crabc identity"
  }
  guard rx"^[0-9a-f]{64}$".matches(envelope) and fs.stat(archive, follow_symlinks: false)?.kind == "file" and
    archive.resolve()? == archive and fs.stat(archive)?.size == crabc_size and hash.sha256(archive)?.hex() == crabc_sha else {
    fail "missing locked toolchain envelope or Crabc archive"
  }
  guard !crabc.display().starts_with(f"{root}/") and !crabc.display().starts_with(f"{work}/") else {
    fail "Crabc product must belong to the separate pinned toolchain environment"
  }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" else { fail "producer target is Linux x86_64 only" }
  cd (root) {
    guard (run.text git rev-parse HEAD).trim() == revision and
      (run.text git status --porcelain --untracked-files=all).trim() == "" else { fail "producer source must be pristine" }
  }
  # A parent pinned host must have verified the extraction and supplied the
  # exact toolchain identities; the driver has no substitute download route.
  for name in ["RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_BUILD_DIR"] {
    guard env.get_or(name, "")? == "" else { fail f"unapproved inherited {name}" }
  }
  fresh(work)
  let target = fp"{work}/target"
  fresh(target)
  let temporary = fp"{target}/tmp"
  fresh(temporary)
  let store = fp"{work}/forge-store"
  fresh(store)
  let capture = fp"{work}/generated-rustc.txt"
  let wrapper = fp"{work}/capture-rustc"
  fs.install(fp"{proof}/capture-rustc.sh", wrapper, 0o755)
  # A trivial Int expression may use the interpreter's scalar-plan route,
  # even when admitted by the translator. Distribution requires a named real
  # native entry, so reuse the existing qualified loop smoke as the probe.
  let probe = if distribution_mode { fp"{proof}/distribution-smoke.xsh" } else { fp"{proof}/probe.xsh" }
  let oracle = if distribution_mode { b"70\n" } else { b"6\n" }
  let package = fp"{work}/probe-package"
  fresh(package)
  let policy = targets.resolve(triple)?
  let distribution = targets.distribution_env(policy, "", "", "27.0")?
  let sysroot_identity: libc.SysrootIdentity? = if distribution_mode {
    let locked = libc.pin(root, triple)?
    guard locked.revision == crabc_revision and locked.sha256 == crabc_sha and locked.size == crabc_size else { fail "Crabc arguments disagree with selected source lock" }
    libc.SysrootIdentity(commit: crabc_revision, sha256: crabc_sha)
  } else { null }
  let selected = libc.crabc_environment(policy, distribution, crabc.display(), root.display(), host_linker.display(), sysroot_identity)?
  # The verification distribution must match dev/native.xsh's source-Cargo
  # feature set, including default/native-tests. The historical proof remains frozen.
  let feature_flags = if distribution_mode { ["--features", "native-lex"] } else {
    ["--no-default-features", "--features", historical_features]
  }
  let common = ["build", "--locked", "--profile", "verification", "-Z", "build-std=std",
                "-Z", "build-std-features=optimize_for_size", "--target", triple, "-p", "xsh",
                @feature_flags, "--bin", "native-lex", "--bin", "xsh",
                "--message-format=json"]
  let overlay = selected.require(CrabcEnv)?
  env (overlay) {
    env ({CARGO_TARGET_DIR: target.display(), CARGO_INCREMENTAL: "0", TARGET: triple, RUSTC_WORKSPACE_WRAPPER: wrapper.display(),
          XSH_KIT_CAPTURE: capture.display(), XSH_SOURCE_REVISION: revision, XSH_SOURCE_DIRTY: "",
          FORGE_NO_LLVM_FALLBACK: "1", FORGE_BACKEND: backend.display(), FORGE_STORE: store.display(),
          FORGE_TURBO: "0", FORGE_LTO: "0", FORGE_LAZY_LIBS: "0", FORGE_CGU_CACHE: "0", FORGE_FAST_NOOP: "0",
          FORGE_STORE_INCREMENTAL: "0", XSH_PREPARED_CACHE: "off", TMPDIR: temporary.display(), LC_ALL: "C"}) {
      child(forge, [@common, "--lib"], root, work, "runtime-build")
      let translator = fp"{target}/{triple}/verification/native-lex"
      child(translator, ["package", probe.display(), package.display()], root, work, "probe-package")
      env ({XSH_NATIVE_PROGRAM: package.display()}) {
        child(forge, [@common, "--bin", "native-program"], root, work, "generated-build")
      }
      child(fp"{target}/{triple}/verification/native-program", [], root, work, "probe-native")
      if distribution_mode {
        env ({XSH_NATIVE_TEST_DISPATCH: "1"}) {
          child(fp"{target}/{triple}/verification/native-program", [], root, work, "probe-dispatch")
        }
        let named = fp"{work}/probe-dispatch.stderr".read_lines()? |> any { |line|
          let columns = line.split("\t")
          columns.len() == 3 and columns[0] == "xsh-native-dispatch" and rx"^[0-9]+$".matches(columns[1]) and
            (columns[2] == "sum" or columns[2].ends_with(".sum") or columns[2].ends_with("::sum"))
        }
        guard fp"{work}/probe-dispatch.stdout".read_bytes()? == oracle and named else { fail "producer probe lacks named native dispatch" }
      }
      child(fp"{target}/{triple}/verification/xsh", [probe.display()], root, work, "probe-interpreted")
      for name in ["probe-native", "probe-interpreted"] {
        guard fp"{work}/{name}.stdout".read_bytes()? == oracle and fp"{work}/{name}.stderr".read_bytes()? == b"" else {
          fail "producer probe differs from independent oracle"
        }
      }
    }
  }
  let kit = fp"{work}/kit"
  let stage_pin = if distribution_mode { [revision, crabc_sha, crabc_revision] } else { [] }
  child(bootstrap, [fp"{proof}/kit.xsh".display(), "--", "stage", root.display(), target.display(),
    capture.display(), fp"{work}/generated-build.stdout".display(), kit.display(), crabc.display(),
    backend.display(), envelope, @stage_pin], work, work, "stage")
  print f"staged kit: {kit}; source_revision={revision}, no release or consumer run"
}
