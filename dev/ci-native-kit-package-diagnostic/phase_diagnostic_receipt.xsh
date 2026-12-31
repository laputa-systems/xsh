##! Independent live-build phase observation; not a replacement acceptance gate.

use dev.perf.native_acceptance_receipts as receipts
use native_kit_timing as timing

## Identity-bound optional timing receipt.
export type Observation = {
  schema: Str, route: Str, runtime_revision: Str, target: Str, profile: Str,
  manifest_sha256: Str, toolchain_envelope: Str, translator_sha256: Str,
  program_sha256: Str, output_sha256: Str, rustc_units: Int, timing: timing.Timing,
}
const phase_prefix = "native-kit-phases\t"

## Requires a normal validated live-build receipt plus exactly one corresponding timing receipt.
export pure check(text: Str, plan: receipts.Plan, source: Str, output: Str, binary: Str, outer_wall_ns: Int) -> Result[Observation, Error] {
  receipts.check_plan(plan)
  let build = receipts.check_build(text, plan, source, output, binary)?
  let rows = [line for line in text.split("\n") if line.starts_with(phase_prefix)]
  guard rows.len() == 1 else { fail "missing or duplicate native kit phase receipt" }
  let row = json.decode(rows[0].byte_slice(phase_prefix.byte_len()))?.require(Observation)?
  guard row.schema == "xsh-native-kit-phases/1" and row.route == build.route
    and row.runtime_revision == build.runtime_revision and row.target == build.target and row.profile == build.profile
    and row.manifest_sha256 == build.manifest_sha256 and row.toolchain_envelope == build.toolchain_envelope
    and row.translator_sha256 == build.translator_sha256 and row.program_sha256 == build.program_sha256
    and row.output_sha256 == build.output_sha256 and row.rustc_units == build.rustc_units else {
    fail "native kit timing identity does not match validated live build"
  }
  let t = row.timing
  guard t.total_wall_ns > 0 and t.total_wall_ns <= outer_wall_ns and t.phases.rustc_link_ns > 0
    and timing.account(t.total_wall_ns, t.phases, t.publish_ns)? == t else {
    fail "invalid native kit phase accounting"
  }
  row
}
