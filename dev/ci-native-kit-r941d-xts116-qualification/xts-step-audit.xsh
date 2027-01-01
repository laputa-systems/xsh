##! Independently archive actual per-step bytes and phase receipts for the one exact output-size-v1 row.
##! The unmodified XTS consumers.xsh canonical report is a separate mandatory gate.
##! This script performs one same-kit build, unchanged rebuild and five actual modes per step;
##! all timing values are descriptive only. Acquisition is handled by the outer job.

use dev.perf.native_acceptance_receipts as receipts

const ROWS = ["xts-emit-project"]
const MODES = ["interpreted", "plain-native", "trusted", "full", "oracle"]
const BASELINE_SHA = "932a43ad63eb190ce3faa85d15e3f64737970c01f4555df9af0c00cadd3e9845"
const ROOT = p"/consumer-xts"
const OUTPUT_ROOT = p"/consumer-xts/.work/tmp/perf/out"
const EVIDENCE = p"/consumer/step-evidence"
const WORK = p"/consumer/step-work"
const PLAN = p"/consumer/plan.json"
const BOOTSTRAP = p"/consumer-xts/.work/tools/xsh"
const ART_ROOTS: Map[Str] = {}
type Artifact = {name: Str, sha256: Str, bytes: Int}
type Baseline = {id: Str, commands: List[List[Str]], inputs: Map[Str], exit_status: Int,
  stdout_sha256: Str, stdout_bytes: Int, stderr_sha256: Str, stderr_bytes: Int, artifacts: List[Artifact]}
type Install = {path: Str, identity: receipts.Identity, archive_sha256: Str, manifest_sha256: Str, acquisition: Str, installation: Str}
type Capture = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, cpu_ns: Int, max_rss_bytes: Int}
type ByteDigest = {bytes: Int, sha256: Str}
type Prepared = {receipt: Str, version: Int, pid: Int, policy: Str, phases: receipts.Phases}
type Observation = {stdout: Bytes, stderr: Bytes, artifacts: List[Artifact]}

# The installer adapter follows the same existing XTS legacy Plan contract.
const INSTALLER = """
use native_kit
use native_kit_install
type Request = {expected: native_kit.Identity, pin_file: Str, archive_cache: Str, installed_cache: Str, offline: Bool}
let req = json.read(fp"{args[0]}")?.require(Request)?
let pin = json.read(fp"{req.pin_file}")?.require(native_kit.Pin)?
let installed = native_kit_install.acquire_installed(pin, req.expected, fp"{req.archive_cache}", fp"{req.installed_cache}", req.offline)?
print (json.encode({path: installed.path.display(), identity: installed.identity, archive_sha256: installed.archive_sha256,
  manifest_sha256: installed.manifest_sha256, acquisition: installed.acquisition, installation: installed.installation})?)
"""

pure digest(data: Bytes) -> ByteDigest {
  {bytes: data.len(), sha256: data.sha256().hex()}
}

proc write_json(path: Path, value: Any) {
  path.write(json.encode(value)? + "\n")
}

proc fresh(dir: Path) {
  guard !dir.exists(follow_symlinks: false) else { fail f"step receipt directory already exists: {dir}" }
  dir.mkdir()
}

proc capture(dir: Path, argv: List[Str], environment: List[Str], cwd: Path, timeout: Duration) -> Result[Capture, Error] {
  fresh(dir)
  let command = (environment + argv).require(NonEmpty[Str])?
  let started = time.monotonic()?
  let result = cd (cwd) { run.capture --bytes --timeout=timeout @command }
  let elapsed = time.monotonic()? - started
  let status = result.status.exit_code() ?? -1
  guard result.stdout.len() <= 16MiB and result.stderr.len() <= 16MiB else { fail "oversized actual process output" }
  fp"{dir}/stdout".write(result.stdout)
  fp"{dir}/stderr".write(result.stderr)
  # Keep raw bytes before querying optional usage.
  write_json(fp"{dir}/process.json", {argv, environment, cwd: cwd.display(), status,
    stdout: digest(result.stdout), stderr: digest(result.stderr), wall_ns: elapsed})
  let usage = result.status.usage()?
  Capture(status:, stdout: result.stdout, stderr: result.stderr, wall_ns: elapsed,
    cpu_ns: usage.user_ns + usage.system_ns, max_rss_bytes: usage.max_rss_bytes)
}

proc check_inputs(row: Baseline) {
  for name in row.inputs.keys() {
    guard name.starts_with("tests/project/") and !(".." in name.split("/")) else { fail "unexpected source input namespace" }
    let file = fp"{ROOT}/{name}"
    guard fs.stat(file, follow_symlinks: false)?.kind == "file" and
      hash.sha256(file)?.hex() == row.inputs[name] else { fail f"frozen baseline input differs: {name}" }
  }
}

proc stage(row: Baseline) {
  # This is the exact, disposable nested mount used by the canonical consumer; no tracked source is writable.
  OUTPUT_ROOT.remove()
  OUTPUT_ROOT.mkdir()
  guard row.id == "xts-emit-project" else { fail "unexpected one-row stage" }
}

proc snapshot_artifacts(row: Baseline, directory: Path) -> Result[List[Artifact], Error] {
  let destination = directory / "artifacts"
  fresh(destination)
  if row.id not in ART_ROOTS { return Ok([]) }
  let root = fp"{OUTPUT_ROOT}/{ART_ROOTS[row.id]}"
  guard root.resolve()? == root and fs.stat(root, follow_symlinks: false)?.kind == "dir" else { fail "invalid row artifact root" }
  let items: List[Artifact] = collect {
    for file in root.glob("**/*")? {
      let kind = fs.stat(file, follow_symlinks: false)?.kind
      guard file.resolve()? == file and kind in ["file", "dir"] else { fail "nonregular output artifact" }
      if kind == "file" {
        let name = f"{file.strip_prefix(root)?}"
        guard name != "" and !name.starts_with("/") and !(".." in name.split("/")) else { fail "invalid output artifact name" }
        let bytes = file.read_bytes()?
        guard bytes.len() <= 16MiB else { fail "oversized bounded audit artifact" }
        let copy = fp"{destination}/{name}"
        copy.parent().mkdir()
        guard !copy.exists(follow_symlinks: false) else { fail "duplicate output artifact" }
        copy.write(bytes)
        yield Artifact(name:, sha256: bytes.sha256().hex(), bytes: bytes.len())
      }
    }
  }
  items |> sort-by .name
}

proc audit_row(row: Baseline, output: Path, interpreter: Path, run_env: List[Str]) {
  check_inputs(row)
  guard row.exit_status == 0 and !row.commands.is_empty() else { fail "invalid baseline row" }
  let row_dir = EVIDENCE / row.id
  fresh(row_dir)
  var ordinary: List[Observation] = []
  var trusted: List[List[Str]] = []
  for mode in MODES {
    stage(row)
    let mode_dir = row_dir / mode
    fresh(mode_dir)
    var stdout: Bytes = b""
    var stderr: Bytes = b""
    var artifacts: List[Artifact] = []
    for index in range(row.commands.len()) {
      let command = row.commands[index]
      guard command[..3] == ["xsh", "src/xts.xsh", "--"] and command.len() > 3 else { fail "baseline command changed" }
      let step = command[3..]
      let step_dir = fp"{mode_dir}/{index}"
      let prepared = fp"{step_dir}/prepared.json"
      let diagnostic = mode in ["trusted", "full", "oracle"]
      let environment = if diagnostic {
        [@run_env, "XSH_NATIVE_TEST_DISPATCH=1", f"XSH_PREPARED_CACHE_RECEIPT={prepared}",
          if mode == "full" { "XSH_PREPARED_CACHE_VERIFY=full" } else { "XSH_PREPARED_CACHE_VERIFY=" },
          if mode == "oracle" { "XSH_PREPARED_CACHE_ORACLE=1" } else { "XSH_PREPARED_CACHE_ORACLE=" }]
      } else { run_env }
      let argv = if mode == "interpreted" { [interpreter.display(), f"{ROOT}/src/xts.xsh", "--", @step] } else { [output.display(), @step] }
      let actual = capture(step_dir, argv, environment, ROOT, 180s)?
      guard actual.status == 0 else { fail f"step failed {row.id} {mode} {index}" }
      let split = if diagnostic { receipts.split_dispatch(actual.stderr, f"{ROOT}/src")? } else { receipts.Dispatch(stderr: actual.stderr, dispatch: []) }
      if diagnostic {
        let stamp = fs.stat(prepared, follow_symlinks: false)?
        guard stamp.kind == "file" and stamp.size > 0 and stamp.size <= 64KiB and prepared.resolve()? == prepared else {
          fail "invalid bounded prepared receipt file"
        }
        let lines = prepared.read_lines()?
        guard lines.len() == 1 else { fail "expected exactly one fresh proof receipt" }
        let phase = json.decode(lines[0])?.require(Prepared)?
        guard phase.receipt == "xsh-prepared-cache" and phase.version == 1 and phase.pid > 0 and phase.policy == "off" else { fail "wrong native proof receipt header" }
        receipts.check_phases(mode, phase.phases)
      } else {
        guard !prepared.exists(follow_symlinks: false) else { fail "unexpected plain proof receipt" }
      }
      fp"{step_dir}/kept-stderr".write(split.stderr)
      artifacts = snapshot_artifacts(row, step_dir)?
      write_json(fp"{step_dir}/step.json", {row: row.id, mode, index, dispatch: split.dispatch, artifacts, kept_stderr: digest(split.stderr)})
      let evidence = Observation(stdout: actual.stdout, stderr: split.stderr, artifacts:)
      if mode == "interpreted" { ordinary += [evidence] } else {
        guard ordinary[index] == evidence else { fail f"step bytes or cumulative artifacts differ {row.id} {mode} {index}" }
      }
      if mode == "trusted" { trusted += [split.dispatch] } else if diagnostic {
        guard trusted[index] == split.dispatch else { fail f"native dispatch differs between proof modes {row.id} {mode} {index}" }
      }
      stdout = bytes.concat([stdout, actual.stdout])
      stderr = bytes.concat([stderr, split.stderr])
    }
    guard stdout.len() == row.stdout_bytes and stdout.sha256().hex() == row.stdout_sha256 and
      stderr.len() == row.stderr_bytes and stderr.sha256().hex() == row.stderr_sha256 and artifacts == row.artifacts else {
      fail f"row aggregate differs from frozen baseline {row.id} {mode}"
    }
    check_inputs(row)
  }
}

# Record actual independent file identity before and after hashing in owned scratch.
proc observe_output(output: Path, evidence: Path) -> Result[ByteDigest, Error] {
  let before = fs.stat(output, follow_symlinks: false)?
  guard before.kind == "file" and before.size > 0 and output.resolve()? == output and output.executable() else { fail "invalid audit executable" }
  let sha256 = hash.sha256(output)?.hex()
  let after = fs.stat(output, follow_symlinks: false)?
  guard after.kind == "file" and before.dev == after.dev and before.ino == after.ino and before.mode == after.mode
    and before.size == after.size and before.mtime_ns == after.mtime_ns and before.ctime_ns == after.ctime_ns else { fail "audit executable changed during hash" }
  let result = ByteDigest(bytes: before.size, sha256:)
  write_json(evidence, {identity: result, before: {dev: before.dev, ino: before.ino, mode: before.mode, size: before.size,
      mtime_ns: before.mtime_ns, ctime_ns: before.ctime_ns},
    after: {dev: after.dev, ino: after.ino, mode: after.mode, size: after.size,
      mtime_ns: after.mtime_ns, ctime_ns: after.ctime_ns}})
  result
}

proc main() {
  fresh(EVIDENCE)
  fresh(WORK)
  guard !p"/kit-producer-source".exists(follow_symlinks: false) and !p"/kit-producer".exists(follow_symlinks: false)
    and process.which("cargo") is Err(_) and !p"/root/.cargo/registry".exists(follow_symlinks: false) else {
    fail "unexpected producer source or Cargo access"
  }
  let source = ROOT / "src/xts.xsh"
  let baseline_file = ROOT / "dev/perf/consumers.baseline.jsonl"
  let source_sha = hash.sha256(source)?.hex()
  guard hash.sha256(baseline_file)?.hex() == BASELINE_SHA else { fail "wrong frozen baseline" }
  let baseline: List[Baseline] = [json.decode(line)?.require(Baseline)? for line in baseline_file.read_lines()? if line.trim() != ""]
  guard baseline.len() == 17 and [row.id for row in baseline if row.id in ROWS].len() == ROWS.len() else { fail "wrong baseline row inventory" }
  let plan_sha = hash.sha256(PLAN)?.hex()
  let raw_plan = json.read(PLAN)?
  let plan = raw_plan.require(receipts.Plan)?
  receipts.check_plan(plan)
  let contract = receipts.build_receipt_contract(raw_plan)?
  guard contract == "output-size-v1" and plan.expected.runtime_revision == "941d713b587b7c7630ec44054014ab8cbe4bd9a0"
    and plan.xts_revision == "7e87c1466ed04b7e48e780043dc7581a7ae1bcd2" else { fail "wrong independent sized plan" }
  guard plan.offline and hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 else { fail "wrong independent offline plan" }
  let original_path = env.get_or("PATH", "")?
  guard original_path != "" else { fail "missing locked toolchain path" }
  let env0 = ["/usr/bin/env", "-i", f"PATH={original_path}", "LC_ALL=C", "XSH_PREPARED_CACHE=off"]
  let run_env = [@env0, f"XSH_MODULE_PATH={ROOT}", f"TMPDIR={WORK}"]
  let bridge = EVIDENCE / "install.xsh"
  bridge.write(INSTALLER)
  let install_env = [@env0, f"XSH_MODULE_PATH={plan.buildlib_checkout}/src/buildlib/xsh", f"TMPDIR={WORK}"]
  let installed = capture(EVIDENCE / "install", [BOOTSTRAP.display(), bridge.display(), "--", PLAN.display()], install_env, ROOT, 900s)?
  guard installed.status == 0 and installed.stderr.is_empty() else { fail "independent offline installed-kit verification failed" }
  let result = json.decode(installed.stdout as Str)?.require(Install)?
  guard result.identity == plan.expected and result.archive_sha256 == plan.archive_sha256 and result.manifest_sha256 == plan.manifest_sha256
    and result.acquisition == "hit" and result.installation == "hit" else { fail "independent audit must reuse and verify same installed kit" }
  let kit = fp"{result.path}"
  guard kit == fp"{plan.installed_cache}/{plan.archive_sha256}" and kit.resolve()? == kit else { fail "wrong installed kit" }
  let interpreter = kit / "bin/xsh"
  let output = WORK / "xts-native"
  let id = plan.expected
  let builder = [interpreter.display(), f"{plan.xsh_checkout}/dev/main.xsh", "--", "native", "--target", receipts.TARGET, source.display(),
    "--out", output.display(), "--kit-dir", kit.display(), "--kit-manifest", plan.manifest_sha256,
    "--kit-envelope", id.toolchain_envelope, "--kit-revision", id.runtime_revision, "--kit-translator", id.translator_sha256]
  let first = capture(EVIDENCE / "build-cold", builder, run_env, fp"{plan.xsh_checkout}", 900s)?
  guard first.status == 0 and output.resolve()? == output and output.executable() and fs.stat(output, follow_symlinks: false)?.kind == "file" else { fail "independent actual native build failed" }
  let first_observed = observe_output(output, EVIDENCE / "build-cold/physical-output.json")?
  let binary = first_observed.sha256
  let first_receipt = receipts.check_build_contract(first.stdout as Str, plan, source_sha, output.display(), binary, contract, first_observed.bytes)?
  # The exact same raw receipt may retain historical hash-only parity, but cannot qualify size on the legacy route.
  let legacy = receipts.build_receipt_contract(json.decode("{}")?)?
  guard legacy == "legacy-v1" and receipts.check_build_contract(first.stdout as Str, plan, source_sha, output.display(), binary, legacy, null)? == first_receipt
    and receipts.check_build_contract(first.stdout as Str, plan, source_sha, output.display(), binary, legacy, first_observed.bytes) is Err(_)
    and receipts.check_build_contract(first.stdout as Str, plan, source_sha, output.display(), binary, contract, null) is Err(_)
    and receipts.check_build_contract(first.stdout as Str, plan, source_sha, output.display(), binary, contract, first_observed.bytes + 1) is Err(_) else {
    fail "legacy or wrong independent size control failed"
  }
  write_json(EVIDENCE / "contract-controls.json", {explicit: contract, missing_selector: legacy, legacy_size_rejected: true,
    sized_missing_observation_rejected: true, sized_wrong_observation_rejected: true})
  let rebuilt = capture(EVIDENCE / "build-rebuild", builder, run_env, fp"{plan.xsh_checkout}", 900s)?
  guard rebuilt.status == 0 else { fail "independent unchanged rebuild failed" }
  let rebuilt_observed = observe_output(output, EVIDENCE / "build-rebuild/physical-output.json")?
  guard rebuilt_observed == first_observed else { fail "independent unchanged bytes or size differ" }
  let rebuilt_receipt = receipts.check_build_contract(rebuilt.stdout as Str, plan, source_sha, output.display(), binary, contract, rebuilt_observed.bytes)?
  guard rebuilt_receipt.package_members == first_receipt.package_members else { fail "independent unchanged package differs" }
  for name in ROWS {
    let found = [row for row in baseline if row.id == name]
    guard found.len() == 1 else { fail "missing or duplicate exact row" }
    audit_row(found[0], output, interpreter, run_env)
  }
  let final_observed = observe_output(output, EVIDENCE / "final-physical-output.json")?
  guard hash.sha256(source)?.hex() == source_sha and hash.sha256(PLAN)?.hex() == plan_sha
    and hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256
    and final_observed == first_observed and hash.sha256(baseline_file)?.hex() == BASELINE_SHA else {
    fail "step audit inputs changed"
  }
  write_json(EVIDENCE / "summary.json", {identity: id, xts_revision: plan.xts_revision, buildlib_revision: plan.buildlib_revision,
    archive_sha256: plan.archive_sha256, manifest_sha256: plan.manifest_sha256, program_sha256: source_sha, artifact_sha256: binary,
    package_members: first_receipt.package_members, rows: ROWS, modes: MODES,
    build_receipt_contract: contract, artifact_size: first_observed.bytes,
    no_performance_claim: true, step_subjects: 1, actual_step_processes: 5})
}
