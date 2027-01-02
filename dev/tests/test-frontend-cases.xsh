use leases
use performance.frontend_cases as cases
use performance.frontend_run as frontend
use performance.inference_measurement as measurement
use performance.inference_workloads as workloads

type Evidence = {
  directories: Map[Path],
  frontend_rows: Map[measurement.ProcessRow],
  runtime_rows: Map[measurement.ProcessRow],
  phase_diagnostics: Map[measurement.PhaseDiagnostic],
}

proc refusal(outcome: Result[Any, Error]) -> Str {
  match outcome {
    Ok(_) => "accepted"
    Err(failure) => failure.message
  }
}

# Whether `outcome` failed with a check failure, which exits 1.
proc failed_check(outcome: Result[Any, Error]) -> Bool {
  match outcome {
    Err(frontend.FrontendError.Failure {..}) => true
    else => false
  }
}

pure row(stdout: Bytes, status: Int? = 0, stderr = b"", timed_out = false, effects: Map[Str] = {}) -> measurement.ProcessRow {
  measurement.ProcessRow(status:, timed_out:, stdout:, stderr:, effects:)
}

# A frontend-stats record for `entry` with 64 lowered functions. `edits` are
# replacements applied to its JSON text; `tokens_active` and `duplicate`
# change the stage list.
pure frontend_json(entry: Str, edits: List[List[Str]] = [], tokens_active = true, duplicate = false) -> Bytes {
  var stages = [f"""{{"name": "{name}", "alloc_count": 3, "alloc_bytes": 40, "retained_bytes": 120, "peak_bytes": 200, "item_count": 64, "tracking_active": {tokens_active or name != "tokens"}}}""" for name in measurement.ALLOCATION_STAGES]
  if duplicate { stages += [stages[0]] }
  let work = ["\"" + name + "\": 2" for name in measurement.METRIC_FIELDS]
  var text = f"""{{"files": [{{"path": "{entry}", "semantic_retained_bytes": 80, "function_body_check_entries": 64, "diagnostics": 0, "lowered_blocker_events": 0, "reconcile_delta": 0, "retained_after_drop_bytes": 120, "lowered_constructed_functions": 64, "inference_work": {{{work.join(", ")}}}, "stages": [{stages.join(", ")}]}}]}}"""
  for edit in edits { text = text.replace(edit[0], with: edit[1]) }
  bytes.from_text(text)
}

proc evidence(workload: workloads.InferenceWorkload, directories: Map[Path]) [error] -> Result[Evidence, Error] {
  let runtime = row(workload.expected_stdout)
  let phase_times: Map[Int] = {preparation_inclusive: 10, preparation_other_exclusive: 1}
  let phases = measurement.PhaseDiagnostic(status: 0, stdout_bytes: workload.expected_stdout.len(),
    stdout_sha256: measurement.validate_output(runtime, workload.expected_stdout)?.stdout_sha256, stderr_bytes: 0,
    wall_time_ns: phase_times, cpu_time_ns: phase_times)
  var frontend_rows: Map[measurement.ProcessRow] = {
    variant: row(frontend_json(fp"{directory}/{workload.entry}".display()))
    for {key: variant, value: directory} in directories
  }
  Ok(Evidence(directories:, frontend_rows:, runtime_rows: {annotated: runtime, reduced: runtime},
    phase_diagnostics: {annotated: phases, reduced: phases}))
}

proc validate(workload: workloads.InferenceWorkload, given: Evidence) [fs, error] -> Result[cases.CaseEvidence, Error] {
  cases.validate_case_evidence(workload, ...given)
}

# `given` with the reduced variant's frontend row replaced.
pure with_frontend(given: Evidence, reduced: measurement.ProcessRow) -> Evidence {
  var rows = given.frontend_rows
  rows["reduced"] = reduced
  Evidence(directories: given.directories, frontend_rows: rows, runtime_rows: given.runtime_rows, phase_diagnostics: given.phase_diagnostics)
}

# `given` with the reduced variant's runtime row replaced.
pure with_runtime(given: Evidence, reduced: measurement.ProcessRow) -> Evidence {
  var rows = given.runtime_rows
  rows["reduced"] = reduced
  Evidence(directories: given.directories, frontend_rows: given.frontend_rows, runtime_rows: rows, phase_diagnostics: given.phase_diagnostics)
}

# `given` with the reduced variant's phase diagnostic replaced.
pure with_phases(given: Evidence, reduced: measurement.PhaseDiagnostic) -> Evidence {
  var rows = given.phase_diagnostics
  rows["reduced"] = reduced
  Evidence(directories: given.directories, frontend_rows: given.frontend_rows, runtime_rows: given.runtime_rows, phase_diagnostics: rows)
}

type Prepared = {workload: workloads.InferenceWorkload, directories: Map[Path], root: Path}

proc prepare(ctx: TestContext, name: Str, tier = "edit") [fs, error] -> Result[Prepared, Error] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  let directories = cases.prepare_cases(tier, fp"{root}/sources")?
  let workload = cases.representatives(tier)?[0]
  Ok(Prepared(workload:, directories: directories.get(workload.name)?, root:))
}

# A private checkout whose native lease file exists, with nothing held.
proc lease_file(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/.git".mkdir()
  Ok(fp"{leases.ensure_lease_files(root)?}/native-suite.lock")
}

proc quarantined(lease: Path) [fs, error] -> Result[Bool, Error] {
  Ok(leases.entry_kind(leases.marker_path(lease))? != null or !lease.read_bytes()?.is_empty())
}

test test_frontend_scenario_quarantines_process_and_preserves_failure_status { |ctx|
  let lease = lease_file(ctx, "quarantine")?
  let cwd = test.temp_dir(ctx, name: "quarantine-cwd")?
  let marker = leases.marker_path(lease).display()
  let state = measurement.SamplerState(lease_file: lease, expected_stdout: null)
  # The child sees the quarantine that its launch published.
  let observed = frontend.sample(state, ["/bin/sh", "-c", "cat \"$1\"; test -f \"$2\"", "sh", lease.display(), marker], cwd, {}, 60)?
  assert observed.stdout == b"cleanup-unresolved: util-linux frontend diagnostic process launch\n"
  assert !quarantined(lease)?
  let failed = frontend.sample(state, ["/bin/sh", "-c", "printf 'diagnostic detail' >&2; exit 1"], cwd, {}, 60)
  assert failed_check(failed)
  assert refusal(failed) == "frontend diagnostic failed: argv=['/bin/sh', '-c', \"printf 'diagnostic detail' >&2; exit 1\"] status=1 stderr=b'diagnostic detail'"
  assert !quarantined(lease)?
  for code in [2, 130] {
    assert failed_check(frontend.sample(state, ["/bin/sh", "-c", f"exit {code}"], cwd, {}, 60))
  }

  assert failed_check(frontend.sample(state, ["/bin/sh", "-c", "kill -TERM $$"], cwd, {}, 60))
  assert !quarantined(lease)?
}

test test_frontend_sampler_treats_unfinished_timeout_as_incomplete { |ctx|
  let cwd = test.temp_dir(ctx, name: "timeout")?
  let pid_file = fp"{test.temp_dir(ctx, name: "timeout-pid")?}/pid"
  let started = time.monotonic()?
  let observed = frontend.invoke(["/bin/sh", "-c", "echo $$ > \"$1\"; sleep 30 & sleep 30", "sh", pid_file.display()], cwd, {}, 1)?
  assert observed.timed_out and observed.status == -9
  assert time.monotonic()? - started < 10000000000
  # The whole group is gone, the background sleep included.
  let leader = pid_file.read_text()?.trim() as Int
  var alive = true
  for _ in range(200) {
    alive = process.kill_group(leader, "0") is Ok(_)
    break unless alive
    time.sleep(10ms)
  }

  assert !alive
  let outcome = frontend.checked_row(measurement.SamplerState(lease_file: null, expected_stdout: null), ["tool"], observed)
  assert refusal(outcome) == "frontend diagnostic timed out before completion"
  assert !failed_check(outcome)
  let unobserved = frontend.checked_row(measurement.SamplerState(lease_file: null, expected_stdout: null), ["tool"], row(b"", status: null))
  assert refusal(unobserved) == "frontend diagnostic did not report a child status" and !failed_check(unobserved)
}

test test_frontend_sampler_rejects_wrong_phase_output_as_failure {
  let state = measurement.SamplerState(lease_file: null, expected_stdout: b"expected")
  let wrong = frontend.checked_row(state, ["tool"], row(b"wrong"))
  assert failed_check(wrong) and refusal(wrong) == "frontend diagnostic output differs from the oracle"
  assert frontend.checked_row(state, ["tool"], row(b"expected"))?.stdout == b"expected"
  let noisy = frontend.checked_row(state, ["tool"], row(b"expected", stderr: b"warning"))
  assert failed_check(noisy) and refusal(noisy) == "frontend diagnostic emitted errors or left effects"
  let effects = frontend.checked_row(state, ["tool"], row(b"expected", effects: {x: "absent -> dir 493"}))
  assert failed_check(effects)
}

test test_group_cleanup_treats_eperm_as_gone_only_after_the_leader_is_reaped {
  # ESRCH says no process of the group is left, with or without the status.
  assert frontend.group_cleanup_problem(3, "process does not exist", leader_reaped: true) == null
  assert frontend.group_cleanup_problem(3, "process does not exist", leader_reaped: false) == null
  # Darwin can report EPERM for a group whose last member is exiting; once we
  # hold the leader's status, the group we created is gone.
  assert frontend.group_cleanup_problem(1, "permission denied", leader_reaped: true) == null
  # Before the leader is reaped the group may still exist, so fail closed.
  assert frontend.group_cleanup_problem(1, "permission denied", leader_reaped: false) == "permission denied"
  assert frontend.group_cleanup_problem(22, "invalid argument", leader_reaped: true) == "invalid argument"
  assert frontend.group_cleanup_problem(null, "process-kill failed", leader_reaped: true) == "process-kill failed"
}

test test_invoke_reports_effects_status_and_exactly_the_given_environment { |ctx|
  let cwd = test.temp_dir(ctx, name: "effects")?
  fp"{cwd}/kept".write("kept\n")
  fp"{cwd}/changed".write("before\n", mode: 0o644)
  let script = r"""umask 022; printf '%s|%s|%s' "$ONLY" "${HOME-unset}" "$(pwd)"; printf after > changed; mkdir made; ln -s kept link; printf oops >&2; exit 3"""
  let observed = frontend.invoke(["/bin/sh", "-c", script], cwd, {ONLY: "value", PATH: "/usr/bin:/bin"}, 60)?
  assert observed.stdout == bytes.from_text(f"value|unset|{cwd.resolve()?}")
  assert observed.stderr == b"oops" and observed.status == 3 and !observed.timed_out
  assert observed.effects.keys() == ["changed", "link", "made"]
  assert observed.effects.get("made")? == "absent -> dir 493"
  # macOS gives a symlink the umask's mode, so only Linux pins 0777.
  let link_mode = if system.uname()?.sysname == "Linux" { 511 } else { 493 }
  assert observed.effects.get("link")? == f"absent -> link {link_mode} kept"
  assert observed.effects.get("changed")?.starts_with("file 420 ")
  let signalled = frontend.invoke(["/bin/sh", "-c", "kill -TERM $$"], cwd, {}, 60)?
  assert signalled.status == -15 and signalled.effects.is_empty()
  let missing = frontend.invoke(["/nonexistent/tool"], cwd, {}, 60)
  assert refusal(missing) == "[Errno 2] No such file or directory: '/nonexistent/tool'" and !failed_check(missing)
  assert frontend.invoke(["sh", "-c", "exit 4"], cwd, {PATH: "/usr/bin:/bin"}, 60)?.status == 4
  assert frontend.invoke(["sh", "-c", "exit 4"], cwd, {}, 60) is Err(_)
}

# A sampler stand-in whose every run prints the wrong output. It first checks
# that the call runs a source entry, in that source, unleased, fresh and with
# the scenario's timeout.
proc wrong_output(state: measurement.SamplerState, argv: List[Str], cwd: Path, environment: Map[Str], timeout_seconds: Int) [fs, error] -> Result[measurement.ProcessRow, Error] {
  guard state.lease_file == null and argv[-1].starts_with(f"{cwd}/") else { fail "unexpected sampler call" }
  guard (environment.get("XSH_PREPARED_CACHE") ?? "") == "off" and timeout_seconds == 60 else { fail "unexpected sampler environment" }
  Ok(row(b"wrong output"))
}

test test_frontend_scenario_rejects_wrong_runtime_output { |ctx|
  let root = test.temp_dir(ctx, name: "wrong-output")?.resolve()?
  fp"{root}/xsh".write("")
  fp"{root}/xsht".write("")
  let sampler = measurement.Sampler(wrong_output, measurement.SamplerState(lease_file: null, expected_stdout: null))
  let outcome = frontend.check_frontend(fp"{root}/xsh", fp"{root}/xsht", root, sampler)
  assert failed_check(outcome)
  assert refusal(outcome) == "dependency-chain-chain-64 annotated runtime output differs from the oracle"
  assert fs.children(root)? |> all { .name in ["xsh", "xsht"] }
  assert refusal(frontend.check_frontend(p"xsh", fp"{root}/xsht", root, sampler)) == "frontend products must be absolute regular files"
  assert refusal(frontend.check_frontend(fp"{root}/xsh", fp"{root}/xsht", fp"{root}/missing", sampler)) == "frontend scratch must be an existing absolute directory"
}

test test_command_line_matches_the_python_argparse_parser {
  let usage = "usage: frontend_scenario.xsh [-h] --xsh XSH --xsht XSHT --scratch SCRATCH\nfrontend_scenario.xsh: error: "
  let parsed = frontend.parse_request(["--xsh=/a/./b/", "--xsht", "/c", "--scr", "/d//e"])?
  assert parsed.xsh == p"/a/b" and parsed.xsht == p"/c" and parsed.scratch == p"/d/e"
  assert refusal(frontend.parse_request([])) == usage + "the following arguments are required: --xsh, --xsht, --scratch\n"
  assert refusal(frontend.parse_request(["--xs", "a"])) == usage + "ambiguous option: --xs could match --xsh, --xsht\n"
  assert refusal(frontend.parse_request(["--xsh"])) == usage + "argument --xsh: expected one argument\n"
  assert refusal(frontend.parse_request(["--xsh", "a", "--xsht", "b", "--scratch", "c", "x", "--", "y"])) == usage + "unrecognized arguments: x -- y\n"
  assert refusal(frontend.parse_request(["-h"])).starts_with("help:usage: ")
}

test test_closed_tiers_select_existing_small_generators_without_scaling_claim {
  let edit = cases.representatives("edit")?
  let change = cases.representatives("change")?
  assert edit.len() == 2 and change.len() == 8
  assert edit |> all { |item| item in change }
  assert (change |> map .family |> sort()) == ["alias-chain", "dependency-chain", "finite-overload-chain", "generic-stream",
    "higher-order-composition", "module-diamond", "records", "recursive-effect-component"]
  assert change |> all { .size == 64 }
  for tier in ["full", "scenario", "", "Edit"] {
    assert refusal(cases.representatives(tier)) == f"'{tier}' is not a valid FrontendTier"
  }
}

test test_import_diamond_sources_and_work_units_remain_bound_to_generator { |ctx|
  let root = test.temp_dir(ctx, name: "diamond")?.resolve()?
  let directories = cases.prepare_cases("change", fp"{root}/sources")?
  for workload in cases.representatives("change")? {
    cases.validate_sources(workload, directories.get(workload.name)?)
  }

  let workload = (cases.representatives("change")? |> where .family == "module-diamond")[0]
  let inputs = cases.diagnostic_inputs(workload, directories.get(workload.name)?.get("reduced")?, xsh: p"/products/xsh",
    xsht: p"/products/xsht", phase_report: fp"{root}/phases")?
  assert inputs.source_files == 130 and inputs.input_units == 64
  assert inputs.expected_stdout == b"128\n"
  assert inputs.required_profile == "verification"
  assert inputs.frontend_argv[1..3] == ["frontend-stats", "--json"]
  assert inputs.phase_argv[1..3] == ["runtime-stats", "--json"]
  assert inputs.required_disposal_controls |> all { |control| "frontend" in control and "drop" in control }
}

test test_nonzero_after_drop_retention_is_valid_but_does_not_prove_disposal_execution { |ctx|
  let prepared = prepare(ctx, "retention")?
  let result = validate(prepared.workload, evidence(prepared.workload, prepared.directories)?)?
  assert result.input_units == 64
  assert result.variants.get("reduced")?.frontend.retained_after_frontend_drop_bytes == 120
  assert !result.frontend_disposal_execution_complete and !result.scaling_complete
  assert result.logical_evidence_shape == prepared.workload.logical_evidence_shape
}

test test_missing_or_mismatched_annotation_variants_reject { |ctx|
  let prepared = prepare(ctx, "variants")?
  let given = evidence(prepared.workload, prepared.directories)?
  var directories: Map[Path] = {}
  directories["annotated"] = given.directories.get("annotated")?
  var frontend_rows: Map[measurement.ProcessRow] = {}
  frontend_rows["annotated"] = given.frontend_rows.get("annotated")?
  var runtime_rows: Map[measurement.ProcessRow] = {}
  runtime_rows["annotated"] = given.runtime_rows.get("annotated")?
  var phase_diagnostics: Map[measurement.PhaseDiagnostic] = {}
  phase_diagnostics["annotated"] = given.phase_diagnostics.get("annotated")?
  let trimmed: List[Evidence] = [
    Evidence(directories:, frontend_rows: given.frontend_rows, runtime_rows: given.runtime_rows, phase_diagnostics: given.phase_diagnostics),
    Evidence(directories: given.directories, frontend_rows:, runtime_rows: given.runtime_rows, phase_diagnostics: given.phase_diagnostics),
    Evidence(directories: given.directories, frontend_rows: given.frontend_rows, runtime_rows:, phase_diagnostics: given.phase_diagnostics),
    Evidence(directories: given.directories, frontend_rows: given.frontend_rows, runtime_rows: given.runtime_rows, phase_diagnostics:),
  ]
  for item in trimmed {
    assert "both annotation variants" in refusal(validate(prepared.workload, item))
  }

}

test test_runtime_and_phase_outputs_must_match_workload_specific_result { |ctx|
  let prepared = prepare(ctx, "outputs")?
  let given = evidence(prepared.workload, prepared.directories)?
  let runtime = given.runtime_rows.get("reduced")?
  let front = given.frontend_rows.get("reduced")?
  let phases = given.phase_diagnostics.get("reduced")?
  let mutated: List[Evidence] = [
    with_runtime(given, {...runtime, stdout: b"42\n"}),
    with_frontend(given, {...front, status: 2}),
    with_frontend(given, {...front, timed_out: true}),
    with_frontend(given, {...front, stderr: b"failed"}),
    with_runtime(given, {...runtime, effects: {unexpected: "file"}}),
    with_phases(given, {...phases, stdout_sha256: "unrelated"}),
    with_phases(given, {...phases, stdout_bytes: 0}),
  ]
  for item in mutated {
    assert validate(prepared.workload, item) is Err(_)
  }
}

test test_check_lower_allocation_and_disposal_failures_cannot_qualify { |ctx|
  let prepared = prepare(ctx, "frontend")?
  let given = evidence(prepared.workload, prepared.directories)?
  let entry = fp"{prepared.directories.get("reduced")?}/{prepared.workload.entry}".display()
  let variants = [
    frontend_json(entry, edits: [["\"diagnostics\": 0", "\"diagnostics\": 1"]]),
    frontend_json(entry, edits: [["\"lowered_blocker_events\": 0", "\"lowered_blocker_events\": 1"]]),
    frontend_json(entry, edits: [["\"reconcile_delta\": 0", "\"reconcile_delta\": 1"]]),
    frontend_json(entry, edits: [["\"evidence_nodes\": 2", "\"evidence_nodes\": 0"]]),
    frontend_json(entry, edits: [["\"output_type_nodes\": 2, ", ""]]),
    frontend_json(entry, tokens_active: false),
    frontend_json(entry, duplicate: true),
    frontend_json(entry, edits: [["\"retained_after_drop_bytes\": 120", "\"retained_after_drop_bytes\": 0"]]),
    frontend_json(entry, edits: [["\"lowered_constructed_functions\": 64", "\"lowered_constructed_functions\": 63"]]),
    frontend_json(entry, edits: [[entry, "/different/main.xsh"]]),
  ]
  for stdout in variants {
    assert validate(prepared.workload, with_frontend(given, row(stdout))) is Err(_)
  }

  assert validate(prepared.workload, with_frontend(given, row(frontend_json(entry)))) is Ok(_)
}

test test_source_or_oracle_mutation_and_links_reject { |ctx|
  let prepared = prepare(ctx, "mutation")?
  let changed = {...prepared.workload, expected_stdout: b"changed\n"}
  assert "generator" in refusal(cases.validate_sources(changed, prepared.directories))
  let entry = fp"{prepared.directories.get("reduced")?}/{prepared.workload.entry}"
  entry.write("print \"64\"\n")
  assert refusal(cases.validate_sources(prepared.workload, prepared.directories)) == "frontend source map changed"
  entry.remove()
  entry.symlink(to: fp"{prepared.directories.get("annotated")?}/{prepared.workload.entry}")
  assert "symlink" in refusal(cases.validate_sources(prepared.workload, prepared.directories))
}

test test_linked_parent_and_existing_inputs_are_never_overwritten { |ctx|
  let root = test.temp_dir(ctx, name: "linked")?.resolve()?
  let alias = fp"{root}/alias"
  alias.symlink(to: root)
  assert refusal(cases.prepare_cases("edit", fp"{alias}/sources")) == "frontend input parent must be an existing nonsymlink directory"
  assert refusal(cases.prepare_cases("edit", fp"{root}/missing/sources")) == "frontend input parent must be an existing nonsymlink directory"
  let directories = cases.prepare_cases("edit", fp"{root}/sources")?
  let workload = cases.representatives("edit")?[0]
  assert "File exists" in refusal(cases.prepare_cases("edit", fp"{root}/sources"))
  cases.validate_sources(workload, directories.get(workload.name)?)
}
