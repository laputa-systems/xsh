##! Two live observed builds of the exact frozen D3 XTS entry; independent of normal qualification.
use dev.perf.native_acceptance_receipts as receipts
use forge_geometry_receipt as geometry
use forge_phase_receipt as forge
use phase_diagnostic_receipt as diagnostic

const expected_binary = "92c38e9c91e01f293e177aa4d09077ac8dff96e57cf5791cfc7317ff3857dccf"
const expected_source = "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70"
const expected_stdout = "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a"

type Install = {path: Str, identity: receipts.Identity, archive_sha256: Str, manifest_sha256: Str, acquisition: Str, installation: Str}
type Captured = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, cpu_ns: Int}
type Prepared = {phases: receipts.Phases}
type OriginalDiagnostic = {mode: Str, dispatch: List[Str], phases: receipts.Phases}
type OriginalEvidence = {artifact_sha256: Str, package_members: List[receipts.Member], diagnostics: List[OriginalDiagnostic]}
type OriginalWorkload = {native_evidence: OriginalEvidence}
type OriginalMode = {workloads: List[OriginalWorkload]}
type Original = {results: List[OriginalMode]}
type RunProof = {mode: Str, dispatch: List[Str], phases: receipts.Phases}

proc launch(argv: List[Str], environment: List[Str], cwd: Path, timeout: Duration) -> Result[Captured, Error] {
  let command = (environment + argv).require(NonEmpty[Str])?
  let started = time.monotonic()?
  let result = cd (cwd) { run.capture --bytes --timeout=timeout @command }
  let elapsed = time.monotonic()? - started
  let usage = result.status.usage()?
  Captured(status: result.status.exit_code() ?? -1, stdout: result.stdout, stderr: result.stderr,
    wall_ns: elapsed, cpu_ns: usage.user_ns + usage.system_ns)
}

proc preserve(name: Str, result: Captured) {
  fp"/consumer/{name}.stdout".write(result.stdout, mode: 0o400)
  fp"/consumer/{name}.stderr".write(result.stderr, mode: 0o400)
}
proc baseline(row: Captured) {
  guard row.status == 0 and row.stdout.len() == 560 and hash.sha256(row.stdout).hex() == expected_stdout and
    row.stderr.is_empty() else { fail "diagnostic execution differs from frozen D3 output" }
}
proc equivalent(expected: Captured, actual: Captured, stderr: Bytes) {
  guard actual.status == 0 and actual.status == expected.status and actual.stdout == expected.stdout and stderr == expected.stderr else {
    fail "installed native diagnostic differs from independent interpreter"
  }
}
proc check_build(result: Captured, plan: receipts.Plan, output: Path, original: OriginalEvidence) -> Result[diagnostic.Observation, Error] {
  guard result.status == 0 and output.resolve()? == output and output.executable() and
    fs.stat(output, follow_symlinks: false)?.kind == "file" and hash.sha256(output)?.hex() == original.artifact_sha256 else {
    fail "live diagnostic output failed or differs from the exact D3 executable"
  }
  let normal = receipts.check_build(result.stdout as Str, plan, expected_source, output.display(), original.artifact_sha256)?
  guard normal.package_members == original.package_members else { fail "live diagnostic package differs from D3" }
  diagnostic.check(result.stdout as Str, plan, expected_source, output.display(), original.artifact_sha256, result.wall_ns)?
}

proc main() {
  let plan_file = p"/consumer/plan.json"
  let plan = json.read(plan_file)?.require(receipts.Plan)?
  receipts.check_plan(plan)
  let plan_sha = hash.sha256(plan_file)?.hex()
  guard hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 and plan.expected.runtime_revision ==
    "a33a531857184e5e3ac04e9ef1650baba72bf920" and plan.xts_revision == "fa2478fc55aa738b2ec7901eb3ff415002ec4037" else {
    fail "diagnostic plan differs from frozen D3"
  }
  let original = json.read(p"/consumer/original-xts-result.json")?.require(Original)?.results[0].workloads[0].native_evidence
  guard original.artifact_sha256 == expected_binary and [row.mode for row in original.diagnostics] == ["trusted", "full", "oracle"] else {
    fail "missing independent D3 native receipt"
  }
  let xsh_root = p"/consumer-xsh"
  let xts_root = p"/consumer-xts"
  let entry = xts_root / "src/xts.xsh"
  guard hash.sha256(entry)?.hex() == expected_source else { fail "changed diagnostic source" }
  let path = env.get_or("PATH", "")?
  guard path != "" else { fail "missing provisioned toolchain PATH" }
  let env0 = ["/usr/bin/env", "-i", f"PATH={path}", "LC_ALL=C", "XSH_PREPARED_CACHE=off"]
  let work = p"/consumer/work"
  guard !work.exists(follow_symlinks: false) else { fail "diagnostic work is not fresh" }
  work.mkdir()
  work.chmod(0o700)
  let install_env = [@env0, "XSH_MODULE_PATH=/consumer-buildlib/src/buildlib/xsh", f"TMPDIR={work}"]
  let install = launch(["/consumer-xts/.work/tools/xsh", "/diagnostic/install-kit.xsh", "--", plan.pin_file,
    "/consumer/expected-identity.json", plan.archive_cache, plan.installed_cache], install_env, xts_root, 900s)?
  preserve("install", install)
  guard install.status == 0 and install.stderr.is_empty() else { fail "canonical offline installer failed" }
  let installed = json.decode(install.stdout as Str)?.require(Install)?
  let kit = fp"{installed.path}"
  guard installed.identity == plan.expected and installed.archive_sha256 == plan.archive_sha256 and
    installed.manifest_sha256 == plan.manifest_sha256 and installed.acquisition == "hit" and installed.installation == "publish" and
    kit == fp"{plan.installed_cache}/{plan.archive_sha256}" and kit.resolve()? == kit else { fail "archived kit installer provenance mismatch" }
  let interpreter = kit / "bin/xsh"
  let output = work / "xts-native"
  let id = plan.expected
  let builder = [interpreter.display(), f"{xsh_root}/dev/main.xsh", "--", "native", "--target", receipts.TARGET, entry.display(),
    "--out", output.display(), "--kit-dir", kit.display(), "--kit-manifest", plan.manifest_sha256,
    "--kit-envelope", id.toolchain_envelope, "--kit-revision", id.runtime_revision, "--kit-translator", id.translator_sha256]
  let run_env = [@env0, f"XSH_MODULE_PATH={xts_root}", f"TMPDIR={work}"]
  let build_env = [@run_env, "XSH_NATIVE_KIT_PHASES=1"]
  let forge_path = work / "forge-timings.tsv"
  let forge_identity = f"xts-native-{plan_sha}"
  guard !output.exists(follow_symlinks: false) and !forge_path.exists(follow_symlinks: false) else {
    fail "diagnostic output or Forge log already exists"
  }
  let first = launch(builder, build_env, xsh_root, 900s)?
  preserve("first-build", first)
  let first_phase = check_build(first, plan, output, original)?
  guard !forge_path.exists(follow_symlinks: false) and
    !((first.stderr as Str).lines() |> any .starts_with("[forge] ")) else { fail "uninstrumented build emitted Forge timing" }
  let argv = ["emit", "tests/project"]
  let ordinary = launch([interpreter.display(), entry.display(), "--", @argv], run_env, xts_root, 180s)?
  preserve("ordinary", ordinary)
  baseline(ordinary)
  let direct = [output.display(), @argv]
  let first_run = launch(direct, run_env, xts_root, 180s)?
  preserve("first-run", first_run)
  equivalent(ordinary, first_run, first_run.stderr)
  let first_prepared = p"/consumer/first-trusted.json"
  let first_trusted = launch(direct, [@run_env, "XSH_NATIVE_TEST_DISPATCH=1",
    f"XSH_PREPARED_CACHE_RECEIPT={first_prepared}", "XSH_PREPARED_CACHE_VERIFY=", "XSH_PREPARED_CACHE_ORACLE="], xts_root, 180s)?
  preserve("first-trusted", first_trusted)
  let first_dispatch = receipts.split_dispatch(first_trusted.stderr, f"{xts_root}/src")?
  equivalent(ordinary, first_trusted, first_dispatch.stderr)
  guard first_dispatch.dispatch == original.diagnostics[0].dispatch else { fail "unobserved build changed exact D3 trusted dispatch" }
  let first_trusted_phases = json.read(first_prepared)?.require(Prepared)?.phases
  receipts.check_phases("trusted", first_trusted_phases)

  guard !forge_path.exists(follow_symlinks: false) else { fail "Forge log destination is not fresh" }
  let forge_outer_start_ms = time.now()
  let second = launch(builder, [@build_env, f"FORGE_TIMINGS_LOG={forge_path}",
    f"__FORGE_TIMINGS_ID={forge_identity}", "FORGE_TIME=1"], xsh_root, 900s)?
  let forge_outer_end_ms = time.now()
  preserve("second-build", second)
  guard fs.stat(forge_path, follow_symlinks: false)?.kind == "file" and forge_path.resolve()? == forge_path and
    fs.stat(forge_path)?.size > 0 and fs.stat(forge_path)?.size <= 4096 else { fail "missing or invalid Forge timing log" }
  let forge_raw = forge_path.read_text()?
  let forge_raw_receipt = p"/consumer/forge-timings.tsv"
  guard !forge_raw_receipt.exists(follow_symlinks: false) else { fail "Forge log receipt already exists" }
  forge_raw_receipt.write(forge_raw, mode: 0o400)
  let second_phase = check_build(second, plan, output, original)?
  let forge_timing = forge.check(forge_raw, forge_identity, forge_outer_start_ms, forge_outer_end_ms,
    second.wall_ns, second_phase.timing.phases.rustc_link_ns)?
  let forge_geometry = geometry.check(second.stderr as Str, second_phase.timing.phases.rustc_link_ns)?
  let second_run = launch(direct, run_env, xts_root, 180s)?
  preserve("second-run", second_run)
  equivalent(ordinary, second_run, second_run.stderr)
  let diagnostics: List[RunProof] = collect {
    for expected in original.diagnostics {
      let mode = expected.mode
      let prepared = fp"/consumer/{mode}.json"
      let mode_env = [@run_env, "XSH_NATIVE_TEST_DISPATCH=1", f"XSH_PREPARED_CACHE_RECEIPT={prepared}",
        if mode == "full" { "XSH_PREPARED_CACHE_VERIFY=full" } else { "XSH_PREPARED_CACHE_VERIFY=" },
        if mode == "oracle" { "XSH_PREPARED_CACHE_ORACLE=1" } else { "XSH_PREPARED_CACHE_ORACLE=" }]
      let observed = launch(direct, mode_env, xts_root, 180s)?
      preserve(mode, observed)
      let split = receipts.split_dispatch(observed.stderr, f"{xts_root}/src")?
      equivalent(ordinary, observed, split.stderr)
      guard split.dispatch == expected.dispatch else { fail "diagnostic changed exact D3 native dispatch" }
      let phases = json.read(prepared)?.require(Prepared)?.phases
      receipts.check_phases(mode, phases)
      yield RunProof(mode:, dispatch: split.dispatch, phases:)
    }
  }
  guard hash.sha256(output)?.hex() == expected_binary and hash.sha256(entry)?.hex() == expected_source and
    hash.sha256(plan_file)?.hex() == plan_sha and hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 else {
    fail "diagnostic source, output or pin changed"
  }
  p"/consumer/phase-result.json".write(json.encode({gate: "ok", artifact_sha256: expected_binary, builds: 2,
    package_members: original.package_members, install_wall_ns: install.wall_ns, install_cpu_ns: install.cpu_ns,
    first: first_phase, first_outer_wall_ns: first.wall_ns, first_outer_cpu_ns: first.cpu_ns,
    second: second_phase, second_outer_wall_ns: second.wall_ns, second_outer_cpu_ns: second.cpu_ns,
    first_trusted: {mode: "trusted", dispatch: first_dispatch.dispatch, phases: first_trusted_phases},
    forge: forge_timing, forge_log_sha256: hash.sha256(forge_raw_receipt)?.hex(),
    forge_geometry: forge_geometry, forge_geometry_stderr_sha256: hash.sha256(second.stderr).hex(),
    forge_outer_start_ms: forge_outer_start_ms, forge_outer_end_ms: forge_outer_end_ms, diagnostics: diagnostics,
    scope: "paired live C3 builder, off and Forge timing/geometry only; no exclusive attribution or deployment claim"})? + "\n", mode: 0o400)
}
