use dev.perf.native_acceptance_receipts as receipts
use native_kit_timing as timing
use phase_diagnostic_receipt as phase

const sha = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const other = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
const rev = "0123456789abcdef0123456789abcdef01234567"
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
assert phase.check(valid, plan, sha, "/out", sha, 101)? == row
assert receipts.check_build(valid, plan, sha, "/out", sha)? == live
assert phase.check(build_line, plan, sha, "/out", sha, 101) is Err(_)
assert phase.check(obs_line, plan, sha, "/out", sha, 101) is Err(_)
assert phase.check(valid + obs_line, plan, sha, "/out", sha, 101) is Err(_)
assert phase.check(valid + build_line, plan, sha, "/out", sha, 101) is Err(_)
assert phase.check(valid, plan, sha, "/out", sha, 99) is Err(_)
assert phase.check(valid, plan, sha, "/wrong", sha, 101) is Err(_)
for bad in [
  {...row, schema: "wrong"}, {...row, runtime_revision: "main"}, {...row, route: "cargo"},
  {...row, manifest_sha256: other}, {...row, translator_sha256: other}, {...row, program_sha256: other},
  {...row, output_sha256: other}, {...row, rustc_units: 0},
  {...row, timing: {...observed, residual_ns: 10}},
  {...row, timing: {...observed, phases.rustc_link_ns: 0, residual_ns: 41}},
  {...row, timing: {...observed, phases.package_ns: -1}},
] {
  assert phase.check(build_line + "native-kit-phases\t" + json.encode(bad)?, plan, sha, "/out", sha, 101) is Err(_)
}
print "native timing diagnostic: accepted exact paired receipt; refused 17 malformed/foreign/absent cases"
