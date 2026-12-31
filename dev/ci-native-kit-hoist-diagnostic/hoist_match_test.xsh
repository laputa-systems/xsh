use hoist_match_receipt as matchcheck
use package_diagnostic_receipt as timing

const rev = "0123456789abcdef0123456789abcdef01234567"
const other = "fedcba9876543210fedcba9876543210fedcba98"
const report = "interpreted: f: fixture\ncompiled: 2 of 3 functions\n"
let digest = "[" + ["1" for _ in range(32)].join(", ") + "]"
let changed = "[" + ["2" for _ in range(32)].join(", ") + "]"
let prefix = "fn unchanged() {}\n\npub const EMBEDDED_IMAGE_DIGEST: [u8; 32] = " + digest + ";\n"
let proof = "pub const EMBEDDED_PROOF_DIGEST: [u8; 32] = "
let identity = "pub const EMBEDDED_PROOF_IDENTITY: Option<&str> = "
let e_code = prefix + proof + digest + ";\n" + identity + f"Some(\"xsh-native-embedded-v1:{rev}\");\n"
let f_code = prefix + proof + changed + ";\n" + identity + f"Some(\"xsh-native-embedded-v1:{other}\");\n"
let norm = matchcheck.normalized_code(e_code, rev)?
assert norm == prefix
assert matchcheck.normalized_code(f_code, other)? == norm
assert matchcheck.normalized_code("changed code\n" + f_code, other)? != norm
assert matchcheck.normalized_code(f_code, rev) is Err(_)
assert matchcheck.normalized_code(proof + digest + ";\n" + e_code, rev) is Err(_)
assert matchcheck.normalized_code(e_code.trim(), rev) is Err(_)
assert matchcheck.normalized_code(e_code.replace(proof + digest, with: proof + "[256, " + digest.byte_slice(1)), rev) is Err(_)
let p = timing.Preparation(total_wall_ns: 5, project_parse_load_ns: 1, check_solve_fact_build_ns: 1,
  declaration_publication_ns: 1, lower_verify_install_ns: 1, residual_ns: 1)
let c = timing.CheckedPackage(total_wall_ns: 8, preparation: p, native_parts_ns: 1,
  sources_pack_restore_ns: 0, proof_digests_ns: 1, proof_load_verify_ns: 1, residual_ns: 0)
let inner = timing.PackageObservation(schema: "xsh-native-package-phases/1",
  proof_identity: f"xsh-native-embedded-v1:{rev}", hybrid: false, functions: 3, covered_functions: 2,
  total_wall_ns: 18, checked_package_call_ns: 9, checked_package: c, translation_ns: 3,
  boundary_verify_ns: 1, report_ns: 1, member_digest_ns: 1, member_write_ns: 1, residual_ns: 2)
let line = "native-package-phases\t" + json.encode(inner)? + "\n"
assert matchcheck.direct(report + line, rev, false, 19)?.phase == inner
let hybrid = {...inner, hybrid: true}
assert matchcheck.direct(report + "boundaries: 1 sites in 1 functions\n" + "native-package-phases\t" + json.encode(hybrid)? + "\n", rev, true, 19)?.phase == hybrid
assert matchcheck.direct("changed\n" + report + line, rev, false, 19)?.report == "changed\n" + report
assert matchcheck.direct(report + line + line, rev, false, 19) is Err(_)
assert matchcheck.direct(report, rev, false, 19) is Err(_)
assert matchcheck.direct(report + line, other, false, 19) is Err(_)
assert matchcheck.direct(report + line, rev, true, 19) is Err(_)
assert matchcheck.direct(report + line, rev, false, 17) is Err(_)
assert matchcheck.direct(report + "compiled: 2 of 3 functions\n" + line, rev, false, 19) is Err(_)
for bad in [
  {...inner, translation_ns: 0}, {...inner, residual_ns: 0},
  {...inner, checked_package.proof_load_verify_ns: null},
  {...inner, checked_package.preparation.residual_ns: 0},
] {
  assert matchcheck.direct(report + "native-package-phases\t" + json.encode(bad)? + "\n", rev, false, 19) is Err(_)
}
let rows: List[matchcheck.PairTimes] = [
  {name:"aa1", first:110, second:100}, {name:"ab1", first:200, second:100},
  {name:"ab2", first:100, second:200}, {name:"aa2", first:100, second:100},
  {name:"aa3", first:100, second:110}, {name:"ab3", first:200, second:100},
]
let ratio = matchcheck.ratios(rows)?
assert ratio.control_noise == 1.1 and ratio.median_baseline_over_candidate == 2.0 and ratio.adjusted_median > 1.8 and ratio.all_adjusted_above_one
assert matchcheck.ratios(rows[..5]) is Err(_)
assert matchcheck.ratios([@rows[..5], {name:"wrong", first:100, second:100}]) is Err(_)
assert matchcheck.ratios([@rows[..5], {name:"ab3", first:100, second:0}]) is Err(_)
print "matched package controls: generated-code, direct phase identity/accounting and rotated pair arithmetic"
