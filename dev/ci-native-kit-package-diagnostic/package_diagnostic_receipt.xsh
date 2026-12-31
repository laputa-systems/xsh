##! Runless nested wall-accounting checks for the optional translator package receipt.
use dev.perf.native_acceptance_receipts as receipts
use phase_diagnostic_receipt as outer

## The existing runner's exclusive preparation slots, nested in preparation total.
export type Preparation = {total_wall_ns: Int, project_parse_load_ns: Int?, check_solve_fact_build_ns: Int?,
  declaration_publication_ns: Int?, lower_verify_install_ns: Int?, residual_ns: Int}
## Checked package construction, including mandatory revision-bearing proof derivation.
export type CheckedPackage = {total_wall_ns: Int, preparation: Preparation, native_parts_ns: Int,
  sources_pack_restore_ns: Int, proof_digests_ns: Int?, proof_load_verify_ns: Int?, residual_ns: Int}
## A single observed translator invocation, nested inside the canonical builder package phase.
export type PackageObservation = {schema: Str, proof_identity: Str?, hybrid: Bool, functions: Int,
  covered_functions: Int, total_wall_ns: Int, checked_package_call_ns: Int, checked_package: CheckedPackage,
  translation_ns: Int, boundary_verify_ns: Int, report_ns: Int, member_digest_ns: Int, member_write_ns: Int, residual_ns: Int}
## Canonical text report and optional package observation from an actual build.
export type Checked = {build: receipts.Build, outer_timing: outer.Observation, package: PackageObservation?, report: List[Str], normalized_stdout: Str}

const prefix = "native-package-phases\t"

pure account(total: Int, parts: List[Int], residual: Int) -> Result[Unit, Error] {
  guard total > 0 and residual >= 0 else { fail "invalid package wall total/residual" }
  var remaining = total
  for part in parts {
    guard part >= 0 and part <= remaining else { fail "package wall phases exceed total or are negative" }
    remaining -= part
  }
  guard remaining == residual else { fail "package wall residual differs from exact phase accounting" }
  ()
}

pure required(value: Int?) -> Result[Int, Error] {
  guard let number = value else { fail "missing observed preparation/proof phase" }
  guard number >= 0 else { fail "negative observed preparation/proof phase" }
  number
}

type Coverage = {covered: Int, functions: Int}

pure coverage(rows: List[Str]) -> Result[Coverage, Error] {
  let lines = [line for line in rows if line.starts_with("compiled: ")]
  guard lines.len() == 1 and rx"^compiled: [0-9]+ of [0-9]+ functions$".matches(lines[0]) else {
    fail "missing or malformed canonical compiled-function report"
  }
  let words = lines[0].split(" ")
  let covered = words[1].parse_int() ?? -1
  let functions = words[3].parse_int() ?? -1
  guard covered > 0 and functions >= covered else { fail "invalid canonical function counts" }
  {covered: covered, functions: functions}
}

## Retain the original build and timing gates in both cohorts and require
## the exact nested package receipt only on explicitly observed invocations.
export pure check(text: Str, plan: receipts.Plan, source: Str, output: Str, binary: Str,
    wall_ns: Int, observe: Bool) -> Result[Checked, Error] {
  let observed_outer = outer.check(text, plan, source, output, binary, wall_ns)?
  let build = receipts.check_build(text, plan, source, output, binary)?
  let lines = text.split("\n")
  let normalized_stdout = [line for line in lines if !line.starts_with(prefix) and !line.starts_with("native-kit-phases\t")].join("\n")
  let report = [line for line in lines if line.starts_with("interpreted: ") or line.starts_with("compiled: ") or line.starts_with("boundaries: ")]
  let counts = coverage(report)?
  guard [line for line in report if line.starts_with("boundaries: ")].is_empty() else { fail "unexpected hybrid report for pinned default build" }
  let rows = [line for line in lines if line.starts_with(prefix)]
  guard rows.len() == (if observe { 1 } else { 0 }) else { fail "unexpected absent/duplicate package phase receipt" }
  if !observe {
    return Checked(build:, outer_timing: observed_outer, package: null, report:, normalized_stdout:)
  }
  let row = json.decode(rows[0].byte_slice(prefix.byte_len()))?.require(PackageObservation)?
  guard row.schema == "xsh-native-package-phases/1" and row.proof_identity == f"xsh-native-embedded-v1:{plan.expected.runtime_revision}" and
    !row.hybrid and row.functions == counts.functions and row.covered_functions == counts.covered and
    row.total_wall_ns <= observed_outer.timing.phases.package_ns else { fail "package observation identity, mode, counts or parent bound mismatch" }
  let c = row.checked_package
  let p = c.preparation
  account(p.total_wall_ns, [required(p.project_parse_load_ns)?, required(p.check_solve_fact_build_ns)?,
    required(p.declaration_publication_ns)?, required(p.lower_verify_install_ns)?], p.residual_ns)
  account(c.total_wall_ns, [p.total_wall_ns, c.native_parts_ns, c.sources_pack_restore_ns,
    required(c.proof_digests_ns)?, required(c.proof_load_verify_ns)?], c.residual_ns)
  guard c.total_wall_ns <= row.checked_package_call_ns else { fail "checked package exceeds translator caller phase" }
  account(row.total_wall_ns, [row.checked_package_call_ns, row.translation_ns, row.boundary_verify_ns,
    row.report_ns, row.member_digest_ns, row.member_write_ns], row.residual_ns)
  Checked(build:, outer_timing: observed_outer, package: row, report:, normalized_stdout:)
}
