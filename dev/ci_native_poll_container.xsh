##! One opt-in native-poll qualification, inside the existing pinned Linux Forge container.
use ci_native_program_container as qualification
use performance.measure

const FORGE = "/opt/forge/bin/forge"
const X86_TARGET = "x86_64-unknown-linux-musl"
const ARM_TARGET = "aarch64-unknown-linux-musl"
const XSH = "/opt/xsh/xsh"
const BASE_ENV: Map[Str] = {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}
const PINS = ["Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml", ".github/tools.lock.json",
  ".github/forge.env", "Dockerfile.test", "dev/images.lock", "dev/bootstrap/xsh-runtime.lock"]

type PackageHashes = {image: Str, sources: Str, generated: Str}
type Product = {native: Path, interpreter: Path, package: PackageHashes}

proc checked(argv: List[Str], cwd: Path, work: Path, receipt: Path, timeout: Duration) [fs, process, env, time, error] -> Result[measure.Launch, Error] {
  let result = measure.launch(argv, cwd, BASE_ENV, [], timeout, work)?
  receipt.write(bytes.concat([result.stdout, result.stderr]))
  guard result.status == 0 else { fail f"{argv[0]} exited {result.status}; see {receipt}" }
  result
}

proc output(argv: List[Str], cwd: Path, work: Path) [fs, process, env, time, error] -> Result[Str, Error] {
  let result = measure.launch(argv, cwd, BASE_ENV, [], 30s, work)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"{argv[0]} identity check failed" }
  (result.stdout as Str).trim()
}

proc verify_tree(root: Path, revision: Str, work: Path) [fs, process, env, time, error] {
  guard revision.byte_len() == 40 and output(["git", "rev-parse", "HEAD"], root, work)? == revision and
    output(["git", "status", "--porcelain", "--untracked-files=no"], root, work)? == "" else {
    fail "qualification requires exact clean revision-bound source"
  }
}

proc package_hashes(root: Path, fixture: Path) [fs, error] -> Result[PackageHashes, Error] {
  let package = fp"{root}/.work/native/{fixture.with_ext("").name()}"
  Ok(PackageHashes(image: measure.sha256_file(fp"{package}/image")?, sources: measure.sha256_file(fp"{package}/sources")?,
      generated: measure.sha256_file(fp"{package}/compiled.rs")?))
}

proc build_arm(root: Path, revision: Str, fixture: Path, work: Path, candidate: Bool, target: Str, gate: Path) [fs, process, env, time, error, io] -> Result[Product, Error] {
  work.mkdir()
  work.chmod(0o755)
  defer { qualification.publish_evidence(work) }
  verify_tree(root, revision, work)
  let target_dir = fp"{work}/target"
  let proof = fp"{work}/qualify-interruptions"
  let native = fp"{work}/polling"
  let interpreter = fp"{target_dir}/{target}/verification/xsh"
  let builder = fp"{target_dir}/{target}/verification/native-lex"
  let cargo = process.which("cargo")?
  env ({CARGO_TARGET_DIR: target_dir.display(), XSH_SOURCE_REVISION: revision, XSH_PREPARED_CACHE: "off"}) {
    let built = measure.launch([FORGE, "build", "--locked", "--profile", "verification", "--target", target, "-p", "xsh",
      "--features", "native-lex", "--lib", "--bin", "native-lex", "--bin", "xsh", "--message-format=json"], root, BASE_ENV, [], 1800s, work)?
    fp"{work}/native-cargo.jsonl".write(built.stdout)
    fp"{work}/forge-build.stderr".write(built.stderr)
    guard built.status == 0 else { fail "pinned Forge runtime build failed" }
    guard output([interpreter.display(), "--version"], root, work)?.ends_with(f"({revision})") else {
      fail "interpreter revision differs from its clean source tree"
    }
    let differential = checked([builder.display(), "compare"], root, work, fp"{work}/native-compare.txt", 180s)?
    guard differential.stderr.is_empty() and (differential.stdout as Str).trim().ends_with(" 0 differ") else {
      fail "matched native-lex differential failed"
    }
    if candidate {
      let test_log = checked([FORGE, "test", "--locked", "--profile", "verification", "--target", target, "-p", "xsh", "--features", "native-lex", "--lib",
        "interruption_checkpoint_tests", "--", "--test-threads=1"], root, work, fp"{work}/checkpoint-tests.txt", 1800s)?
      let text = test_log.stdout as Str
      guard "3 passed; 0 failed" in text and "abandonment_precedes_due_deadline_at_the_checkpoint_span ... ok" in text and
        "deadline_precedes_test_cancel_and_force_aborts_cleanup ... ok" in text and
        "recorded_signal_retains_shutdown_status_and_allows_normal_cleanup ... ok" in text else {
        fail "did not execute all three named checkpoint regressions"
      }
    }
    proof.mkdir()
    proof.chmod(0o700)
    let _ = checked([XSH, gate.display(), "--", "correctness", "--scope", "interruptions",
      "--repo", root.display(), "--work", proof.display(), "--interpreter", interpreter.display(), "--cargo", cargo.display(), "--target", target],
      root, work, fp"{work}/interruptions.txt", 1800s)?
    let log = checked([cargo.display(), "dev", "native", fixture.display(), "--out", native.display()],
      root, work, fp"{work}/polling.build.log", 900s)?
    guard "compiled:" in log.stdout as Str else { fail "missing actual native builder coverage receipt" }
    let code = fp"{root}/.work/native/{fixture.with_ext("").name()}/compiled.rs".read_text()?
    guard "polling_spin" in code and ([line for line in code.lines() if "while" in line and "rt.poll_while(" in line] |> count()) == 1 else {
      fail "generated native loop does not show the expected checkpoint on its backedge"
    }
    fp"{work}/polling.compiled.rs".write(code)
    measure.write_json(fp"{work}/size.json", {native_bytes: native.metadata()?.size, interpreter_bytes: interpreter.metadata()?.size})
    measure.write_json(fp"{work}/runtime-identity.json", {revision: revision, target: target, profile: "verification",
      rustc: output(["rustc", "-vV"], root, work)?, cargo_sha256: measure.sha256_file(cargo)?,
      package: package_hashes(root, fixture)?, fixture_sha256: measure.sha256_file(fixture)?,
      native_sha256: measure.sha256_file(native)?, interpreter_sha256: measure.sha256_file(interpreter)?,
      builder_sha256: measure.sha256_file(builder)?, forge_sha256: measure.sha256_file(p"/opt/forge/bin/forge")?,
      forge_backend_sha256: measure.sha256_file(fp"{env.get("FORGE_BACKEND")?}")?})
  }
  verify_tree(root, revision, work)
  Product(native:, interpreter:, package: package_hashes(root, fixture)?)
}

proc expose_measurements(directory: Path) [fs, error] {
  if directory.exists(follow_symlinks: false) and fs.stat(directory, follow_symlinks: false)?.kind == "dir" {
    directory.chmod(0o755)
    for entry in fs.children(directory)? {
      if entry.kind == "file" and (entry.name.ends_with(".json") or entry.name.ends_with(".txt")) {
        entry.path.chmod(0o644)
      }
    }
  }
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  guard args.len() == 1 and args[0] in [X86_TARGET, ARM_TARGET] else { fail "expected a pinned native Linux musl target" }
  let target = args[0]
  let host = system.uname()?
  let machine = if target == ARM_TARGET { "aarch64" } else { "x86_64" }
  guard host.sysname == "Linux" and host.machine == machine else { fail "native polling must run on the exact target host" }
  let revisions = [env.get("XSH_NATIVE_POLL_BASE")?, env.get("XSH_SOURCE_REVISION")?]
  guard env.get("FORGE_NO_LLVM_FALLBACK")? == "1" and env.get("XSH_CODEGEN")? == "forge" and env.get("CARGO_BUILD_TARGET")? == target and env.get("TARGET")? == target and
    env.get("FORGE_BACKEND")? == "/opt/forge/lib/librustc_codegen_forge.so" else { fail "expected pinned strict Forge test container" }
  let current = fs.cwd()?
  let work = fp"{current}/.work/native-poll"
  work.mkdir()
  verify_tree(current, revisions[1], work)
  guard output(["git", "show", "-s", "--format=%P", "HEAD"], current, work)?.split(" ")[0] == revisions[0] else { fail "candidate is not the exact event merge with that base" }
  let _ = checked(["git", "diff", "--exit-code", revisions[0], revisions[1], "--", @PINS], current, work, fp"{work}/pin-diff.txt", 30s)?
  let change = output(["git", "diff", "--name-only", revisions[0], revisions[1]], current, work)?
  let permitted = [".github/workflows/native-lex.yml", ".github/workflows/native-poll-product.yml", "dev/ci_container.xsh", "dev/ci_native_poll.xsh",
    "dev/ci_native_poll_container.xsh", "dev/ci_native_program.xsh", "dev/ci_poll_product_control.xsh", "dev/fixtures/native-program/polling.xsh", "dev/tests/test-ci-container.xsh",
    "dev/tests/test-native-poll-measure.xsh", "src/runtime/eval.rs", "src/source.rs"] |> sort
  guard (change.lines() |> sort) == permitted else { fail "matched candidate contains changes outside the exact polling patch and isolated qualification" }
  fp"{work}/product-diff.txt".write(change)

  let base = fp"{work}/base-source"
  guard !base.exists(follow_symlinks: false) else { fail "baseline worktree must be fresh" }
  let _ = checked(["git", "worktree", "add", "--detach", base.display(), revisions[0]], current, work, fp"{work}/base-checkout.log", 300s)?
  let fixture = fp"{current}/dev/fixtures/native-program/polling.xsh"
  # The same candidate qualification driver exercises each product against its
  # own clean sources without rewriting the baseline's tracked harness.
  let gate = fp"{current}/dev/ci_native_program.xsh"
  let before = build_arm(base, revisions[0], fixture, fp"{work}/baseline", false, target, gate)?
  let after = build_arm(current, revisions[1], fixture, fp"{work}/candidate", true, target, gate)?
  guard before.package == after.package else {
    fail "matched polling programs did not carry identical image, source and generated code"
  }
  measure.write_json(fp"{work}/matched-packages.json", {baseline: before.package, candidate: after.package})
  let affinity = process.affinity()?
  guard !affinity.is_empty() else { fail "no CPU for the matched polling comparison" }
  let results = fp"{work}/measure"
  defer { expose_measurements(results) }
  let command = [process.which("taskset")?.display(), "-c", f"{affinity[0]}", XSH,
    fp"{current}/dev/ci_native_poll.xsh".display(), "--", before.native.display(), after.native.display(),
    before.interpreter.display(), after.interpreter.display(), fixture.display(), results.display(), @revisions, target]
  let _ = checked(command, current, work, fp"{work}/measurement.log", 1800s)?
  verify_tree(current, revisions[1], work)
  verify_tree(base, revisions[0], work)
}
