use dev.perf.native_acceptance_receipts as receipts
use native_kit_timing as timing
use package_diagnostic_receipt as package_timing
use phase_diagnostic_receipt as phase

const sha = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const rev = "0123456789abcdef0123456789abcdef01234567"
const report = "interpreted: f: fixture\ncompiled: 2 of 3 functions\n"
let id = receipts.Identity(runtime_revision: rev, target: receipts.TARGET, profile: "verification",
  toolchain_envelope: sha, translator_sha256: sha)
let plan = receipts.Plan(expected: id, archive_sha256: sha, manifest_sha256: sha, pin_file: "/pin.json",
  pin_sha256: sha, archive_cache: "/archive", installed_cache: "/installed", offline: true,
  buildlib_checkout: "/buildlib", buildlib_revision: rev, xsh_checkout: "/xsh", xts_revision: rev)
let live = receipts.Build(route: "prebuilt-kit", runtime_revision: rev, target: id.target, profile: id.profile,
  manifest_sha256: sha, toolchain_envelope: sha, translator_sha256: sha, rustc_units: 1, output: "/out",
  program_sha256: sha, output_sha256: sha, package_format: "embedded-proof",
  package_members: [{name: name, size: 1, sha256: sha, mode: 0o644} for name in ["compiled.rs", "sources", "image", "proof"]])
let observed = timing.Timing(total_wall_ns: 100, phases: {initial_verify_ns: 10, package_ns: 20,
  package_validation_ns: 5, rustc_link_ns: 30, final_validation_ns: 7, final_verify_ns: 8}, publish_ns: 9, residual_ns: 11)
let row = phase.Observation(schema: "xsh-native-kit-phases/1", route: live.route, runtime_revision: rev,
  target: id.target, profile: id.profile, manifest_sha256: sha, toolchain_envelope: sha, translator_sha256: sha,
  program_sha256: sha, output_sha256: sha, rustc_units: 1, timing: observed)
let build_line = "native-kit-receipt\t" + json.encode(live)? + "\n"
let obs_line = "native-kit-phases\t" + json.encode(row)? + "\n"
let valid = build_line + obs_line
let p = package_timing.Preparation(total_wall_ns: 5, project_parse_load_ns: 1, check_solve_fact_build_ns: 1,
  declaration_publication_ns: 1, lower_verify_install_ns: 1, residual_ns: 1)
let c = package_timing.CheckedPackage(total_wall_ns: 8, preparation: p, native_parts_ns: 1,
  sources_pack_restore_ns: 0, proof_digests_ns: 1, proof_load_verify_ns: 1, residual_ns: 0)
let inner = package_timing.PackageObservation(schema: "xsh-native-package-phases/1",
  proof_identity: f"xsh-native-embedded-v1:{rev}", hybrid: false, functions: 3, covered_functions: 2,
  total_wall_ns: 18, checked_package_call_ns: 9, checked_package: c, translation_ns: 3,
  boundary_verify_ns: 1, report_ns: 1, member_digest_ns: 1, member_write_ns: 1, residual_ns: 2)
let package_line = "native-package-phases\t" + json.encode(inner)? + "\n"
let off = report + valid
let on = report + package_line + valid
assert package_timing.check(off, plan, sha, "/out", sha, 101, false)?.package == null
assert package_timing.check(on, plan, sha, "/out", sha, 101, true)?.package == inner
assert package_timing.check(on, plan, sha, "/out", sha, 101, true)?.normalized_stdout == package_timing.check(off, plan, sha, "/out", sha, 101, false)?.normalized_stdout
assert package_timing.check("unexpected non-timing stdout\n" + on, plan, sha, "/out", sha, 101, true)?.normalized_stdout != package_timing.check(off, plan, sha, "/out", sha, 101, false)?.normalized_stdout
assert package_timing.check(off, plan, sha, "/out", sha, 101, true) is Err(_)
assert package_timing.check(on, plan, sha, "/out", sha, 101, false) is Err(_)
assert package_timing.check(on + package_line, plan, sha, "/out", sha, 101, true) is Err(_)
assert package_timing.check(report + package_line + obs_line, plan, sha, "/out", sha, 101, true) is Err(_)
assert package_timing.check(report + package_line + build_line, plan, sha, "/out", sha, 101, true) is Err(_)
assert package_timing.check("compiled: 3 of 3 functions\n" + on, plan, sha, "/out", sha, 101, true) is Err(_)
assert package_timing.check("boundaries: 1 sites in 1 functions\n" + on, plan, sha, "/out", sha, 101, true) is Err(_)
for bad in [
  {...inner, schema: "wrong"}, {...inner, proof_identity: null}, {...inner, proof_identity: "foreign"},
  {...inner, hybrid: true}, {...inner, functions: 4}, {...inner, covered_functions: 1},
  {...inner, total_wall_ns: 21, residual_ns: 5},
  {...inner, checked_package_call_ns: 7, residual_ns: 4},
  {...inner, residual_ns: 1}, {...inner, translation_ns: -1},
  {...inner, translation_ns: 9223372036854775807},
  {...inner, checked_package.proof_load_verify_ns: null},
  {...inner, checked_package.preparation.project_parse_load_ns: null},
  {...inner, checked_package.preparation.residual_ns: 2},
  {...inner, checked_package.residual_ns: 1},
] {
  assert package_timing.check(report + "native-package-phases\t" + json.encode(bad)? + "\n" + valid, plan, sha, "/out", sha, 101, true) is Err(_)
}
print "nested package receipt controls: two positives and preserved unknown stdout; 22 missing/duplicate/foreign/malformed/bounds negatives refused"
