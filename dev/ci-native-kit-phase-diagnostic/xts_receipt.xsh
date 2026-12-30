##! Independent typed gate for one installed XTS emit-project row.
## Expected complete runtime identity.
export type Identity = {runtime_revision: Str, target: Str, profile: Str, toolchain_envelope: Str, translator_sha256: Str}
## Independently conveyed workload and kit pins.
export type Expected = {identity: Identity, buildlib_revision: Str, xts_revision: Str, manifest_sha256: Str, archive_sha256: Str, entry_sha256: Str}
type Sample = {wall_ns: Int, cpu_ns: Int, max_rss_bytes: Int}
type Phase = {count: Int, ns: Int}
type Phases = {decode: Phase, structure: Phase, proof: Phase, full: Phase}
type Diagnostic = {mode: Str, dispatch: List[Str], phases: Phases}
type Member = {name: Str, size: Int, sha256: Str, mode: Int}
type Evidence = {
  identity: Identity, buildlib_revision: Str, xts_revision: Str, manifest_sha256: Str, archive_sha256: Str,
  acquisition: Str, installation: Str, artifact_sha256: Str, program_sha256: Str,
  acquire_install_wall_ns: Int, acquire_install_cpu_ns: Int,
  cold_build_wall_ns: Int, cold_build_cpu_ns: Int, unchanged_rebuild_wall_ns: Int, unchanged_rebuild_cpu_ns: Int,
  cold_run_wall_ns: Int, cold_run_cpu_ns: Int, unchanged_run_wall_ns: Int, unchanged_run_cpu_ns: Int,
  package_members: List[Member], diagnostics: List[Diagnostic],
}
type Precompiled = {available: Bool}
type Workload = {
  id: Str, mode: Str, skipped: Bool, gate: Str, differences: List[Str], precompiled: Precompiled?,
  rounds: Int, exit_status: Int, samples: List[Sample], stdout_bytes: Int, stdout_sha256: Str,
  stderr_bytes: Int, stderr_sha256: Str, artifacts: List[Any], instrumented: Any,
  native_evidence: Evidence?,
}
type Mode = {mode: Str, workloads: List[Workload]}
## The existing XTS consumer report, requiring fields used by this gate.
export type Report = {modes: List[Str], warmup: Int, results: List[Mode]}

pure digest(value: Str) -> Bool { rx"^[0-9a-f]{64}$".matches(value) }

pure diagnostic_ok(row: Diagnostic) -> Bool {
  let phases = row.phases
  (row.dispatch |> any {.starts_with("/consumer-xts/src/") and ".xsh." in .}) and
    phases.decode.count > 0 and phases.structure.count > 0 and
    ([phases.decode, phases.structure, phases.proof, phases.full] |> all {.count >= 0 and .ns >= 0}) and
    (if row.mode == "trusted" { phases.proof.count > 0 and phases.full.count == 0 } else if row.mode == "full" { phases.proof.count == 0 and phases.full.count > 0 } else if row.mode == "oracle" { phases.proof.count > 0 and phases.full.count > 0 } else { false })
}

pure members_ok(rows: List[Member]) -> Bool {
  var names = []
  for row in rows {
    return false when row.name in names or row.size <= 0 or !digest(row.sha256) or row.mode not in [0o644, 0o755]
    names += [row.name]
  }
  ["compiled.rs", "sources", "image", "proof"] |> all { |name| name in names }
}

## A successful process alone is not admission: require exactly one actual
## row, unchanged baseline output, same-install provenance and all proof routes.
export pure accept(report: Report, expected: Expected) -> Result[Unit, Error] {
  guard report.modes == ["precompiled"] and report.warmup == 1 and report.results.len() == 1 else {
    fail "wrong XTS report modes"
  }
  let mode = report.results[0]
  guard mode.mode == "precompiled" and mode.workloads.len() == 1 else { fail "wrong XTS report workload count" }
  let row = mode.workloads[0]
  guard row.id == "xts-emit-project" and row.mode == "precompiled" and !row.skipped and row.gate == "ok" and
    row.differences.is_empty() and row.precompiled != null and row.precompiled.available and
    row.rounds == 3 and row.exit_status == 0 and row.samples.len() == 3 and
    (row.samples |> all {.wall_ns > 0}) and row.stdout_bytes == 560 and
    row.stdout_sha256 == "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a" and
    row.stderr_bytes == 0 and row.stderr_sha256 == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" and
    row.artifacts.is_empty() and row.instrumented == null else { fail "XTS emit-project baseline or actual-row gate failed" }
  guard let evidence = row.native_evidence else { fail "XTS row lacks installed native evidence" }
  guard evidence.identity == expected.identity and evidence.buildlib_revision == expected.buildlib_revision and
    evidence.xts_revision == expected.xts_revision and evidence.manifest_sha256 == expected.manifest_sha256 and
    evidence.archive_sha256 == expected.archive_sha256 and evidence.acquisition == "hit" and evidence.installation == "publish" and
    digest(evidence.artifact_sha256) and evidence.program_sha256 == expected.entry_sha256 else { fail "XTS installed provenance mismatch" }
  guard [evidence.acquire_install_wall_ns, evidence.cold_build_wall_ns, evidence.unchanged_rebuild_wall_ns,
      evidence.cold_run_wall_ns, evidence.unchanged_run_wall_ns] |> all {. > 0} else { fail "XTS live build, run or install timing absent" }
  guard [evidence.acquire_install_cpu_ns, evidence.cold_build_cpu_ns, evidence.unchanged_rebuild_cpu_ns,
      evidence.cold_run_cpu_ns, evidence.unchanged_run_cpu_ns] |> all {. >= 0} else { fail "XTS negative CPU time" }
  guard members_ok(evidence.package_members) else { fail "XTS package identity lacks proof or complete members" }
  guard [diagnostic.mode for diagnostic in evidence.diagnostics] == ["trusted", "full", "oracle"] and
    (evidence.diagnostics |> all {diagnostic_ok(.)}) else { fail "XTS did not dispatch native in all required proof modes" }
  ()
}
