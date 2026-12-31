##! Independent before/after diagnostics; no runtime or production acceptance policy change.
use package_diagnostic_receipt as timing

const phase_prefix = "native-package-phases\t"
const proof_prefix = "pub const EMBEDDED_PROOF_DIGEST: [u8; 32] = "
const identity_prefix = "pub const EMBEDDED_PROOF_IDENTITY: Option<&str> = "
const image_prefix = "pub const EMBEDDED_IMAGE_DIGEST: [u8; 32] = "

## Fixed ordered control or before/after pair.
export type Pair = {name: Str, first: Str, second: Str, control: Bool}
## The predeclared balanced-order sample schedule.
export const pairs: List[Pair] = [
  {name: "aa1", first: "E", second: "E", control: true},
  {name: "ab1", first: "E", second: "F", control: false},
  {name: "ab2", first: "F", second: "E", control: false},
  {name: "aa2", first: "E", second: "E", control: true},
  {name: "aa3", first: "E", second: "E", control: true},
  {name: "ab3", first: "E", second: "F", control: false},
]

pure account(total: Int, parts: List[Int], residual: Int) -> Result[Unit, Error] {
  guard total > 0 and residual >= 0 else { fail "invalid observed package total" }
  var remaining = total
  for part in parts {
    guard part >= 0 and part <= remaining else { fail "invalid observed package phase bounds" }
    remaining -= part
  }
  guard remaining == residual else { fail "inconsistent observed package phase total" }
  ()
}

pure required(value: Int?) -> Result[Int, Error] {
  guard let present = value else { fail "missing preparation or proof attribution" }
  guard present >= 0 else { fail "negative observed package phase" }
  present
}

## Strict direct translator observation and preserved report.
export type Package = {phase: timing.PackageObservation, report: Str}

## A direct native-lex package receipt, with all nested boundaries checked
## against the actual caller wall duration.
export pure direct(text: Str, revision: Str, hybrid: Bool, wall_ns: Int) -> Result[Package, Error] {
  guard rx"^[a-f0-9]{40}$".matches(revision) else { fail "foreign diagnostic revision" }
  let rows = text.split("\n")
  let matches = [line for line in rows if line.starts_with(phase_prefix)]
  guard matches.len() == 1 else { fail "missing or duplicate direct package timing" }
  let row = json.decode(matches[0].byte_slice(phase_prefix.byte_len()))?.require(timing.PackageObservation)?
  let compiled = [line for line in rows if line.starts_with("compiled: ")]
  guard compiled.len() == 1 and rx"^compiled: [0-9]+ of [0-9]+ functions$".matches(compiled[0]) else { fail "malformed direct package coverage" }
  let words = compiled[0].split(" ")
  let covered = words[1].parse_int() ?? -1
  let functions = words[3].parse_int() ?? -1
  let boundary_rows = [line for line in rows if line.starts_with("boundaries: ")]
  guard boundary_rows.len() == (if hybrid { 1 } else { 0 }) else { fail "wrong direct package mode report" }
  if hybrid {
    guard rx"^boundaries: [0-9]+ sites in [0-9]+ functions$".matches(boundary_rows[0]) else { fail "malformed hybrid boundary report" }
  }
  guard row.schema == "xsh-native-package-phases/1" and row.proof_identity == f"xsh-native-embedded-v1:{revision}" and
    row.hybrid == hybrid and covered > 0 and functions >= covered and row.covered_functions == covered and row.functions == functions and
    row.total_wall_ns <= wall_ns and row.translation_ns > 0 else { fail "direct package identity, mode, timing or coverage mismatch" }
  let c = row.checked_package
  let p = c.preparation
  account(p.total_wall_ns, [required(p.project_parse_load_ns)?, required(p.check_solve_fact_build_ns)?,
    required(p.declaration_publication_ns)?, required(p.lower_verify_install_ns)?], p.residual_ns)
  account(c.total_wall_ns, [p.total_wall_ns, c.native_parts_ns, c.sources_pack_restore_ns,
    required(c.proof_digests_ns)?, required(c.proof_load_verify_ns)?], c.residual_ns)
  guard c.total_wall_ns <= row.checked_package_call_ns else { fail "checked package exceeds caller" }
  account(row.total_wall_ns, [row.checked_package_call_ns, row.translation_ns, row.boundary_verify_ns,
    row.report_ns, row.member_digest_ns, row.member_write_ns], row.residual_ns)
  {phase: row, report: [line for line in rows if !line.starts_with(phase_prefix)].join("\n")}
}

## The only revision-dependent generated-code lines are the actual
## embedded proof digest and proof identity. Check exact terminal shape
## and identity, retain everything else (including image digest and any
## unrelated lines). The unmodified members are compiled/verified later.
export pure normalized_code(code: Str, revision: Str) -> Result[Str, Error] {
  guard rx"^[a-f0-9]{40}$".matches(revision) else { fail "invalid code normalization revision" }
  let rows = code.split("\n")
  let length = rows.len()
  guard length >= 4 and rows[length - 1] == "" else { fail "missing generated code terminal newline" }
  guard [line for line in rows if line.starts_with(proof_prefix)].len() == 1 and
    [line for line in rows if line.starts_with(identity_prefix)].len() == 1 and
    [line for line in rows if line.starts_with(image_prefix)].len() == 1 else { fail "ambiguous generated metadata" }
  let image = rows[length - 4]
  let digest = rows[length - 3]
  let identity = rows[length - 2]
  let digest_rx = rx"^pub const EMBEDDED_PROOF_DIGEST: \[u8; 32\] = \[(?:[0-9]|[1-9][0-9]|1[0-9]{2}|2[0-4][0-9]|25[0-5])(?:, (?:[0-9]|[1-9][0-9]|1[0-9]{2}|2[0-4][0-9]|25[0-5])){31}\];$"
  guard image.starts_with(image_prefix) and digest_rx.matches(digest) and
    identity == f"pub const EMBEDDED_PROOF_IDENTITY: Option<&str> = Some(\"xsh-native-embedded-v1:{revision}\");" else {
    fail "unexpected revision-dependent generated metadata"
  }
  [line for line in rows if !line.starts_with(proof_prefix) and !line.starts_with(identity_prefix)].join("\n")
}

## Actual duration per member of one named pair.
export type PairTimes = {name: Str, first: Int, second: Int}
## Noise-control-adjusted directional summary.
export type Ratio = {control_noise: Float, median_baseline_over_candidate: Float, adjusted_median: Float, all_adjusted_above_one: Bool}

## Control noise is max symmetric A/A; oriented E/F ratios use the fixed
## pair schedule. The aggregate is directional, not a confidence interval.
export pure ratios(times: List[PairTimes]) -> Result[Ratio, Error] {
  guard times.len() == pairs.len() else { fail "incomplete paired timing sample" }
  var noise = 1.0
  var index = 0
  let ab: List[Float] = collect {
    for pair in pairs {
      let row = times[index]
      index += 1
      guard row.name == pair.name and row.first > 0 and row.second > 0 else { fail "misordered or invalid paired timing" }
      let a = row.first.float()
      let b = row.second.float()
      if pair.control {
        let spread = if a > b { a / b } else { b / a }
        if spread > noise { noise = spread }
      } else {
        yield if pair.first == "E" { a / b } else { b / a }
      }
    }
  }
  guard ab.len() == 3 else { fail "invalid E/F pair count" }
  let sorted = ab |> sort
  let median = sorted[1]
  {control_noise: noise, median_baseline_over_candidate: median, adjusted_median: median / noise,
    all_adjusted_above_one: ab |> all { . / noise > 1.0 }}
}
