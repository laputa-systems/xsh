##! Whole-program opt-in gate inside the ordinary pinned, unprivileged Linux test image.
##! The public Cargo dev alias is warmed before timing, as is the strict Forge runtime.
##! Correctness and timing both use the same revision-matched static interpreter and the actual Cargo alias.

use performance.measure

const FORGE = "/opt/forge/bin/forge"
const TARGET = "x86_64-unknown-linux-musl"
const XSH = "/opt/xsh/xsh"
const REAL_STUFF_REVISION = "47be2c7c87abc2903bcb57471e8f65206eb3ee23"
const REAL_STUFF_TEST = "runner::native_program::real_stuff_observation_qualification::actual_stuff_path_filter_package_witness"

proc checked(argv: List[Str]) [process, error, io] {
  print f"+ {argv.join(" ")}"
  let command = argv.require(NonEmpty[Str])?
  let status = run.status @command ?
  guard status.ok else { fail f"{argv[0]} exited {status.shell_code()?}" }
}

proc output(argv: List[Str], root: Path, scratch: Path) [fs, process, env, time, error] -> Result[Str, Error] {
  let result = measure.launch(argv, root, {LC_ALL: "C"}, [], 30s, scratch)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"{argv[0]} identity check failed: {result.stderr.utf8() ?? "<bytes>"}" }
  (result.stdout as Str).trim()
}

proc verify_checkout(root: Path, scratch: Path, revision: Str) [fs, process, env, time, error] {
  guard output(["git", "rev-parse", "HEAD"], root, scratch)? == revision and
    output(["git", "status", "--porcelain", "--untracked-files=no"], root, scratch)? == "" else {
    fail "native whole-program gate requires the exact clean source checkout"
  }
  guard output(["git", "status", "--porcelain", "--untracked-files=all", "--ignored", "--", "src", "crates/xsht/src", "dev/ratchets.json", "dev/ratchets.xsh", "dev/source_metrics.xsh"], root, scratch)? == "" else {
    fail "unexpected untracked source or baseline input"
  }
}

proc verify_static(file: Path, root: Path, scratch: Path) [fs, process, env, time, error] {
  let header = output(["readelf", "-h", "-lW", "-dW", file.display()], root, scratch)?
  guard "X86-64" in header and "INTERP" not in header and "(NEEDED)" not in header else {
    fail f"{file} was not a static native x86-64 executable"
  }
}

proc private_work(path: Path) [fs, error] {
  guard !path.exists() else { fail f"native gate work already exists: {path}" }
  path.mkdir()
  path.chmod(0o700)
}

proc public_dir(path: Path) [fs, error] {
  guard !path.exists(follow_symlinks: false) else { fail f"evidence path already exists: {path}" }
  path.mkdir()
  path.chmod(0o755)
}

proc publish_file(source: Path, destination: Path) [fs, error] {
  if source.exists(follow_symlinks: false) and fs.stat(source, follow_symlinks: false)?.kind == "file" {
    source.copy(to: destination)
    destination.chmod(0o644)
  }
}

pure evidence_file(name: Str) -> Bool {
  name in ["stdout", "stderr", "cleanup", "hooks", "resumed"] or
    ([".json", ".txt", ".log", ".stderr", ".package.json"] |> any name.ends_with(.))
}

proc publish_result_files(source: Path, dest: Path) [fs, error] {
  return unless source.exists(follow_symlinks: false) and fs.stat(source, follow_symlinks: false)?.kind == "dir"
  public_dir(dest)
  for entry in fs.children(source)? {
    if evidence_file(entry.name) {
      publish_file(entry.path, fp"{dest}/{entry.name}")
    }
  }
}

## Copies only known generated files and gate receipts to a host-readable
## evidence directory. All original result, cache and runtime modes stay private.
export proc publish_evidence(work: Path) [fs, error] {
  let published = fp"{work}/evidence"
  public_dir(published)
  for name in ["runtime-identity.json", "affinity.txt", "native-cargo.jsonl", "forge-build.stderr", "native-compare.txt", "native-compare.stderr", "native-compare-hybrid.txt", "native-compare-hybrid.stderr", "record-snapshot-refusal.stderr", "record-snapshot-refusal.json", "native-feature-unit.stdout.txt", "native-feature-unit.stderr", "native-feature-unit.json", "native-cache-unit.stdout.txt", "native-cache-unit.stderr", "native-cache-unit.json", "native-manifest-unit.stdout.txt", "native-manifest-unit.stderr", "native-manifest-unit.json", "project-discovery-unit.stdout.txt", "project-discovery-unit.stderr", "project-discovery-unit.json", "static-reuse-characterization-unit.stdout.txt", "static-reuse-characterization-unit.stderr", "static-reuse-characterization-unit.json", "entry-observation-sidecar-unit.stdout.txt", "entry-observation-sidecar-unit.stderr", "entry-observation-sidecar-unit.json", "selected-entry-observation-unit.stdout.txt", "selected-entry-observation-unit.stderr", "selected-entry-observation-unit.json", "checker-phases-plain.stdout.txt", "checker-phases-plain.stderr", "checker-phases-observed.stdout.txt", "checker-phases-observed.stderr", "checker-phases-launch.json", "checker-phases.json", "checker-phases-qualification.json", "native-dense-bool-unit.stdout.txt", "native-dense-bool-unit.stderr", "native-dense-bool-unit.json", "native-dense-row-unit.stdout.txt", "native-dense-row-unit.stderr", "native-dense-row-unit.json", "native-dense-list-unit.stdout.txt", "native-dense-list-unit.stderr", "native-dense-list-unit.json", "real-stuff-unit.stdout.txt", "real-stuff-unit.stderr", "real-stuff-unit.json", "real-stuff-observation.json", "real-stuff-observation-qualification.json"] {
    publish_file(fp"{work}/{name}", fp"{published}/{name}")
  }
  publish_result_files(fp"{work}/checker-module-phases", fp"{published}/checker-module-phases")
  let generated = fp"{work}/regenerated"
  if generated.exists(follow_symlinks: false) and fs.stat(generated, follow_symlinks: false)?.kind == "dir" {
    let dest = fp"{published}/regenerated"
    public_dir(dest)
    for name in ["generated.rs", "generated_inventory.rs", "generated_cases.rs", "generated_cases_hybrid.rs"] {
      for suffix in ["", ".repeat", ".stderr", ".repeat.stderr", ".receipt.json"] {
        publish_file(fp"{generated}/{name}{suffix}", fp"{dest}/{name}{suffix}")
      }
    }
  }
  let cases = [
    "TERM-interp", "TERM-native", "INT-interp", "INT-native",
    "escalation-interp", "escalation-native", "short-interp", "short-native",
    "overflow-interp", "overflow-native", "overflow_scalar-interp", "overflow_scalar-native", "repeat-interp", "repeat-native", "stale-interp", "stale-native",
    "caught-short-interp", "caught-short-native", "caught-term-interp", "caught-term-native",
    "caught-deadline-interp", "caught-deadline-native",
    "caught-hard-local-interp", "caught-hard-local-native", "caught-hard-nested-interp", "caught-hard-nested-native",
    @[f"round-{round}-{arm}" for round in range(5) for arm in ["interp", "native", "control"]],
  ]
  for scope in ["inventory", "interruptions", "scanner", "width", "ratchets", "timing"] {
    let source = fp"{work}/qualify-{scope}"
    continue unless source.exists(follow_symlinks: false) and fs.stat(source, follow_symlinks: false)?.kind == "dir"
    let dest = fp"{published}/qualify-{scope}"
    publish_result_files(source, dest)
    for name in cases {
      publish_result_files(fp"{source}/{name}", fp"{dest}/{name}")
    }
  }
}

# Qualify the research capture tests in the same pinned feature-enabled
# runtime as the existing leaf/frame gate. A zero-test or partial run cannot
# establish package/source-observation evidence.
proc qualify_manifest_units(root: Path, work: Path, scratch: Path, revision: Str, unit_filter: Str, receipt: Str, names: List[Str]) [fs, process, env, time, error] {
  let argv = [FORGE, "test", "--locked", "--profile", "verification", "--target", TARGET, "-p", "xsh", "--lib", "--features", "native-lex", unit_filter, "--", "--format", "pretty", "--test-threads=1"]
  let unit = measure.launch(argv, root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}, [], 1800s, scratch)?
  fp"{work}/{receipt}.stdout.txt".write(unit.stdout)
  fp"{work}/{receipt}.stderr".write(unit.stderr)
  let unit_lines = (unit.stdout as Str).lines()
  let expected = [f"test {name} ... ok" for name in names] |> sort |> collect
  let observed = unit_lines |> where .starts_with("test ") and !.starts_with("test result: ") |> sort |> collect
  let running = unit_lines |> where .starts_with("running ") and (.ends_with(" test") or .ends_with(" tests")) |> collect
  let summaries = unit_lines |> where .starts_with("test result: ") |> collect
  let count = names.len()
  let expected_running = if count == 1 { "running 1 test" } else { f"running {count} tests" }
  let passed = unit.status == 0 and running == [expected_running] and observed == expected and summaries.len() == 1 and
    summaries[0].starts_with(f"test result: ok. {count} passed; 0 failed; 0 ignored; 0 measured;")
  measure.write_json(fp"{work}/{receipt}.json", {revision, target: TARGET, profile: "verification", feature: "native-lex", argv,
    status: unit.status, expected, observed, running, summaries, passed,
    stdout_sha256: unit.stdout.sha256().hex(), stderr_sha256: unit.stderr.sha256().hex()})
  guard passed else { fail f"native-lex {unit_filter} unit gate must run and pass exactly its named tests" }
}

# Dedicated real consumer proof; no synthetic checkout and no launch.
proc verify_real_stuff_checkout(stuff: Path, root: Path, scratch: Path) [fs, process, env, time, error] {
  let git = ["git", "-c", f"safe.directory={stuff}", "-C", stuff.display()]
  guard fs.stat(stuff, follow_symlinks: false)?.kind == "dir" and
    stuff.resolve()? == stuff and
    output([@git, "rev-parse", "--show-toplevel"], root, scratch)? == stuff.display() and
    output([@git, "rev-parse", "HEAD"], root, scratch)? == REAL_STUFF_REVISION and
    output([@git, "status", "--porcelain=v1", "--untracked-files=all", "--ignored"], root, scratch)? == "" else {
    fail "real Stuff qualification requires an exact clean pinned checkout"
  }
  for row in [
    {path: "xsh/ci/path_filter.xsh", blob: "f372e11d784dd3c83f1b70132b493702dbf42ad5", size: "20740", sha: "1c3ccefb776bc1cfdf48624a7e849b1351028c0083f41f90e5a9eccbb72a401f"},
    {path: "xsht-config.ini", blob: "19817f05405b6091616ffb233c646dbde7a2f230", size: "9527", sha: "3b75a493f8a704636d167436289fa250a284815f6624820aaf73f28f96df2d2c"},
    {path: ".github/ci-changed-paths.txt", blob: "0f2e19cf77d344c20f18f1889641383a6f1219e5", size: "2646", sha: "8cb3f89231df299c59e6f7dd6ca671956fd534f39ca6344ca574a7bec18f83eb"},
  ] {
    let file = fp"{stuff}/{row.path}"
    guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file and
      output([@git, "rev-parse", f"{REAL_STUFF_REVISION}:{row.path}"], root, scratch)? == row.blob and
      output([@git, "cat-file", "-s", row.blob], root, scratch)? == row.size and
      measure.sha256_file(file)? == row.sha else { fail f"real Stuff pin differs: {row.path}" }
  }
}

proc qualify_real_stuff_observation(root: Path, work: Path, scratch: Path, revision: Str) [fs, process, env, time, error] {
  let stuff = fp"{work}/stuff"
  let observation = fp"{work}/real-stuff-observation.json"
  verify_real_stuff_checkout(stuff, root, scratch)
  guard !observation.exists(follow_symlinks: false) else { fail "real Stuff witness receipt already exists" }
  let argv = [FORGE, "test", "--locked", "--profile", "verification", "--target", TARGET, "-p", "xsh", "--lib", "--features", "native-lex", "--", "--exact", REAL_STUFF_TEST, "--ignored", "--format", "pretty", "--test-threads=1"]
  let unit = measure.launch(argv, root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}, ["XSH_MODULE_PATH"], 1800s, scratch)?
  fp"{work}/real-stuff-unit.stdout.txt".write(unit.stdout)
  fp"{work}/real-stuff-unit.stderr".write(unit.stderr)
  let lines = (unit.stdout as Str).lines()
  let expected = [f"test {REAL_STUFF_TEST} ... ok"]
  let observed = lines |> where .starts_with("test ") and !.starts_with("test result: ") |> sort |> collect
  let running = lines |> where .starts_with("running ") and (.ends_with(" test") or .ends_with(" tests")) |> collect
  let summaries = lines |> where .starts_with("test result: ") |> collect
  let passed = unit.status == 0 and running == ["running 1 test"] and observed == expected and summaries.len() == 1 and
    summaries[0].starts_with("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;")
  measure.write_json(fp"{work}/real-stuff-unit.json", {revision, stuff_revision: REAL_STUFF_REVISION, target: TARGET, profile: "verification", feature: "native-lex", argv,
    status: unit.status, expected, observed, running, summaries, passed, stdout_sha256: unit.stdout.sha256().hex(), stderr_sha256: unit.stderr.sha256().hex()})
  verify_real_stuff_checkout(stuff, root, scratch)
  guard passed and observation.exists(follow_symlinks: false) and fs.stat(observation, follow_symlinks: false)?.kind == "file" else {
    fail "real Stuff gate requires exactly one passing named test and its fresh observation receipt"
  }
  let raw = json.read(observation)?.require(Map[Any])?
  let entry = fp"{stuff}/xsh/ci/path_filter.xsh".display()
  let config = fp"{stuff}/xsht-config.ini".display()
  let source = raw["source_digests"].require(List[Any])?
  guard source.len() == 1 else { fail "real Stuff observation retained unexpected sources" }
  let row = source[0].require(Map[Any])?
  guard raw["format"].require(Str)? == "xsh-native-stuff-path-filter-observation/1" and
    raw["authority"].require(Str)? == "none" and raw["kit_identity"].require(Str)? == "not-checked" and
    raw["runtime_eligibility"].require(Str)? == "not-checked" and
    raw["observed_proof_identity"].require(Str)? == f"xsh-native-embedded-v1:{revision}" and
    raw["operand"].require(Str)? == entry and raw["canonical"].require(Str)? == entry and raw["importer"].require(Str)? == entry and
    raw["cwd"].require(Str)? == root.display() and raw["project_root"].require(Str)? == stuff.display() and
    raw["module_search"].require(Str)? == "observed-absent" and
    raw["module_roots"].require(List[Str])? == [fp"{stuff}/xsh".display()] and
    raw["project_config_observation"].require(Str)? == "selected same-read; two observed dual not-found; non-atomic historical evidence" and
    raw["project_config_probes"].require(List[Str])? == [fp"{stuff}/xsh/ci/xsht-config.ini".display(), fp"{stuff}/xsh/xsht-config.ini".display(), config] and
    raw["selected_config"].require(Str)? == config and raw["selected_config_bytes"].require(Int)? == 9527 and
    raw["selected_config_blake3"].require(Str)? == "a428370a164bcc535f497dc5c9d0e394b8f1184973d5f17c8207be6dc9f530ba" and
    row["name"].require(Str)? == entry and row["blake3"].require(Str)? == "1798acffce68a30d57f26ef736e6b183b1c07639072d0271e79a5b41cc47ae76" and
    raw["manifest_hex"].require(Str)?.byte_len() == 66 else { fail "real Stuff observation identity or fixed scope differs" }
  for name in ["manifest_sha256", "sources_sha256", "image_sha256", "proof_sha256"] {
    guard raw[name].require(Str)?.byte_len() == 64 else { fail f"real Stuff missing {name}" }
  }
  measure.write_json(fp"{work}/real-stuff-observation-qualification.json", {
    revision, stuff_revision: REAL_STUFF_REVISION, observation_sha256: measure.sha256_file(observation)?,
    clean_checkout_before_and_after: true, named_test_passed: true, authority: "none"})
}

type CheckerClock = {
  outer_check_inclusive: Int, args_domain_and_headers: Int, module_records_prepare: Int,
  module_check_aggregate: Int, entry_check_aggregate: Int, check_output_publication: Int, other_exclusive: Int,
}

type CheckerPhaseReceipt = {
  format: Str, source_bundle_sha256: Str, image_sha256: Str, proof_sha256: Str,
  compiled_sha256: Str, proof_identity: Str, monotonic_wall_ns: CheckerClock, process_cpu_ns: CheckerClock,
}

type ModuleCheckerClock = {
  module_check_inclusive: Int, module_record_setup: Int, module_solve_inclusive: Int,
  module_finalize: Int, module_orchestration_other: Int, probe_setup_aggregate: Int,
  probe_body_aggregate: Int, fixedpoint_other: Int,
}

type ModuleCheckerReceipt = {
  format: Str, checker: CheckerPhaseReceipt, module_visits: Int, module_checked: Int,
  module_cache_hits: Int, module_finalized: Int, probe_passes: Int,
  monotonic_wall_ns: ModuleCheckerClock, process_cpu_ns: ModuleCheckerClock,
}

# This is an actual package comparison, never a prepared-cache or launch authority.
proc qualify_checker_phases(native: Path, root: Path, work: Path, scratch: Path, revision: Str, fixture: Path, module_phases: Bool) [fs, process, env, time, error] {
  let fixture_sha256 = measure.sha256_file(fixture)?
  let native_sha256 = measure.sha256_file(native)?
  let plain = fp"{work}/checker-phases-plain"
  let observed = fp"{work}/checker-phases-observed"
  private_work(plain)
  private_work(observed)
  let plain_argv = [native.display(), "package", fixture.display(), plain.display()]
  let observed_command = if module_phases { "package-checker-module-phases" } else { "package-checker-phases" }
  let receipt_name = if module_phases { "checker-module-phases.json" } else { "checker-phases.json" }
  let observed_argv = [native.display(), observed_command, fixture.display(), observed.display()]
  let timeout = if module_phases { 60s } else { 180s }
  let a = measure.launch(plain_argv, root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], timeout, scratch)?
  let b = measure.launch(observed_argv, root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], timeout, scratch)?
  fp"{work}/checker-phases-plain.stdout.txt".write(a.stdout)
  fp"{work}/checker-phases-plain.stderr".write(a.stderr)
  fp"{work}/checker-phases-observed.stdout.txt".write(b.stdout)
  fp"{work}/checker-phases-observed.stderr".write(b.stderr)
  measure.write_json(fp"{work}/checker-phases-launch.json", {
    revision, fixture_sha256, native_sha256, plain_argv, observed_argv,
    plain_status: a.status, observed_status: b.status,
    plain_stdout_sha256: a.stdout.sha256().hex(), plain_stderr_sha256: a.stderr.sha256().hex(),
    observed_stdout_sha256: b.stdout.sha256().hex(), observed_stderr_sha256: b.stderr.sha256().hex(),
  })
  guard a.status == 0 and b.status == 0 and a.stdout == b.stdout and !a.stdout.is_empty() and a.stderr.is_empty() and b.stderr.is_empty() else {
    fail "checker phase observation must preserve actual package status and output; partial results are not reusable"
  }
  let package_names = ["compiled.rs", "image", "proof", "sources"]
  let observed_names = [receipt_name, @package_names]
  guard ([entry.name for entry in fs.children(plain)?] |> sort |> collect) == package_names and
    ([entry.name for entry in fs.children(observed)?] |> sort |> collect) == observed_names else {
    fail "checker phase gate requires exact fresh package inventory"
  }
  for name in package_names {
    let af = fp"{plain}/{name}"
    let bf = fp"{observed}/{name}"
    guard fs.stat(af, follow_symlinks: false)?.kind == "file" and fs.stat(bf, follow_symlinks: false)?.kind == "file" and
      af.read_bytes()? == bf.read_bytes()? else {
      fail f"checker phase observation changed package member {name}"
    }
  }
  let receipt_file = fp"{observed}/{receipt_name}"
  guard fs.stat(receipt_file, follow_symlinks: false)?.kind == "file" else { fail "checker phase receipt is not a regular file" }
  let receipt_bytes = receipt_file.read_bytes()?
  let text = receipt_bytes as Str
  fp"{work}/{receipt_name}".write(receipt_bytes)
  # The canonical Rust receipt has one LF and only unescaped ASCII field names
  # and hex/revision values. Exact key counts reject duplicate-key collapse.
  guard text == f"{text.trim()}\n" and text.lines().len() == 1 and " " not in text and "\t" not in text and "\r" not in text and "\\" not in text else {
    fail "checker phase receipt is not a single canonical JSON row"
  }
  let wrapper = json.decode(text)?
  let decoded = if module_phases {
    let outer = wrapper.require(Map[Any])?
    let outer_keys = ["checker", "format", "module_cache_hits", "module_checked", "module_finalized", "module_visits", "monotonic_wall_ns", "probe_passes", "process_cpu_ns"]
    let module_clock_keys = ["fixedpoint_other", "module_check_inclusive", "module_finalize", "module_orchestration_other", "module_record_setup", "module_solve_inclusive", "probe_body_aggregate", "probe_setup_aggregate"]
    guard (outer.keys() |> sort |> collect) == outer_keys else { fail "module checker receipt outer fields differ" }
    for key in outer_keys {
      let occurrences = if key in ["format", "monotonic_wall_ns", "process_cpu_ns"] { 2 } else { 1 }
      guard text.split(f"\"{key}\":").len() == occurrences + 1 else { fail "module checker receipt duplicate or missing outer field" }
    }
    for name in ["monotonic_wall_ns", "process_cpu_ns"] {
      let raw = outer[name].require(Map[Any])?
      guard (raw.keys() |> sort |> collect) == module_clock_keys else { fail "module checker clock fields differ" }
    }
    for key in module_clock_keys {
      guard text.split(f"\"{key}\":").len() == 3 else { fail "module checker duplicate or missing clock field" }
    }
    let module = wrapper.require(ModuleCheckerReceipt)?
    guard module.format == "xsh-native-checker-module-phases/1" and module.module_checked > 0 and module.module_visits >= module.module_checked and
      module.module_cache_hits == module.module_visits - module.module_checked and
      module.module_finalized == module.module_checked and module.probe_passes >= module.module_checked else {
      fail "module checker receipt lacks a complete actual module/probe inventory"
    }
    let clocks = [module.monotonic_wall_ns, module.process_cpu_ns]
    let parents = [module.checker.monotonic_wall_ns.module_check_aggregate, module.checker.process_cpu_ns.module_check_aggregate]
    for index in range(clocks.len()) {
      let clock = clocks[index]
      let parts = [clock.module_record_setup, clock.module_solve_inclusive, clock.module_finalize, clock.module_orchestration_other,
        clock.probe_setup_aggregate, clock.probe_body_aggregate, clock.fixedpoint_other]
      guard clock.module_check_inclusive == parents[index] and clock.module_check_inclusive >= 0 and (parts |> all . >= 0) and
        clock.module_check_inclusive == clock.module_record_setup + clock.module_solve_inclusive + clock.module_finalize + clock.module_orchestration_other and
        clock.module_solve_inclusive == clock.probe_setup_aggregate + clock.probe_body_aggregate + clock.fixedpoint_other else {
        fail "module checker nested clocks do not reconcile with their parents"
      }
    }
    outer["checker"]
  } else {
    wrapper
  }
  let fields = decoded.require(Map[Any])?
  let top_keys = ["compiled_sha256", "format", "image_sha256", "monotonic_wall_ns", "process_cpu_ns", "proof_identity", "proof_sha256", "source_bundle_sha256"]
  let clock_keys = ["args_domain_and_headers", "check_output_publication", "entry_check_aggregate", "module_check_aggregate", "module_records_prepare", "other_exclusive", "outer_check_inclusive"]
  guard (fields.keys() |> sort |> collect) == top_keys else { fail "checker phase receipt top-level fields differ" }
  for key in top_keys {
    let occurrences = if module_phases and key in ["format", "monotonic_wall_ns", "process_cpu_ns"] { 2 } else { 1 }
    guard text.split(f"\"{key}\":").len() == occurrences + 1 else { fail "checker phase receipt duplicate top-level field" }
  }
  for name in ["monotonic_wall_ns", "process_cpu_ns"] {
    let raw = fields[name].require(Map[Any])?
    guard (raw.keys() |> sort |> collect) == clock_keys else { fail "checker phase clock fields differ" }
  }
  for key in clock_keys {
    guard text.split(f"\"{key}\":").len() == 3 else { fail "checker phase clock duplicate or missing field" }
  }
  let receipt = decoded.require(CheckerPhaseReceipt)?
  let actual = {
    source_bundle_sha256: measure.sha256_file(fp"{observed}/sources")?,
    image_sha256: measure.sha256_file(fp"{observed}/image")?,
    proof_sha256: measure.sha256_file(fp"{observed}/proof")?,
    compiled_sha256: measure.sha256_file(fp"{observed}/compiled.rs")?,
  }
  guard receipt.format == "xsh-native-checker-phases/1" and receipt.proof_identity == f"xsh-native-embedded-v1:{revision}" and
    receipt.source_bundle_sha256 == actual.source_bundle_sha256 and receipt.image_sha256 == actual.image_sha256 and
    receipt.proof_sha256 == actual.proof_sha256 and receipt.compiled_sha256 == actual.compiled_sha256 else {
    fail "checker phase receipt does not bind actual package bytes and revision"
  }
  for clock in [receipt.monotonic_wall_ns, receipt.process_cpu_ns] {
    let parts = [clock.args_domain_and_headers, clock.module_records_prepare, clock.module_check_aggregate, clock.entry_check_aggregate, clock.check_output_publication, clock.other_exclusive]
    guard clock.outer_check_inclusive >= 0 and (parts |> all . >= 0) and
      clock.outer_check_inclusive == clock.args_domain_and_headers + clock.module_records_prepare + clock.module_check_aggregate + clock.entry_check_aggregate + clock.check_output_publication + clock.other_exclusive else {
      fail "checker phase clock does not reconcile with its inclusive parent"
    }
  }
  guard fixture_sha256 == measure.sha256_file(fixture)? and native_sha256 == measure.sha256_file(native)? else { fail "checker phase fixture or translator changed" }
  if module_phases {
    guard receipt.monotonic_wall_ns.outer_check_inclusive <= b.wall_ns and
      receipt.process_cpu_ns.outer_check_inclusive <= b.user_ns + b.system_ns else {
      fail "module checker receipt is inconsistent with actual package launch clocks"
    }
    measure.write_json(fp"{work}/checker-module-clocks.json", {
      plain: {wall_ns: a.wall_ns, user_ns: a.user_ns, system_ns: a.system_ns},
      observed: {wall_ns: b.wall_ns, user_ns: b.user_ns, system_ns: b.system_ns},
      allocation: null, workload_execution: false,
    })
  }
  measure.write_json(fp"{work}/checker-phases-qualification.json", {
    revision, fixture_sha256, native_sha256, package_names, observed_names,
    actual, receipt_sha256: receipt_bytes.sha256().hex(), passed: true,
  })
}

# A tiny real imported-module fixture already used by the whole-program
# traceback qualification. Package only: do not execute these failure paths.
proc qualify_module_checker_receipt(native: Path, root: Path, work: Path, scratch: Path, revision: Str) {
  let scope = fp"{work}/checker-module-phases"
  private_work(scope)
  let fixture_root = fp"{root}/dev/fixtures/native-program"
  let names = ["traceback.xsh", "traceback_outer.xsh", "traceback_inner.xsh"]
  let before = {name: measure.sha256_file(fp"{fixture_root}/{name}")? for name in names}
  qualify_checker_phases(native, root, scope, scratch, revision, fp"{fixture_root}/traceback.xsh", true)
  let after = {name: measure.sha256_file(fp"{fixture_root}/{name}")? for name in names}
  guard before == after else { fail "module checker fixture source inventory changed" }
  measure.write_json(fp"{scope}/fixture-dependencies.json", {revision, names, before, after, passed: true})
}

# The default case translation intentionally excludes the hybrid-only roots.
# Compare the complete ordered diagnostics (including final newline): any new,
# missing, reordered or changed refusal is a failed qualification.
pure expected_regeneration_stderr(file: Str) -> Bytes {
  return b"" when file != "generated_cases.rs"
  bytes.from_text([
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
    "case_hybrid_computed_default: not covered: a call to hybrid_lines_with_default, which is not covered",
    "case_hybrid_float_boundary: not covered: a call to hybrid_float_scale, which is not covered",
    "case_hybrid_hv_vcpu: not covered: ExprModuleCall[darwin.hv_exited]: its effects [process] are admitted only in hybrid translation",
    "case_hybrid_handle_boundary: not covered: ExprModuleCall[FsRoot.read_bytes]: its effects [fs] are admitted only in hybrid translation",
    "case_hybrid_handle_optional: not covered: ExprModuleCall[FsRoot.write]: its effects [fs] are admitted only in hybrid translation",
    "case_hybrid_set: not covered: a call to hybrid_set_leaf, which is not covered",
  ].join("\n") + "\n")
}

proc verify_regeneration(native: Path, root: Path, work: Path, scratch: Path, revision: Str) [fs, process, env, time, error, io] {
  let regenerated = fp"{work}/regenerated"
  private_work(regenerated)
  let tasks = [
    {file: "generated.rs", argv: ["translate", "dev/source_metrics.xsh", "lex_scalars"]},
    {file: "generated_inventory.rs", argv: ["translate", "experiments/native-lex/inventory.xsh", "parse_repository"]},
    {file: "generated_cases.rs", argv: ["translate-cases", "experiments/native-lex/cases.xsh"]},
    {file: "generated_cases_hybrid.rs", argv: ["translate-cases", "--hybrid", "experiments/native-lex/cases.xsh"]},
  ]
  var invalid = false
  var differs = false
  for task in tasks {
    let first = measure.launch([native.display(), @task.argv], root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 180s, scratch)?
    let second = measure.launch([native.display(), @task.argv], root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 180s, scratch)?
    let artifact = fp"{regenerated}/{task.file}"
    artifact.write(first.stdout)
    fp"{regenerated}/{task.file}.repeat".write(second.stdout)
    fp"{regenerated}/{task.file}.stderr".write(first.stderr)
    fp"{regenerated}/{task.file}.repeat.stderr".write(second.stderr)
    let expected_stderr = expected_regeneration_stderr(task.file)
    let expected_match = first.stderr == expected_stderr and second.stderr == expected_stderr
    let repeat_equal = !first.stdout.is_empty() and first.stdout == second.stdout
    let valid = first.status == 0 and second.status == 0 and expected_match and repeat_equal
    let checked_in = fp"{root}/experiments/native-lex/{task.file}"
    let identical = first.stdout == checked_in.read_bytes()?
    invalid = invalid or !valid
    differs = differs or !identical
    measure.write_json(fp"{regenerated}/{task.file}.receipt.json", {
      revision, argv: task.argv, first_status: first.status, repeat_status: second.status,
      stdout_sha256: first.stdout.sha256().hex(), repeat_stdout_sha256: second.stdout.sha256().hex(),
      stderr_sha256: first.stderr.sha256().hex(), repeat_stderr_sha256: second.stderr.sha256().hex(),
      expected_stderr_sha256: expected_stderr.sha256().hex(), checked_in_sha256: measure.sha256_file(checked_in)?,
      expected_match, repeat_equal, valid, identical,
    })
    print f"{task.file}: generated={measure.sha256_file(artifact)?} checked_in={measure.sha256_file(checked_in)?} identical={identical} valid={valid}"
  }
  # Collect every genuine output and dual receipt even when one generator
  # refuses or a table is stale. Never enter qualification with any mismatch.
  guard !invalid else { fail "unexpected generator status, diagnostics or nondeterminism; inspect all four dual receipts. Nothing was promoted" }
  guard !differs else {
    fail "regenerated source differs from checkout; inspect artifacts, review and commit regeneration, then rerun. Nothing was promoted"
  }
}

proc main(...args: List[Str]) [fs, process, env, time, error, io] {
  if args == ["verify-real-stuff"] {
    let root = fs.cwd()?
    let work = fp"{root}/.work/native-program"
    tempdir scratch at fp"{work}/host-identity-scratch" {
      verify_real_stuff_checkout(fp"{work}/stuff", root, scratch)
      let identity = fp"{work}/identity.txt"
      guard fs.stat(identity, follow_symlinks: false)?.kind == "file" else { fail "missing native program identity receipt" }
      let line = f"real_stuff_revision={REAL_STUFF_REVISION}"
      identity.write_atomic(identity.read_text()? + line + "\n")
      print $line
    }
    return
  }
  guard args.len() == 2 and args[0] in ["correctness", "ratchets"] and args[1] == TARGET else {
    fail "expected correctness or ratchets on the pinned x86-64 musl image"
  }
  let host = system.uname()?
  guard host.sysname == "Linux" and host.machine == "x86_64" and env.get("CARGO_BUILD_TARGET")? == TARGET and
    env.get("FORGE_NO_LLVM_FALLBACK")? == "1" and env.get("XSH_CODEGEN")? == "forge" and
    env.get("FORGE_BACKEND")? == "/opt/forge/lib/librustc_codegen_forge.so" else { fail "wrong native qualification host/backend" }
  let root = fs.cwd()?
  let work = fp"{root}/.work/native-program"
  # The container owns private qualification directories. Export only selected
  # evidence to a separate readable tree even on a generator refusal.
  defer { publish_evidence(work) }
  let scratch = fp"{work}/identity-scratch"
  private_work(scratch)
  let revision = env.get("XSH_SOURCE_REVISION")?
  guard revision.byte_len() == 40 else { fail "missing exact tested merge revision" }
  verify_checkout(root, scratch, revision)
  let cargo = process.which("cargo")?
  let cargo_actual = fp"{output(["rustup", "which", "cargo"], root, scratch)?}".resolve()?
  let target = fp"{work}/target"
  let runtime = fp"{target}/{TARGET}/verification"
  let launcher = fp"{target}/{TARGET}/debug/xsh"
  let native = fp"{runtime}/native-lex"
  let interpreter = fp"{runtime}/xsh"
  let forge_backend = fp"{env.get("FORGE_BACKEND")?}"
  let rustc = output(["rustc", "-vV"], root, scratch)?
  env ({CARGO_TARGET_DIR: target.display(), XSH_SOURCE_REVISION: revision, XSH_PREPARED_CACHE: "off"}) {
    let cargo_messages = fp"{work}/native-cargo.jsonl"
    let compile_log = fp"{work}/forge-build.stderr"
    let forge_argv = [FORGE, "build", "--locked", "--profile", "verification", "--target", TARGET, "-p", "xsh", "--features", "native-lex", "--lib", "--bin", "native-lex", "--bin", "xsh", "--message-format=json"]
    let forge_command = process.command_argv(FORGE, forge_argv, cwd: root, stdout: cargo_messages, stderr: compile_log, timeout: 1800s)
    let compiled = process.run(forge_command)?
    guard compiled.ok else { fail "pinned Forge runtime build failed; inspect forge-build.stderr" }
    # Qualification only: execute the existing leaf/direct/native boundary parity test
    # in the same strict Forge verification runtime, with native-lex compiled in.
    let unit_argv = [FORGE, "test", "--locked", "--profile", "verification", "--target", TARGET, "-p", "xsh", "--lib", "--features", "native-lex", "leaf_calls_agree_with_frames", "--", "--format", "pretty"]
    let unit = measure.launch(unit_argv, root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}, [], 1800s, scratch)?
    fp"{work}/native-feature-unit.stdout.txt".write(unit.stdout)
    fp"{work}/native-feature-unit.stderr".write(unit.stderr)
    let unit_lines = (unit.stdout as Str).lines()
    let observed = unit_lines |> where .starts_with("test ") and .ends_with("::leaf_calls_agree_with_frames ... ok") |> collect
    let running = unit_lines |> where .starts_with("running ") and (.ends_with(" test") or .ends_with(" tests")) |> collect
    let summaries = unit_lines |> where .starts_with("test result: ") |> collect
    let passed = unit.status == 0 and running == ["running 1 test"] and observed.len() == 1 and summaries.len() == 1 and
      summaries[0].starts_with("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;")
    measure.write_json(fp"{work}/native-feature-unit.json", {revision, target: TARGET, profile: "verification", feature: "native-lex", argv: unit_argv,
      status: unit.status, observed: observed, running, summaries, passed, stdout_sha256: unit.stdout.sha256().hex(), stderr_sha256: unit.stderr.sha256().hex()})
    guard passed else { fail "native-lex feature unit gate must run and pass exactly one leaf_calls_agree_with_frames test" }
    let cache_source = fp"{root}/src/native_executable_cache.rs"
    let cache_source_sha = measure.sha256_file(cache_source)?
    let cache_argv = [FORGE, "test", "--locked", "--profile", "verification", "--target", TARGET, "-p", "xsh", "--lib", "--features", "native-lex", "native_executable_cache::tests::", "--", "--format", "pretty", "--test-threads=1"]
    let cache_unit = measure.launch(cache_argv, root, {LC_ALL: "C", XSH_PREPARED_CACHE: "off"}, [], 1800s, scratch)?
    fp"{work}/native-cache-unit.stdout.txt".write(cache_unit.stdout)
    fp"{work}/native-cache-unit.stderr".write(cache_unit.stderr)
    let cache_lines = (cache_unit.stdout as Str).lines()
    let cache_tests = cache_lines |> where .starts_with("test ") and !.starts_with("test result: ") |> sort |> collect
    let expected_tests = [
      "test native_executable_cache::tests::concurrent_identical_publish_has_one_verified_winner ... ok",
      "test native_executable_cache::tests::links_and_unsafe_mode_refused ... ok",
      "test native_executable_cache::tests::same_size_corrupt_winner_refused_without_repair ... ok",
      "test native_executable_cache::tests::stale_identity_and_invalid_enrollment_do_not_write ... ok",
      "test native_executable_cache::tests::verified_snapshot_and_exact_duplicate ... ok",
    ]
    let cache_running = cache_lines |> where .starts_with("running ") and (.ends_with(" test") or .ends_with(" tests")) |> collect
    let cache_summaries = cache_lines |> where .starts_with("test result: ") |> collect
    let cache_source_after = measure.sha256_file(cache_source)?
    let cache_passed = cache_unit.status == 0 and cache_running == ["running 5 tests"] and cache_tests == expected_tests and cache_summaries.len() == 1 and
      cache_summaries[0].starts_with("test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured;") and cache_source_after == cache_source_sha
    measure.write_json(fp"{work}/native-cache-unit.json", {revision, target: TARGET, profile: "verification", feature: "native-lex", argv: cache_argv,
      status: cache_unit.status, expected: expected_tests, observed: cache_tests, running: cache_running, summaries: cache_summaries, passed: cache_passed,
      source_sha256: cache_source_sha, source_after_sha256: cache_source_after, stdout_sha256: cache_unit.stdout.sha256().hex(), stderr_sha256: cache_unit.stderr.sha256().hex()})
    guard cache_passed else { fail "native executable cache unit gate requires exact five verified tests" }
    qualify_manifest_units(root, work, scratch, revision, "runner::native_program::tests", "native-manifest-unit", [
      "runner::native_program::tests::package_capture_preserves_native_package_and_replays_exact_sources",
      "runner::native_program::tests::captured_manifest_uses_loaded_bytes_not_a_second_load",
      "runner::native_program::tests::captured_shadow_absence_rejects_a_new_earlier_candidate",
      "runner::native_program::tests::captured_stdlib_copy_must_remain_equal_to_the_embedded_library",
      "runner::native_program::tests::unavailable_entry_and_help_projection_do_not_capture_a_manifest",
      "runner::native_program::tests::captured_project_discovery_precedes_parsed_entry_callback",
      "runner::native_program::tests::capture_records_project_roots_and_literal_alias_without_admitting_them",
      "runner::native_program::tests::embedded_proof_routes_are_revision_bound_and_fail_closed",
      "runner::native_program::tests::unrevisioned_package_keeps_full_verification",
    ])
    qualify_manifest_units(root, work, scratch, revision, "project::tests", "project-discovery-unit", [
      "project::tests::project_module_roots_come_from_the_nearest_config_above_the_entry",
      "project::tests::observed_relative_config_walk_records_cwd_and_exhaustion_without_selection",
      "project::tests::observed_config_walk_uses_the_same_selection_and_stops_at_the_nearest_file",
      "project::tests::observed_config_walk_distinguishes_nonregular_dangling_and_metadata_error",
      "project::tests::parent_components_cancel_before_the_walk",
      "project::tests::a_relative_entry_keeps_a_project_config_relative_to_the_working_directory",
      "project::tests::an_entry_without_a_config_has_no_project_roots",
      "project::tests::a_malformed_config_is_an_error_not_an_empty_module_path",
      "project::tests::selected_config_read_observation_preserves_nearest_prefix_and_root_order",
      "project::tests::selected_config_read_refuses_aliases_and_mixed_read_samples",
      "project::tests::selected_config_observation_refuses_oversize_and_preserves_read_failures",
    ])
    qualify_manifest_units(root, work, scratch, revision, "runner::native_program::static_reuse_characterization_tests", "static-reuse-characterization-unit", [
      "runner::native_program::static_reuse_characterization_tests::literal_screen_does_not_change_ordinary_package_or_execution",
      "runner::native_program::static_reuse_characterization_tests::screen_reports_source_loading_and_runtime_identity_without_running_them",
      "runner::native_program::static_reuse_characterization_tests::screen_refuses_retained_uninvoked_and_nested_callable_routes",
      "runner::native_program::static_reuse_characterization_tests::screen_refuses_prepared_module_driver_and_byte_main_dispatch",
      "runner::native_program::static_reuse_characterization_tests::static_screen_is_independent_of_project_config_eligibility",
    ])
    qualify_manifest_units(root, work, scratch, revision, "runner::native_program::entry_observation_sidecar_tests", "entry-observation-sidecar-unit", [
      "runner::native_program::entry_observation_sidecar_tests::entry_observation_binds_existing_package_without_another_load",
      "runner::native_program::entry_observation_sidecar_tests::entry_observation_refuses_unqualified_context_and_resolution_rows",
      "runner::native_program::entry_observation_sidecar_tests::fixed_stuff_observation_is_historical_and_v1_still_refuses",
      "runner::native_program::entry_observation_sidecar_tests::entry_observation_refuses_package_or_proof_identity_mismatch",
    ])
    qualify_manifest_units(root, work, scratch, revision, "runner::selected_entry_observation_tests", "selected-entry-observation-unit", [
      "runner::selected_entry_observation_tests::ordinary_selected_entry_observes_checked_arguments_and_refuses_other_routes",
    ])
    qualify_manifest_units(root, work, scratch, revision, "dense_bool_reads_and_writes_preserve_native_semantics", "native-dense-bool-unit", [
      "runtime::eval::native_lex::dense_bool_reads_and_writes_preserve_native_semantics",
    ])
    qualify_manifest_units(root, work, scratch, revision, "nested_row_store_copies_only_a_shared_row", "native-dense-row-unit", [
      "runtime::eval::native_lex::nested_row_store_copies_only_a_shared_row",
    ])
    qualify_manifest_units(root, work, scratch, revision, "dense_list_reads_and_writes_preserve_snapshots", "native-dense-list-unit", [
      "runtime::eval::native_lex::dense_list_reads_and_writes_preserve_snapshots",
    ])
    qualify_real_stuff_observation(root, work, scratch, revision)
    for file in [native, interpreter] { verify_static(file, root, scratch) }
    let expected = f"({revision})"
    guard output([interpreter.display(), "--version"], root, scratch)?.ends_with(expected) else {
      fail "matched interpreter must come from the exact clean source revision"
    }
    verify_regeneration(native, root, work, scratch, revision)
    qualify_checker_phases(native, root, work, scratch, revision, fp"{root}/dev/fixtures/native-program/width-spread.xsh", false)
    qualify_module_checker_receipt(native, root, work, scratch, revision)
    let differential = measure.launch([native.display(), "compare"], root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 180s, scratch)?
    fp"{work}/native-compare.txt".write(differential.stdout)
    fp"{work}/native-compare.stderr".write(differential.stderr)
    guard differential.status == 0 else { fail "native-lex differential inputs disagree" }
    let hybrid = measure.launch([native.display(), "compare-cases", "--hybrid", "experiments/native-lex/cases.xsh"], root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 180s, scratch)?
    fp"{work}/native-compare-hybrid.txt".write(hybrid.stdout)
    fp"{work}/native-compare-hybrid.stderr".write(hybrid.stderr)
    guard hybrid.status == 0 else { fail "hybrid native-lex differential inputs disagree" }
    let snapshot = measure.launch([native.display(), "translate", "experiments/native-lex/cases.xsh", "record_argument_snapshot"], root, {XSH_PREPARED_CACHE: "off", LC_ALL: "C"}, [], 180s, scratch)?
    fp"{work}/record-snapshot-refusal.stderr".write(snapshot.stderr)
    measure.write_json(fp"{work}/record-snapshot-refusal.json", {status: snapshot.status, stdout_sha256: snapshot.stdout.sha256().hex(), stderr_sha256: snapshot.stderr.sha256().hex()})
    guard snapshot.status != 0 and snapshot.stdout.is_empty() and "a write inside an operand" in snapshot.stderr as Str else {
      fail "native record snapshot must retain its specific operand-write refusal"
    }
    # The documented cargo dev alias uses plain Cargo for its bootstrap.
    # Warm that actual launcher only after the generators reproduce, but
    # do not substitute a direct adapter for the timed invocation.
    checked([cargo.display(), "dev", "--help"])
    verify_static(launcher, root, scratch)
    guard output([launcher.display(), "--version"], root, scratch)?.ends_with(expected) else {
      fail "launcher must come from the exact clean source revision"
    }
    let identity = {
      revision: revision,
      target: TARGET,
      profile: "verification",
      launcher: "warmed plain Cargo dev alias; actual cargo launch measured",
      rustc: rustc,
      cargo_proxy_sha256: measure.sha256_file(cargo)?,
      cargo_sha256: measure.sha256_file(cargo_actual)?,
      cargo_messages_sha256: measure.sha256_file(cargo_messages)?,
      launcher_sha256: measure.sha256_file(launcher)?,
      builder_sha256: measure.sha256_file(native)?,
      interpreter_sha256: measure.sha256_file(interpreter)?,
      forge_sha256: measure.sha256_file(p"/opt/forge/bin/forge")?,
      forge_backend_sha256: measure.sha256_file(forge_backend)?,
    }
    measure.write_json(fp"{work}/runtime-identity.json", identity)
    let input = fp"{work}/real-xsh.json"
    let scopes = if args[0] == "ratchets" { ["inventory", "interruptions", "scanner", "width", "ratchets"] } else { ["inventory", "interruptions", "scanner", "width"] }
    var failed = false
    for scope in scopes {
      let dest = fp"{work}/qualify-{scope}"
      private_work(dest)
      let argv = [XSH, "dev/ci_native_program.xsh", "--", "correctness", "--scope", scope, "--work", dest.display(), "--interpreter", interpreter.display(), "--cargo", cargo.display(), "--inventory", input.display(), "--xts", fp"{work}/xts".display()]
      let command = argv.require(NonEmpty[Str])?
      let status = run.status @command ?
      print f"whole-program {scope}: {status.shell_code()?}"
      failed = failed or !status.ok
    }
    guard !failed else { fail "nonzero whole-program correctness scope; do not qualify or time" }
    if args[0] == "ratchets" {
      let cpus = process.affinity()?
      guard !cpus.is_empty() else { fail "no CPU for matched timings" }
      let timing = fp"{work}/qualify-timing"
      private_work(timing)
      fp"{work}/affinity.txt".write(f"allowed: {[f"{cpu}" for cpu in cpus].join(",")}\nselected: {cpus[0]}\n")
      checked(["taskset", "-c", f"{cpus[0]}", XSH, "dev/ci_native_program.xsh", "--", "measure", "--work", timing.display(), "--interpreter", interpreter.display(), "--cargo", cargo.display()])
    }
    verify_checkout(root, scratch, revision)
    guard identity.cargo_proxy_sha256 == measure.sha256_file(cargo)? and identity.cargo_sha256 == measure.sha256_file(cargo_actual)? and
      identity.cargo_messages_sha256 == measure.sha256_file(cargo_messages)? and identity.launcher_sha256 == measure.sha256_file(launcher)? and
      identity.builder_sha256 == measure.sha256_file(native)? and identity.interpreter_sha256 == measure.sha256_file(interpreter)? and
      identity.forge_sha256 == measure.sha256_file(p"/opt/forge/bin/forge")? and
      identity.forge_backend_sha256 == measure.sha256_file(forge_backend)? else {
      fail "qualification changed the pinned native runtime or actual non-generated launcher"
    }
    print "whole-program qualification completed with unchanged runtime identity"
  }
}
