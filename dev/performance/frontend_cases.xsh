##! The frontend diagnostic cases: small representatives of the inference
##! workloads whose frontend statistics, runtime output and preparation phases
##! are checked together.
##!
##! The `edit` tier holds two workloads and the `change` tier eight, all at 64
##! units. A case's evidence never qualifies frontend disposal execution or
##! scaling: `validate_case_evidence` reports both as incomplete.

use leases
use performance.inference_measurement as measurement
use performance.inference_workloads as workloads

const EDIT_INPUTS = ["dependency-chain-chain-64", "generic-stream-items-64"]

const CHANGE_INPUTS = ["dependency-chain-chain-64", "generic-stream-items-64", "alias-chain-chain-64", "records-wide-64",
  "higher-order-composition-chain-64", "recursive-effect-component-component-64", "module-diamond-diamonds-64",
  "finite-overload-chain-chain-64"]

## The runtime tests that must pass before frontend disposal execution
## qualifies.
export const DISPOSAL_CONTROLS = [
  "runtime::eval::indexed::full::tests::user_schemes_execute_after_frontend_drop_on_both_routes",
  "runtime::eval::indexed::full::tests::compact_entry_executes_after_all_frontend_and_adapter_scratch_is_dropped",
]

## The commands and expectations of one case's diagnostic.
export type DiagnosticInputs = {
  required_profile: Str,
  frontend_argv: List[Str],
  runtime_argv: List[Str],
  phase_argv: List[Str],
  required_disposal_controls: List[Str],
  input_units: Int,
  source_files: Int,
  logical_output_shape: Str,
  logical_evidence_shape: Str,
  expected_stdout: Bytes,
}

## The checked frontend-stats evidence of one variant.
export type FrontendEvidence = {
  process: measurement.OutputSummary,
  inference_work: Map[Int],
  allocation_traffic: Map[measurement.StageTraffic],
  retained_after_frontend_drop_bytes: Int,
}

## The checked evidence of one variant.
export type VariantEvidence = {frontend: FrontendEvidence, runtime: measurement.OutputSummary, phases: measurement.PhaseDiagnostic}

## The checked evidence of one case.
export type CaseEvidence = {
  workload: Str,
  input_units: Int,
  source_files_per_variant: Int,
  logical_output_shape: Str,
  logical_evidence_shape: Str,
  variants: Map[VariantEvidence],
  frontend_disposal_execution_complete: Bool,
  required_disposal_controls: List[Str],
  scaling_complete: Bool,
}

## The workloads of `tier`, in tier order.
export proc representatives(tier: Str) [error] -> Result[List[workloads.InferenceWorkload], Error] {
  let selected = match tier {
    "edit" => EDIT_INPUTS
    "change" => CHANGE_INPUTS
    else => { fail f"'{tier}' is not a valid FrontendTier" }
  }
  # Every representative is generated at 64 units.
  let available = workloads.sized_workloads(64) |> where .name in selected
  Ok([(available |> where .name == name)[0] for name in selected])
}

## Writes the source maps of `tier` below `root`, whose parent must be an
## existing directory reached without a symlink and which must not exist.
export proc prepare_cases(tier: Str, root: Path) [fs, error] -> Result[Map[Map[Path]], Error] {
  let selected = representatives(tier)?
  let parent = root.parent()
  if !unlinked(parent) or leases.entry_kind(parent, follow: true)? != "dir" or leases.entry_kind(root)? == "symlink" {
    fail "frontend input parent must be an existing nonsymlink directory"
  }

  measurement.source_maps(selected, root)
}

# Whether `directory` resolves to itself.
proc unlinked(directory: Path) [fs] -> Bool {
  if let Ok(resolved) = directory.resolve() {
    resolved == directory
  } else {
    false
  }
}

# Refuses a workload that its generator does not produce.
proc canonical_workload(workload: workloads.InferenceWorkload) [error] {
  let available = representatives("change")? |> where .name == workload.name
  if available.len() != 1 or available[0] != workload {
    fail "frontend workload does not match its existing generator"
  }
}

## Checks that both variant directories hold exactly the generated sources.
export proc validate_sources(workload: workloads.InferenceWorkload, directories: Map[Path]) [fs, error] {
  canonical_workload(workload)
  if directories.keys() != measurement.VARIANTS {
    fail "frontend case requires both annotation variants"
  }

  for variant in measurement.VARIANTS {
    let sources = if variant == "annotated" { workload.annotated_sources } else { workload.reduced_sources }
    let directory = directories.get(variant)?
    if !unlinked(directory) {
      fail "frontend source root must not be linked"
    }

    var expected = {
      relative: bytes.from_text(content).sha256().hex()
      for {key: relative, value: content} in sources
    }
    if measurement.source_map_snapshot(directory)? != expected {
      fail "frontend source map changed"
    }
  }
}

## The diagnostic commands of a case whose sources are in `directory`.
export proc diagnostic_inputs(workload: workloads.InferenceWorkload, directory: Path, xsh: Path, xsht: Path, phase_report: Path) [error] -> Result[DiagnosticInputs, Error] {
  canonical_workload(workload)
  let entry = fp"{directory}/{workload.entry}".display()
  Ok(DiagnosticInputs(required_profile: "verification",
    frontend_argv: [xsht.display(), "frontend-stats", "--json", entry],
    runtime_argv: [xsh.display(), entry],
    phase_argv: [xsht.display(), "runtime-stats", "--json", phase_report.display(), entry],
    required_disposal_controls: DISPOSAL_CONTROLS,
    input_units: workload.expected_units,
    source_files: workload.annotated_sources.len(),
    logical_output_shape: workload.logical_output_shape,
    logical_evidence_shape: workload.logical_evidence_shape,
    expected_stdout: workload.expected_stdout))
}

# A nonnegative integer field of a frontend-stats record, or null.
pure count_field(record: Map[Any], name: Str) -> Int? {
  measurement.json_count(record.get(name) ?? null)
}

proc frontend_evidence(row: measurement.ProcessRow, entry: Path) [error] -> Result[FrontendEvidence] {
  let summary = measurement.validate_output(row, row.stdout)?
  let value = measurement.frontend_json(row.stdout, entry)?
  let record = measurement.frontend_record(value)?
  let metrics = measurement.canonical_inference_metrics(value)?
  let traffic = measurement.canonical_allocation_traffic(value)?
  let stages = (record.get("stages") ?? null).require(List[Any])?
  if stages.len() != measurement.ALLOCATION_STAGES.len() {
    fail "frontend allocation stage duplicated"
  }

  for name in ["diagnostics", "lowered_blocker_events", "reconcile_delta"] {
    guard measurement.json_int(record.get(name) ?? null) == 0 else {
      fail f"frontend preparation did not complete cleanly: {name}"
    }
  }

  for name in ["function_body_check_entries", "output_type_nodes", "evidence_nodes"] {
    if metrics.get(name)? == 0 {
      fail f"frontend checked evidence unavailable: {name}"
    }
  }

  if traffic.values() |> any { !.tracking_active } {
    fail "frontend allocation tracking incomplete"
  }

  let after_drop = traffic.get("after_drop")?
  let retained = count_field(record, "retained_after_drop_bytes")
  let constructed = measurement.json_int(record.get("lowered_constructed_functions") ?? null) ?? 0
  guard let retained_bytes = retained else { fail "frontend disposal accounting disagrees with retained executable" }
  if retained_bytes != after_drop.retained_bytes or constructed <= 0 or after_drop.item_count != constructed {
    fail "frontend disposal accounting disagrees with retained executable"
  }

  Ok(FrontendEvidence(process: summary, inference_work: metrics, allocation_traffic: traffic, retained_after_frontend_drop_bytes: retained_bytes))
}

## Checks the sources, frontend statistics, runtime output and preparation
## phases of both variants of a case.
export proc validate_case_evidence(workload: workloads.InferenceWorkload, directories: Map[Path], frontend_rows: Map[measurement.ProcessRow], runtime_rows: Map[measurement.ProcessRow], phase_diagnostics: Map[measurement.PhaseDiagnostic]) [fs, error] -> Result[CaseEvidence, Error] {
  validate_sources(workload, directories)
  if frontend_rows.keys() != measurement.VARIANTS or runtime_rows.keys() != measurement.VARIANTS or phase_diagnostics.keys() != measurement.VARIANTS {
    fail "frontend evidence requires both annotation variants"
  }

  var variants: Map[VariantEvidence] = {}
  for variant in measurement.VARIANTS {
    let entry = fp"{directories.get(variant)?}/{workload.entry}"
    let frontend = frontend_evidence(frontend_rows.get(variant)?, entry)?
    let runtime = measurement.validate_output(runtime_rows.get(variant)?, workload.expected_stdout)?
    let phases = phase_diagnostics.get(variant)?
    if !measurement.phase_diagnostic_valid(phases) or phases.stdout_bytes != runtime.stdout_bytes
        or phases.stdout_sha256 != runtime.stdout_sha256 or phases.stderr_bytes != 0 {
      fail "frontend preparation phases do not describe the expected runtime work"
    }

    variants[variant] = VariantEvidence(frontend:, runtime:, phases:)
  }

  Ok(CaseEvidence(workload: workload.name, input_units: workload.expected_units,
    source_files_per_variant: workload.annotated_sources.len(),
    logical_output_shape: workload.logical_output_shape, logical_evidence_shape: workload.logical_evidence_shape,
    variants:, frontend_disposal_execution_complete: false, required_disposal_controls: DISPOSAL_CONTROLS,
    scaling_complete: false))
}
