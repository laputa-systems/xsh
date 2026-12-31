##! Exact same-host paired E/F package and installed-build observations.
use dev.perf.native_acceptance_receipts as receipts
use hoist_match_receipt as matchcheck
use package_diagnostic_receipt as package_timing

const XLD_SOURCE = "22f328611e1f14d4a0733e723795b1f0810bfc3e50cbb80dafe2290a5327a73a"
const E_REVISION = "f5a2e1b10f15a58845632736508a6f1073f5f37b"
const E_BINARY = "002b84eee36adbc2c6bbf3a62c3b9ace1a2252a5a570cc14e696ebdd3aa3de48"
const expected_source = "966f07a2830abe27df16f7cebcd289331c14f85b1ce85ac2544f695b96943a70"
const d3_dispatch_sha256 = "acb9968e0fab80a0d1d54d0978364c822d795fa3cc7845524aad03c89c66da1a"
const expected_stdout = "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a"
type Install = {path: Str, identity: receipts.Identity, archive_sha256: Str, manifest_sha256: Str, acquisition: Str, installation: Str}
type Captured = {status: Int, stdout: Bytes, stderr: Bytes, wall_ns: Int, cpu_ns: Int}
type Prepared = {phases: receipts.Phases}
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

type CommonEnvelope = {e_envelope_sha256: Str, f_envelope_sha256: Str, material_sha256: Str, material_rows: Int}
type Variant = {label: Str, plan: receipts.Plan, kit: Path, plan_sha: Str}
type Direct = {stage: Str, variant: Str, members: List[receipts.Member], normalized_code_sha256: Str,
  report: Str, observation: package_timing.PackageObservation, wall_ns: Int, cpu_ns: Int}
type BuildResult = {stage: Str, variant: Str, build: package_timing.Checked, wall_ns: Int, cpu_ns: Int,
  run_wall_ns: Int, run_cpu_ns: Int}
type ProofResult = {variant: Str, diagnostics: List[RunProof]}
type DirectSweep = {workload: Str, hybrid: Bool, observations: List[Direct], packages: Map[Direct],
  translation: matchcheck.Ratio?, wall: matchcheck.Ratio?, cpu: matchcheck.Ratio?}
type BuildSweep = {observations: List[BuildResult], proofs: List[ProofResult], cold: matchcheck.Ratio, rebuild: matchcheck.Ratio,
  cold_cpu: matchcheck.Ratio, rebuild_cpu: matchcheck.Ratio}
type OptionalDispatch = {stderr: Bytes, names: List[Str]}
type XldWitness = {variant: Str, diagnostics: List[RunProof], checked_failure_dispatch: List[Str]}
type XldBuilds = {observations: List[BuildResult], witnesses: List[XldWitness], version_dispatch_count: Int, checked_failure_dispatch_count: Int}

proc setup(label: Str, env0: List[Str], work: Path, cwd: Path) -> Result[Variant, Error] {
  let plan_file = fp"/consumer/{label}-plan.json"
  let plan = json.read(plan_file)?.require(receipts.Plan)?
  receipts.check_plan(plan)
  let plan_sha = hash.sha256(plan_file)?.hex()
  guard plan.offline and hash.sha256(fp"{plan.pin_file}")?.hex() == plan.pin_sha256 and
    plan.xts_revision == "fa2478fc55aa738b2ec7901eb3ff415002ec4037" and
    ((label == "E" and plan.expected.runtime_revision == E_REVISION) or
      (label == "F" and plan.expected.runtime_revision != E_REVISION)) else { fail "wrong matched plan identity" }
  guard (fs.children(fp"{plan.installed_cache}")? |> collect).is_empty() else { fail "matched install cache not fresh" }
  let install_env = [@env0, "XSH_MODULE_PATH=/consumer-buildlib/src/buildlib/xsh", f"TMPDIR={work}"]
  let install = launch(["/consumer-xts/.work/tools/xsh", "/diagnostic-support/install-kit.xsh", "--", plan.pin_file,
    f"/consumer/{label}-expected-identity.json", plan.archive_cache, plan.installed_cache], install_env, cwd, 900s)?
  preserve(f"{label}-install", install)
  guard install.status == 0 and install.stderr.is_empty() else { fail "canonical offline matched installer failed" }
  let installed = json.decode(install.stdout as Str)?.require(Install)?
  let kit = fp"{installed.path}"
  guard installed.identity == plan.expected and installed.archive_sha256 == plan.archive_sha256 and
    installed.manifest_sha256 == plan.manifest_sha256 and installed.acquisition == "hit" and installed.installation == "publish" and
    kit == fp"{plan.installed_cache}/{plan.archive_sha256}" and kit.resolve()? == kit else { fail "matched installer provenance mismatch" }
  fp"/consumer/{label}-install-timing.json".write(json.encode({wall_ns: install.wall_ns, cpu_ns: install.cpu_ns})? + "\n", mode: 0o400)
  Variant(label:, plan:, kit:, plan_sha:)
}

proc verify_variant(v: Variant) {
  guard hash.sha256(fp"/consumer/{v.label}-plan.json")?.hex() == v.plan_sha and
    hash.sha256(fp"{v.plan.pin_file}")?.hex() == v.plan.pin_sha256 and
    hash.sha256(fp"{v.kit}/manifest.json")?.hex() == v.plan.manifest_sha256 and
    hash.sha256(fp"{v.kit}/bin/native-lex")?.hex() == v.plan.expected.translator_sha256 else { fail "matched kit or pin changed" }
}

proc package_members(root: Path) -> Result[List[receipts.Member], Error] {
  let names = fs.children(root)? |> map .name |> sort |> collect
  guard names == ["compiled.rs", "image", "proof", "sources"] else { fail "wrong direct package member inventory" }
  collect {
    for name in names {
      let path = fp"{root}/{name}"
      let stat = fs.stat(path, follow_symlinks: false)?
      guard path.resolve()? == path and stat.kind == "file" and stat.size > 0 and
        stat.mode.bit_and(0o7777) == 0o644 else { fail "invalid direct package member" }
      yield receipts.Member(name:, size: stat.size, sha256: hash.sha256(path)?.hex(), mode: 0o644)
    }
  }
}

proc disk_guard(work: Path) {
  let space = fs.statvfs(work)?
  guard space.blocks_available * space.fragment_size / 1024 >= 8388608 else {
    fail "matched diagnostic scratch below 8 GiB: incomplete, not a performance result"
  }
}

proc direct_sample(v: Variant, stage: Str, entry: Path, cwd: Path, env0: List[Str], work: Path, hybrid: Bool) -> Result[Direct, Error] {
  verify_variant(v)
  disk_guard(work)
  let dir = fp"{work}/{stage}-pack"
  guard !dir.exists(follow_symlinks: false) else { fail "direct translator output directory not fresh" }
  dir.mkdir()
  let run_env = [@env0, f"XSH_MODULE_PATH={cwd}", f"TMPDIR={work}", "CARGO_PKG_VERSION=0.0.1",
    f"XSH_NATIVE_PROGRAM={dir}", "XSH_CRABC=/opt/crabc", "FORGE_LTO=0", "FORGE_LAZY_LIBS=0", "FORGE_NO_LLVM_FALLBACK=1",
    "XSH_NATIVE_PACKAGE_PHASES=1"]
  let argv = [f"{v.kit}/bin/native-lex", "package", @if hybrid { ["--hybrid"] } else { [] }, entry.display(), dir.display()]
  let result = launch(argv, run_env, cwd, 900s)?
  preserve(stage, result)
  guard result.status == 0 and result.stderr.is_empty() else { fail "actual direct translator package failed" }
  let observed = matchcheck.direct(result.stdout as Str, v.plan.expected.runtime_revision, hybrid, result.wall_ns)?
  let members = package_members(dir)?
  let generated = fp"{dir}/compiled.rs"
  let normalized = matchcheck.normalized_code(generated.read_text()?, v.plan.expected.runtime_revision)?
  # Preserve actual generated source rather than a claimed translation.
  fs.install(generated, fp"/consumer/{stage}.generated.rs", 0o400, overwrite: false)
  let normalized_code_sha256 = hash.sha256(bytes.from_text(normalized)).hex()
  verify_variant(v)
  Direct(stage:, variant: v.label, members:, normalized_code_sha256:, report: observed.report,
    observation: observed.phase, wall_ns: result.wall_ns, cpu_ns: result.cpu_ns)
}

pure comparable(a: Direct, b: Direct) -> Result[Unit, Error] {
  guard a.normalized_code_sha256 == b.normalized_code_sha256 and a.report == b.report and
    a.observation.functions == b.observation.functions and a.observation.covered_functions == b.observation.covered_functions and
    [m for m in a.members if m.name in ["image", "sources"]] ==
      [m for m in b.members if m.name in ["image", "sources"]] else { fail "E/F direct generated code, source, image or admission report changed" }
  if a.variant == b.variant {
    guard a.members == b.members else { fail "same-revision package bytes changed" }
  }
  ()
}

proc direct_sweep(variants: Map[Variant], workload: Str, entry: Path, cwd: Path, env0: List[Str], work: Path,
    hybrid: Bool, paired: Bool) -> Result[DirectSweep, Error] {
  let name = workload + (if hybrid { "-hybrid" } else { "-default" })
  let schedule = if paired { matchcheck.pairs } else { [matchcheck.Pair(name: "parity", first: "E", second: "F", control: false)] }
  var cached: Map[Direct] = {}
  var rows: List[Direct] = []
  var times: List[matchcheck.PairTimes] = []
  var walls: List[matchcheck.PairTimes] = []
  var cpus: List[matchcheck.PairTimes] = []
  for pair in schedule {
    let a = direct_sample(variants[pair.first], f"{name}-{pair.name}-first", entry, cwd, env0, work, hybrid)?
    let b = direct_sample(variants[pair.second], f"{name}-{pair.name}-second", entry, cwd, env0, work, hybrid)?
    comparable(a, b)
    for row in [a, b] {
      if row.variant in cached { comparable(cached[row.variant], row) } else { cached[row.variant] = row }
      if "E" in cached { comparable(cached["E"], row) }
    }
    rows += [a, b]
    times += [{name: pair.name, first: a.observation.translation_ns, second: b.observation.translation_ns}]
    walls += [{name: pair.name, first: a.wall_ns, second: b.wall_ns}]
    cpus += [{name: pair.name, first: a.cpu_ns, second: b.cpu_ns}]
  }
  guard "E" in cached and "F" in cached and rows.len() == schedule.len() * 2 else { fail "missing actual direct package comparison" }
  DirectSweep(workload:, hybrid:, observations: rows, packages: cached,
    translation: if paired { matchcheck.ratios(times)? } else { null },
    wall: if paired { matchcheck.ratios(walls)? } else { null },
    cpu: if paired { matchcheck.ratios(cpus)? } else { null })
}

proc build_run(v: Variant, stage: Str, direct_package: Direct, entry: Path, cwd: Path, argv: List[Str],
    output: Path, ordinary: Captured, run_env: List[Str]) -> Result[BuildResult, Error] {
  verify_variant(v)
  disk_guard(output.parent())
  let id = v.plan.expected
  let builder = [f"{v.kit}/bin/xsh", "/consumer-xsh/dev/main.xsh", "--", "native", "--target", receipts.TARGET,
    entry.display(), "--out", output.display(), "--kit-dir", v.kit.display(), "--kit-manifest", v.plan.manifest_sha256,
    "--kit-envelope", id.toolchain_envelope, "--kit-revision", id.runtime_revision, "--kit-translator", id.translator_sha256]
  let built = launch(builder, [@run_env, "XSH_NATIVE_KIT_PHASES=1", "XSH_NATIVE_PACKAGE_PHASES=1"], p"/consumer-xsh", 900s)?
  preserve(stage + "-build", built)
  guard built.status == 0 and output.resolve()? == output and output.executable() and
    fs.stat(output, follow_symlinks: false)?.kind == "file" else { fail "actual matched whole-program build failed" }
  let digest = hash.sha256(output)?.hex()
  let checked = package_timing.check(built.stdout as Str, v.plan, hash.sha256(entry)?.hex(), output.display(), digest, built.wall_ns, true)?
  guard checked.build.package_members == direct_package.members else { fail "compiled product was not built from its exact independently compared package" }
  let execution = launch([output.display(), @argv], run_env, cwd, 180s)?
  preserve(stage + "-run", execution)
  equivalent(ordinary, execution, execution.stderr)
  verify_variant(v)
  BuildResult(stage:, variant: v.label, build: checked, wall_ns: built.wall_ns, cpu_ns: built.cpu_ns,
    run_wall_ns: execution.wall_ns, run_cpu_ns: execution.cpu_ns)
}

# The canonical builder receipt is validated independently for each revision;
# cross-revision comparison must retain every other normalized stdout byte.
pure stable_build_stdout(value: Str) -> Result[Str, Error] {
  let lines = value.split("\n")
  guard [line for line in lines if line.starts_with("native-kit-receipt\t")].len() == 1 else { fail "missing validated live build receipt" }
  [line for line in lines if !line.starts_with("native-kit-receipt\t")].join("\n")
}

proc reset_output(output: Path, expected: Str) {
  if output.exists(follow_symlinks: false) {
    guard expected != "" and output.resolve()? == output and fs.stat(output, follow_symlinks: false)?.kind == "file" and
      hash.sha256(output)?.hex() == expected else { fail "unexpected matched diagnostic output" }
    # Only this known, owned output; not inputs, kits or compiler storage.
    output.remove()
  }
  guard !output.exists(follow_symlinks: false) else { fail "cold output not fresh" }
}

proc xts_builds(variants: Map[Variant], packs: Map[Direct], work: Path, env0: List[Str]) -> Result[BuildSweep, Error] {
  let cwd = p"/consumer-xts"
  let entry = cwd / "src/xts.xsh"
  let argv = ["emit", "tests/project"]
  let run_env = [@env0, f"XSH_MODULE_PATH={cwd}", f"TMPDIR={work}"]
  let ordinary = launch([f"{variants["E"].kit}/bin/xsh", entry.display(), "--", @argv], run_env, cwd, 180s)?
  preserve("E-xts-ordinary", ordinary)
  baseline(ordinary)
  let candidate = launch([f"{variants["F"].kit}/bin/xsh", entry.display(), "--", @argv], run_env, cwd, 180s)?
  preserve("F-xts-ordinary", candidate)
  equivalent(ordinary, candidate, candidate.stderr)
  let output = fp"{work}/xts-native"
  var last_output = ""
  var observations: List[BuildResult] = []
  var cached: Map[package_timing.Checked] = {}
  var proof_rows: Map[ProofResult] = {}
  var cold_times: List[matchcheck.PairTimes] = []
  var warm_times: List[matchcheck.PairTimes] = []
  var cold_cpu_times: List[matchcheck.PairTimes] = []
  var warm_cpu_times: List[matchcheck.PairTimes] = []
  for pair in matchcheck.pairs {
    var cold = []
    var warm = []
    var cold_cpu = []
    var warm_cpu = []
    var ordinal = 0
    for label in [pair.first, pair.second] {
      ordinal += 1
      let stem = f"xts-build-{pair.name}-{ordinal}"
      let v = variants[label]
      reset_output(output, last_output)
      let first = build_run(v, stem + "-cold", packs[label], entry, cwd, argv, output, ordinary, run_env)?
      let before = first.build.build.output_sha256
      guard output.resolve()? == output and hash.sha256(output)?.hex() == before else { fail "rebuild lost prior output identity" }
      let second = build_run(v, stem + "-rebuild", packs[label], entry, cwd, argv, output, ordinary, run_env)?
      guard second.build.build.output_sha256 == before and
        first.build.normalized_stdout == second.build.normalized_stdout else { fail "same-revision cold/rebuild artifact or report changed" }
      last_output = before
      if label in cached {
        guard cached[label].build.output_sha256 == before and cached[label].normalized_stdout == first.build.normalized_stdout else {
          fail "same-revision actual matched artifact/report changed"
        }
      } else { cached[label] = first.build }
      guard stable_build_stdout(first.build.normalized_stdout)? == stable_build_stdout(cached["E"].normalized_stdout)? else {
        fail "E/F full XTS builder non-receipt stdout changed"
      }
      if label == "E" { guard before == E_BINARY else { fail "archived E actual XTS binary not reproduced" } }
      if label not in proof_rows {
        let diagnostics = proofs(label, [output.display(), @argv], run_env, cwd, ordinary)?
        let names = diagnostics[0].dispatch
        guard names.len() == 68 and hash.sha256(bytes.from_text(names.join("\n") + "\n")).hex() == d3_dispatch_sha256 else {
          fail "matched XTS execution dispatch differs from D3 semantic reference"
        }
        proof_rows[label] = ProofResult(variant: label, diagnostics:)
      }
      observations += [first, second]
      cold += [first.wall_ns + first.run_wall_ns]
      warm += [second.wall_ns + second.run_wall_ns]
      cold_cpu += [first.cpu_ns + first.run_cpu_ns]
      warm_cpu += [second.cpu_ns + second.run_cpu_ns]
    }
    cold_times += [{name: pair.name, first: cold[0], second: cold[1]}]
    warm_times += [{name: pair.name, first: warm[0], second: warm[1]}]
    cold_cpu_times += [{name: pair.name, first: cold_cpu[0], second: cold_cpu[1]}]
    warm_cpu_times += [{name: pair.name, first: warm_cpu[0], second: warm_cpu[1]}]
  }
  guard observations.len() == 24 and proof_rows.len() == 2 and
    [r.dispatch for r in proof_rows["E"].diagnostics] == [r.dispatch for r in proof_rows["F"].diagnostics] else {
    fail "missing matched real builds or named dispatch difference"
  }
  BuildSweep(observations:, proofs: [proof_rows["E"], proof_rows["F"]],
    cold: matchcheck.ratios(cold_times)?, rebuild: matchcheck.ratios(warm_times)?,
    cold_cpu: matchcheck.ratios(cold_cpu_times)?, rebuild_cpu: matchcheck.ratios(warm_cpu_times)?)
}

# A narrow CLI smoke may legitimately dispatch no native function. Preserve
# every non-dispatch stderr byte and record actual named dispatch only.
pure optional_dispatch(stderr: Bytes) -> Result[OptionalDispatch, Error] {
  var names = []
  var kept = []
  for line in stderr.utf8()?.split("\n") {
    if line.starts_with("xsh-native-dispatch\t") {
      let fields = line.split("\t")
      guard fields.len() == 3 and (fields[1].parse_int() ?? -1) >= 0 and !fields[2].is_empty() else { fail "invalid XLD smoke dispatch row" }
      names += [fields[2]]
    } else { kept += [line] }
  }
  {stderr: bytes.from_text(kept.join("\n")), names: names}
}

proc xld_full_build(variants: Map[Variant], packs: Map[Direct], work: Path, env0: List[Str]) -> Result[XldBuilds, Error] {
  let cwd = p"/consumer-xld"
  let entry = cwd / "src/main.xsh"
  let run_env = [@env0, f"XSH_MODULE_PATH={cwd}", f"TMPDIR={work}"]
  let argv = ["--version"]
  let error_argv = ["--xsh-singularity-invalid-option"]
  let ordinary = launch([f"{variants["E"].kit}/bin/xsh", entry.display(), "--", @argv], run_env, cwd, 180s)?
  preserve("E-xld-ordinary", ordinary)
  guard ordinary.status == 0 and !ordinary.stdout.is_empty() and ordinary.stderr.is_empty() else { fail "pinned XLD version smoke failed" }
  let candidate = launch([f"{variants["F"].kit}/bin/xsh", entry.display(), "--", @argv], run_env, cwd, 180s)?
  preserve("F-xld-ordinary", candidate)
  equivalent(ordinary, candidate, candidate.stderr)
  let refused = launch([f"{variants["E"].kit}/bin/xsh", entry.display(), "--", @error_argv], run_env, cwd, 180s)?
  preserve("E-xld-refusal", refused)
  guard refused.status == 1 and "unknown command line option: --xsh-singularity-invalid-option" in refused.stderr as Str else {
    fail "pinned XLD checked failure witness not reproduced"
  }
  let refused_f = launch([f"{variants["F"].kit}/bin/xsh", entry.display(), "--", @error_argv], run_env, cwd, 180s)?
  preserve("F-xld-refusal", refused_f)
  guard refused_f.status == refused.status and refused_f.stdout == refused.stdout and refused_f.stderr == refused.stderr else {
    fail "interpreter XLD checked failure differs between E/F"
  }
  let output = fp"{work}/xld-native"
  var rows: List[BuildResult] = []
  var witnesses: List[XldWitness] = []
  var last = ""
  for label in ["E", "F"] {
    reset_output(output, last)
    let row = build_run(variants[label], f"xld-full-{label}", packs[label], entry, cwd, argv, output, ordinary, run_env)?
    last = row.build.build.output_sha256
    # Verify each revision's own embedded proof, not just the normalized code.
    let diagnostics: List[RunProof] = collect {
      for mode in ["trusted", "full", "oracle"] {
        let stem = f"xld-{label}-{mode}"
        let prepared = fp"/consumer/{stem}.json"
        let mode_env = [@run_env, "XSH_NATIVE_TEST_DISPATCH=1", f"XSH_PREPARED_CACHE_RECEIPT={prepared}",
          if mode == "full" { "XSH_PREPARED_CACHE_VERIFY=full" } else { "XSH_PREPARED_CACHE_VERIFY=" },
          if mode == "oracle" { "XSH_PREPARED_CACHE_ORACLE=1" } else { "XSH_PREPARED_CACHE_ORACLE=" }]
        let execution = launch([output.display(), @argv], mode_env, cwd, 180s)?
        preserve(stem, execution)
        let split = optional_dispatch(execution.stderr)?
        equivalent(ordinary, execution, split.stderr)
        let phase = json.read(prepared)?.require(Prepared)?.phases
        receipts.check_phases(mode, phase)
        yield RunProof(mode: mode, dispatch: split.names, phases: phase)
      }
    }
    guard diagnostics.len() == 3 and (diagnostics |> all .dispatch == diagnostics[0].dispatch) else {
      fail "pinned XLD version dispatch diverged among proof modes"
    }
    let failed = launch([output.display(), @error_argv], [@run_env, "XSH_NATIVE_TEST_DISPATCH=1"], cwd, 180s)?
    preserve(f"xld-{label}-checked-failure", failed)
    let failed_split = optional_dispatch(failed.stderr)?
    guard failed.status == refused.status and failed.stdout == refused.stdout and failed_split.stderr == refused.stderr else {
      fail "native XLD checked failure differs from pinned interpreter"
    }
    witnesses += [XldWitness(variant: label, diagnostics: diagnostics, checked_failure_dispatch: failed_split.names)]
    rows += [row]
  }
  guard stable_build_stdout(rows[0].build.normalized_stdout)? == stable_build_stdout(rows[1].build.normalized_stdout)? else {
    fail "E/F full XLD builder non-receipt stdout changed"
  }
  guard [r.dispatch for r in witnesses[0].diagnostics] == [r.dispatch for r in witnesses[1].diagnostics] and
    witnesses[0].checked_failure_dispatch == witnesses[1].checked_failure_dispatch else {
    fail "E/F XLD CLI witness dispatch changed"
  }
  XldBuilds(observations: rows, witnesses: witnesses, version_dispatch_count: witnesses[0].diagnostics[0].dispatch.len(),
    checked_failure_dispatch_count: witnesses[0].checked_failure_dispatch.len())
}

# Actual complete checked-in generator outputs from both immutable translators.
proc generated_parity(variants: Map[Variant], env0: List[Str]) {
  let root = p"/consumer-xsh"
  let expected = bytes.from_text([
    "case_hybrid_recursive: not covered: a call to hybrid_countdown, which is not covered",
    "case_hybrid_construct: not covered: a call to hybrid_lines_count, which is not covered",
    "case_hybrid_transitive: not covered: a call to hybrid_forward, which is not covered",
    "case_hybrid_result: not covered: a call to hybrid_result, which is not covered",
    "case_hybrid_propagate: not covered: a call to hybrid_result, which is not covered",
    "case_hybrid_nested: not covered: a call to hybrid_inner_question, which is not covered",
    "case_hybrid_handled: not covered: a call to hybrid_handles, which is not covered",
    "case_hybrid_defer: not covered: a call to hybrid_deferred, which is not covered",
    "case_hybrid_sqlite_boundary: not covered: a call to hybrid_sqlite_count, which is not covered",
    "case_hybrid_module_time: not covered: ExprModuleCall[time.sleep]: its effects [time] are admitted only in hybrid translation",
    "case_hybrid_module_path_kind: not covered: ExprModuleCall[fs.cwd]: its effects [fs] are admitted only in hybrid translation",
    "case_hybrid_module_io: not covered: ExprModuleCall[io.flush_stdout]: its effects [io] are admitted only in hybrid translation",
    "case_hybrid_module_process: not covered: ExprModuleCall[process.current_pid]: its effects [process] are admitted only in hybrid translation",
  ].join("\n") + "\n")
  let tasks = [
    {file: "generated.rs", argv: ["translate", "dev/source_metrics.xsh", "lex_scalars"]},
    {file: "generated_inventory.rs", argv: ["translate", "experiments/native-lex/inventory.xsh", "parse_repository"]},
    {file: "generated_cases.rs", argv: ["translate-cases", "experiments/native-lex/cases.xsh"]},
    {file: "generated_cases_hybrid.rs", argv: ["translate-cases", "--hybrid", "experiments/native-lex/cases.xsh"]},
  ]
  for task in tasks {
    let checked_in = fp"{root}/experiments/native-lex/{task.file}".read_bytes()?
    let stderr = if task.file == "generated_cases.rs" { expected } else { b"" }
    guard !checked_in.is_empty() else { fail "missing generated freshness baseline" }
    for label in ["E", "F"] {
      let v = variants[label]
      for repeat in ["first", "repeat"] {
        let actual = launch([f"{v.kit}/bin/native-lex", @task.argv], env0, root, 180s)?
        preserve(f"generator-{label}-{task.file}-{repeat}", actual)
        guard actual.status == 0 and actual.stdout == checked_in and actual.stderr == stderr else {
          fail "actual generator or ordered refusal bytes changed"
        }
      }
    }
  }
}

proc main() {
  let xts = p"/consumer-xts"
  let xld = p"/consumer-xld"
  let xts_entry = xts / "src/xts.xsh"
  let xld_entry = xld / "src/main.xsh"
  guard hash.sha256(xts_entry)?.hex() == expected_source and hash.sha256(xld_entry)?.hex() == XLD_SOURCE else {
    fail "matched workload source identity changed"
  }
  let path = env.get_or("PATH", "")?
  guard path != "" else { fail "missing provisioned toolchain PATH" }
  let env0 = ["/usr/bin/env", "-i", f"PATH={path}", "LC_ALL=C", "XSH_PREPARED_CACHE=off"]
  let work = p"/consumer/work"
  guard !work.exists(follow_symlinks: false) else { fail "matched work is not fresh" }
  work.mkdir()
  work.chmod(0o700)
  let e = setup("E", env0, work, xts)?
  let f = setup("F", env0, work, xts)?
  let common = json.read(p"/consumer/common-envelope.json")?.require(CommonEnvelope)?
  guard common.e_envelope_sha256 == e.plan.expected.toolchain_envelope and
    common.f_envelope_sha256 == f.plan.expected.toolchain_envelope and
    common.e_envelope_sha256 != common.f_envelope_sha256 and common.material_rows == 13 and
    rx"^[a-f0-9]{64}$".matches(common.material_sha256) and e.plan.archive_sha256 != f.plan.archive_sha256 else {
    fail "distinct immutable matched envelopes are not bound to the independently compared materials"
  }
  let variants: Map[Variant] = {E: e, F: f}
  generated_parity(variants, env0)
  let xts_default = direct_sweep(variants, "xts", xts_entry, xts, env0, work, false, true)?
  let xld_default = direct_sweep(variants, "xld", xld_entry, xld, env0, work, false, true)?
  let xld_hybrid = direct_sweep(variants, "xld", xld_entry, xld, env0, work, true, false)?
  let expected_e_xts: List[receipts.Member] = [
    {name: "compiled.rs", size: 1140311, mode: 0o644, sha256: "7ad71540514bab08ce86009ef5377a6c9278206003a71b28eea2a09fe699ed04"},
    {name: "image", size: 44406905, mode: 0o644, sha256: "291229bab7cadf5520b1ff039272b1c57d5b941482239cab6a94b95903cbc839"},
    {name: "proof", size: 1443012, mode: 0o644, sha256: "1abf998d102659d2726cba08f2b29e04c4d85a6667b0fc44cc4e505e51b95418"},
    {name: "sources", size: 2192789, mode: 0o644, sha256: "6bc0c61f038f068d4c82f8ba3237ed580439d6a05bd06a2f39564a6ab24f6215"},
  ]
  guard xts_default.packages["E"].members == expected_e_xts else { fail "archived E actual package not reproduced" }
  for label in ["E", "F"] {
    guard [m for m in xld_default.packages[label].members if m.name != "compiled.rs"] ==
      [m for m in xld_hybrid.packages[label].members if m.name != "compiled.rs"] else {
      fail "hybrid XLD proof/image/sources differ from its own default verified package"
    }
  }
  let whole_xts = xts_builds(variants, xts_default.packages, work, env0)?
  let whole_xld = xld_full_build(variants, xld_default.packages, work, env0)?
  verify_variant(e)
  verify_variant(f)
  guard whole_xld.observations.len() == 2 and whole_xld.witnesses.len() == 2 and hash.sha256(xts_entry)?.hex() == expected_source and
    hash.sha256(xld_entry)?.hex() == XLD_SOURCE else { fail "matched XLD compilation or input identity changed" }
  p"/consumer/hoist-result.json".write(json.encode({gate: "ok", scope: "same-host matched wall and process CPU; no production or whole-XLD link throughput claim",
    e_revision: e.plan.expected.runtime_revision, f_revision: f.plan.expected.runtime_revision,
    direct: [xts_default, xld_default, xld_hybrid], whole_xts, whole_xld,
    decision: "diagnostic-only; interpret paired A/A and E/F ratios, no cross-revision proof/binary equality"})? + "\n", mode: 0o400)
}
