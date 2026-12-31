##! Four live builds inside one independently installed E kit; outer telemetry on, translator telemetry off/on.
use dev.perf.native_acceptance_receipts as receipts
use package_diagnostic_receipt as package_timing

const expected_source = "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70"
const d3_dispatch_sha256 = "acb9968e0fab80a0d1d54d0978364c822d795fa3cc7845524aad03c89c66da1a"
const expected_stdout = "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a"
type Install = {path: Str, identity: receipts.Identity, archive_sha256: Str, manifest_sha256: Str, acquisition: Str, installation: Str}
type Captured = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, cpu_ns: Int}
type Prepared = {phases: receipts.Phases}
type RunProof = {mode: Str, dispatch: List[Str], phases: receipts.Phases}
type BuildResult = {stage: Str, observed: Bool, build: package_timing.Checked, outer_wall_ns: Int, outer_cpu_ns: Int,
  run_wall_ns: Int, run_cpu_ns: Int}
type ProofResult = {cohort: Str, diagnostics: List[RunProof]}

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
    row.stderr.is_empty() else { fail "same-E interpreter differs from frozen D3 semantic output" }
}
proc equivalent(expected: Captured, actual: Captured, stderr: Bytes) {
  guard actual.status == 0 and actual.status == expected.status and actual.stdout == expected.stdout and stderr == expected.stderr else {
    fail "same-E native package program differs from independent interpreter"
  }
}
proc proofs(cohort: Str, direct: List[Str], run_env: List[Str], xts_root: Path, ordinary: Captured) -> Result[List[RunProof], Error] {
  let diagnostics: List[RunProof] = collect {
    for mode in ["trusted", "full", "oracle"] {
      let stem = f"{cohort}-{mode}"
      let prepared = fp"/consumer/{stem}.json"
      let mode_env = [@run_env, "XSH_NATIVE_TEST_DISPATCH=1", f"XSH_PREPARED_CACHE_RECEIPT={prepared}",
        if mode == "full" { "XSH_PREPARED_CACHE_VERIFY=full" } else { "XSH_PREPARED_CACHE_VERIFY=" },
        if mode == "oracle" { "XSH_PREPARED_CACHE_ORACLE=1" } else { "XSH_PREPARED_CACHE_ORACLE=" }]
      let observed = launch(direct, mode_env, xts_root, 180s)?
      preserve(stem, observed)
      let split = receipts.split_dispatch(observed.stderr, f"{xts_root}/src")?
      equivalent(ordinary, observed, split.stderr)
      let phases = json.read(prepared)?.require(Prepared)?.phases
      receipts.check_phases(mode, phases)
      yield RunProof(mode, split.dispatch, phases)
    }
  }
  guard diagnostics.len() == 3 and (diagnostics |> all .dispatch == diagnostics[0].dispatch) else {
    fail "trusted/full/oracle named native dispatch diverged in one E cohort"
  }
  diagnostics
}

proc main() {
  let plan_file = p"/consumer/plan.json"
  let plan = json.read(plan_file)?.require(receipts.Plan)?
  receipts.check_plan(plan)
  let plan_sha = hash.sha256(plan_file)?.hex()
  guard hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 and plan.xts_revision == "fa2478fc55aa738b2ec7901eb3ff415002ec4037" and
    plan.expected.runtime_revision != "a33a531857184e5e3ac04e9ef1650baba72bf920" and
    plan.expected.runtime_revision != "9bdfdf08ff0913a558038cb8867adde14ec63403" else { fail "diagnostic plan must name a distinct immutable E" }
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
  let install = launch(["/consumer-xts/.work/tools/xsh", "/diagnostic-support/install-kit.xsh", "--", plan.pin_file,
    "/consumer/expected-identity.json", plan.archive_cache, plan.installed_cache], install_env, xts_root, 900s)?
  preserve("install", install)
  guard install.status == 0 and install.stderr.is_empty() else { fail "canonical offline E installer failed" }
  let installed = json.decode(install.stdout as Str)?.require(Install)?
  let kit = fp"{installed.path}"
  guard installed.identity == plan.expected and installed.archive_sha256 == plan.archive_sha256 and
    installed.manifest_sha256 == plan.manifest_sha256 and installed.acquisition == "hit" and installed.installation == "publish" and
    kit == fp"{plan.installed_cache}/{plan.archive_sha256}" and kit.resolve()? == kit else { fail "E installer provenance mismatch" }
  let interpreter = kit / "bin/xsh"
  let output = work / "xts-native"
  let id = plan.expected
  let builder = [interpreter.display(), f"{xsh_root}/dev/main.xsh", "--", "native", "--target", receipts.TARGET, entry.display(),
    "--out", output.display(), "--kit-dir", kit.display(), "--kit-manifest", plan.manifest_sha256,
    "--kit-envelope", id.toolchain_envelope, "--kit-revision", id.runtime_revision, "--kit-translator", id.translator_sha256]
  let run_env = [@env0, f"XSH_MODULE_PATH={xts_root}", f"TMPDIR={work}"]
  let argv = ["emit", "tests/project"]
  let ordinary = launch([interpreter.display(), entry.display(), "--", @argv], run_env, xts_root, 180s)?
  preserve("ordinary", ordinary)
  baseline(ordinary)
  let direct = [output.display(), @argv]
  var binary = ""
  var reference: package_timing.Checked? = null
  var builds: List[BuildResult] = []
  var proof_results: List[ProofResult] = []
  for cohort in ["off", "on"] {
    let observe = cohort == "on"
    let build_env = [@run_env, "XSH_NATIVE_KIT_PHASES=1", @if observe { ["XSH_NATIVE_PACKAGE_PHASES=1"] } else { [] }]
    for arm in ["cold", "rebuild"] {
      let stage = f"{cohort}-{arm}"
      if arm == "cold" {
        if observe {
          guard output.resolve()? == output and fs.stat(output, follow_symlinks: false)?.kind == "file" and
            hash.sha256(output)?.hex() == binary else { fail "untrusted off-cohort output before fresh on build" }
          # Only the fresh owned diagnostic output, never an installed kit or input.
          output.remove()
        }
        guard !output.exists(follow_symlinks: false) else { fail "cold diagnostic output is not fresh" }
      } else {
        guard output.resolve()? == output and fs.stat(output, follow_symlinks: false)?.kind == "file" and
          hash.sha256(output)?.hex() == binary else { fail "unchanged rebuild lost preceding output identity" }
      }
      let built = launch(builder, build_env, xsh_root, 900s)?
      preserve(f"{stage}-build", built)
      guard built.status == 0 and output.resolve()? == output and output.executable() and
        fs.stat(output, follow_symlinks: false)?.kind == "file" else { fail "actual live E build failed" }
      let digest = hash.sha256(output)?.hex()
      let checked = package_timing.check(built.stdout as Str, plan, expected_source, output.display(), digest, built.wall_ns, observe)?
      guard checked.build.package_members.len() == 4 else { fail "package diagnostic must retain exactly the four canonical members" }
      if let prior = reference {
        guard digest == binary and checked.build.package_members == prior.build.package_members and checked.normalized_stdout == prior.normalized_stdout else {
          fail "package telemetry changed same-E binary, package members or normalized build stdout"
        }
      } else {
        binary = digest
        reference = checked
      }
      let execution = launch(direct, run_env, xts_root, 180s)?
      preserve(f"{stage}-run", execution)
      equivalent(ordinary, execution, execution.stderr)
      builds += [BuildResult(stage:, observed: observe, build: checked, outer_wall_ns: built.wall_ns,
        outer_cpu_ns: built.cpu_ns, run_wall_ns: execution.wall_ns, run_cpu_ns: execution.cpu_ns)]
    }
    let diagnostics = proofs(cohort, direct, run_env, xts_root, ordinary)?
    if !proof_results.is_empty() {
      guard [row.dispatch for row in diagnostics] == [row.dispatch for row in proof_results[0].diagnostics] else {
        fail "package telemetry changed actual same-E named native dispatch"
      }
    }
    proof_results += [ProofResult(cohort, diagnostics)]
  }
  guard let baseline_build = reference else { fail "missing same-E baseline build" }
  guard builds.len() == 4 and proof_results.len() == 2 and hash.sha256(output)?.hex() == binary and
    hash.sha256(entry)?.hex() == expected_source and hash.sha256(plan_file)?.hex() == plan_sha and
    hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 else { fail "package diagnostic identity or four-build count changed" }
  let dispatch = proof_results[0].diagnostics[0].dispatch
  let dispatch_sha = hash.sha256(bytes.from_text(dispatch.join("\n") + "\n")).hex()
  let d3_dispatch_matches = dispatch.len() == 68 and dispatch_sha == d3_dispatch_sha256
  p"/consumer/package-result.json".write(json.encode({gate: "ok", artifact_sha256: binary, builds: 4,
    runtime_revision: plan.expected.runtime_revision, package_members: baseline_build.build.package_members,
    install_wall_ns: install.wall_ns, install_cpu_ns: install.cpu_ns, build_observations: builds,
    proof_observations: proof_results, semantic_reference_stdout_sha256: expected_stdout,
    semantic_reference_dispatch_count: 68, semantic_reference_dispatch_sha256: d3_dispatch_sha256,
    dispatch_count: dispatch.len(), dispatch_sha256: dispatch_sha, d3_dispatch_matches: d3_dispatch_matches,
    promotion_status: if d3_dispatch_matches { "diagnostic-only" } else { "hold-review-D3-dispatch-change" },
    scope: "same-E off/on package timings and parity, no speedup or cross-revision binary claim"})? + "\n", mode: 0o400)
}
