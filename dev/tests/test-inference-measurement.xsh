use performance.inference_measurement as measurement
use performance.inference_workloads as workloads

const CHECK_TIMING = "xsht check: 1 file in 0.01s (thread time by stage: discover 0.00s, load 0.00s, check 0.00s, lower 0.00s)\n"

# The phases a fake runtime-stats report times; the last is untimed.
const REPORT_PHASES = """{"preparation_inclusive": 31, "project_parse_load_exclusive": 3, "check_solve_fact_build_exclusive": 7, "declaration_publication_exclusive": 5, "lower_verify_install_exclusive": 4, "preparation_other_exclusive": 12, "execution_finish_exclusive": 19, "diagnostic_finish_exclusive": null"""

pure observation(stdout: Bytes, status: Int? = 0, stderr = b"", timed_out = false, effects: Map[Str] = {}) -> measurement.ProcessRow {
  measurement.ProcessRow(status:, timed_out:, stdout:, stderr:, effects:)
}

proc refusal(outcome: Result[Any, Error]) -> Str {
  match outcome {
    Ok(_) => "accepted"
    Err(failure) => failure.message
  }
}

# A frontend-stats result for `entry`: every counter 2, allocation stages
# whose tracking is `active`, and no `inference_work` without `counters`.
pure frontend_result(entry = "/src/main.xsh", counters = true, retained = 7, active = true) -> Str {
  let stages = [f"""{{"name": "{name}", "alloc_count": 3, "alloc_bytes": 12, "retained_bytes": 4, "peak_bytes": 8, "item_count": 2, "tracking_active": {active}}}""" for name in measurement.ALLOCATION_STAGES]
  let work = ["\"" + name + "\": 2" for name in measurement.METRIC_FIELDS]
  let inference = if counters { ", \"inference_work\": {" + work.join(", ") + "}" } else { "" }
  f"""{{"files": [{{"path": "{entry}", "semantic_retained_bytes": {retained}, "function_body_check_entries": 4, "stages": [{stages.join(", ")}]{inference}}}]}}"""
}

test test_check_stage_accepts_canonical_timing_footer_and_retains_raw_stderr {
  for summary in [CHECK_TIMING, CHECK_TIMING.replace("1 file", with: "3 files").replace("0.01s", with: "0.02s")] {
    let stderr = bytes.from_text(summary)
    let result = measurement.validate_output(observation(b"", stderr:), b"", stage: "check")?
    assert result.stderr_bytes == stderr.len()
    assert result.stderr_sha256 == stderr.sha256().hex()
  }
}

test test_check_footer_cannot_hide_diagnostics_failures_or_runtime_stderr {
  let timing = bytes.from_text(CHECK_TIMING)
  let invalid = [
    observation(b"", status: 2, stderr: timing),
    observation(b"unexpected", stderr: timing),
    observation(b"", stderr: bytes.concat([b"err[check.type-mismatch]: bad input\n", timing])),
    observation(b"", stderr: bytes.concat([timing, b"extra\n"])),
    observation(b"", stderr: bytes.concat([timing, timing])),
    observation(b"", stderr: timing[0..timing.len() - 1]),
    observation(b"", stderr: bytes.from_text(CHECK_TIMING.replace("1 file", with: "0 files"))),
    observation(b"", stderr: bytes.from_text(CHECK_TIMING.replace("1 file", with: "1 files"))),
    observation(b"", stderr: bytes.from_text(CHECK_TIMING.replace(", lower 0.00s", with: ""))),
    observation(b"", stderr: bytes.from_text(CHECK_TIMING.replace("xsht check:", with: "xsht lint:"))),
    observation(b"", stderr: bytes.concat([timing[0..timing.len() - 1], b"\r\n"])),
    observation(b"", timed_out: true),
    observation(b"", status: null),
    observation(b"", effects: {"left.txt": "absent -> file 420"}),
  ]
  for row in invalid {
    assert measurement.validate_output(row, b"", stage: "check") is Err(_)
  }

  assert measurement.validate_output(observation(b"7\n", stderr: timing), b"7\n", stage: "runtime") is Err(_)
}

test test_check_diagnostics_keeps_text_before_the_footer_as_python_splits_lines {
  let timing = bytes.from_text(CHECK_TIMING)
  assert measurement.check_diagnostics(bytes.concat([b"warning\n", timing])) == b"warning\n"
  # Python's `splitlines` also ends a line at a carriage return.
  assert measurement.check_diagnostics(bytes.concat([b"warning\r", timing])) == b"warning\r"
  assert measurement.check_diagnostics(bytes.concat([b"\xff\n", timing])) == b"\xff\n"
  let unterminated = bytes.concat([b"\xff", timing])
  assert measurement.check_diagnostics(unterminated) == unterminated
}

test test_mismatch_reports_python_byte_reprs {
  let message = refusal(measurement.validate_output(observation(b"63\n", stderr: b"it's \"x\"\t\x00\xff\\"), b"64\n"))
  assert message == """inference output/status/effects mismatch: status=0 stdout=b'63\\n' stderr=b'it\\'s "x"\\t\\x00\\xff\\\\' effects={}""", message
  assert measurement.bytes_repr(b"it's") == "b\"it's\""
  assert measurement.bytes_repr(b"") == "b''"
}

test test_depth_rejection_requires_the_semantic_type_depth_diagnostic {
  let rejected = observation(b"", status: 2, stderr: b"err[check.type-depth]: Type Depth Limit exceeded\n")
  assert measurement.validate_output(rejected, b"", expected_depth_rejection: true)?.status == 2
  let parse = observation(b"", status: 2, stderr: b"err[parse.nesting-depth]: type depth limit\n")
  assert refusal(measurement.validate_output(parse, b"", expected_depth_rejection: true)) == "512-level deep-record control did not reach the semantic type-depth rejection"
  assert measurement.validate_output(observation(b"", status: 3, stderr: b"type depth limit"), b"", expected_depth_rejection: true) is Err(_)
}

test test_old_artifact_missing_schema_work_is_unavailable {
  let work = ["\"" + name + "\": 0" for name in measurement.METRIC_FIELDS if name != "generalization_binding_clones"]
  let value = json.decode("{\"files\": [{\"semantic_retained_bytes\": 1, \"function_body_check_entries\": 1, \"inference_work\": {" + work.join(", ") + "}}]}")?
  let message = refusal(measurement.canonical_inference_metrics(value))
  assert message == "canonical inference counters unavailable: inference_work lacks ['generalization_binding_clones']", message
}

test test_candidate_counter_reader_requires_canonical_entry_and_full_solver_shape {
  let totals = json.decode("{\"totals\": {\"semantic_type_count\": 4}}")?
  assert "one entry-root" in refusal(measurement.canonical_inference_metrics(totals))
  let work = ["\"" + name + "\": 0" for name in measurement.METRIC_FIELDS if name != "evidence_nodes"]
  let incomplete = json.decode("{\"files\": [{\"path\": \"/src/main.xsh\", \"semantic_retained_bytes\": 7, \"function_body_check_entries\": 1, \"inference_work\": {" + work.join(", ") + "}}]}")?
  assert "evidence_nodes" in refusal(measurement.canonical_inference_metrics(incomplete))
  let complete = bytes.from_text(frontend_result())
  let parsed = measurement.canonical_inference_metrics(measurement.frontend_json(complete, p"/src/main.xsh")?)?
  assert parsed.get("evidence_nodes")? == 2
  assert parsed.get("retained_typing_bytes")? == 7
  assert parsed.get("function_body_check_entries")? == 4
  assert parsed.len() == measurement.METRIC_FIELDS.len() + 2
  assert "exact entry root" in refusal(measurement.frontend_json(complete, p"/src/other.xsh"))
  assert "did not return JSON" in refusal(measurement.frontend_json(b"not json", p"/src/main.xsh"))
  let negative = json.decode(frontend_result().replace("\"semantic_retained_bytes\": 7", with: "\"semantic_retained_bytes\": -1"))?
  assert "semantic_retained_bytes is missing" in refusal(measurement.canonical_inference_metrics(negative))
  let boolean = json.decode(frontend_result().replace("\"evidence_nodes\": 2", with: "\"evidence_nodes\": true"))?
  assert "nonnegative integers" in refusal(measurement.canonical_inference_metrics(boolean))
}

test test_reference_reader_accepts_old_stats_without_new_solver_payload {
  let value = json.decode(frontend_result(counters: false, retained: 31))?
  let traffic = measurement.canonical_allocation_traffic(value)?
  assert traffic.len() == measurement.ALLOCATION_STAGES.len()
  assert traffic.get("after_drop")?.retained_bytes == 4
  let inactive = measurement.canonical_allocation_traffic(json.decode(frontend_result(active: false))?)?
  assert !inactive.get("tokens")?.tracking_active
  let renamed = json.decode(frontend_result().replace("\"name\": \"cst\"", with: "\"name\": \"parse\""))?
  assert "stage set changed" in refusal(measurement.canonical_allocation_traffic(renamed))
  let malformed = json.decode(frontend_result().replace("\"peak_bytes\": 8", with: "\"peak_bytes\": -8"))?
  assert refusal(measurement.canonical_allocation_traffic(malformed)) == "canonical allocation traffic is malformed for tokens"
}

# A stand-in for `xsht runtime-stats`: writes the report the test wants to the
# report path and logs its call beside it.
proc fake_runtime_stats(state: measurement.SamplerState, argv: List[Str], cwd: Path, environment: Map[Str], timeout_seconds: Int) [fs, error] -> Result[measurement.ProcessRow, Error] {
  let report = fp"{argv[3]}"
  fp"{report}.call".write(json.encode(Call(argv:, cwd: cwd.display(), environment:, timeout_seconds:, expected: state.expected_stdout != null))?)
  let wall = REPORT_PHASES + ", \"clock\": \"monotonic_wall\"}"
  let process_cpu = REPORT_PHASES + ", \"clock\": \"process_cpu\"}"
  report.write(f"""{{"status": 0, "stdout_bytes": 2, "stderr_bytes": 0, "tracking_active": true, "wall_time_ns": {wall}, "cpu_time_ns": {process_cpu}}}""")
  Ok(measurement.ProcessRow(status: 0, timed_out: false, stdout: b"7\n", stderr: b"", effects: {}))
}

type Call = {argv: List[Str], cwd: Str, environment: Map[Str], timeout_seconds: Int, expected: Bool}

test test_runtime_phase_diagnostic_reads_uninstrumented_process_output_and_phase_clocks { |ctx|
  let directory = test.temp_dir(ctx, name: "phases")?
  let report = fp"{directory}/phases.json"
  let sampler = measurement.Sampler(fake_runtime_stats, measurement.SamplerState(lease_file: null, expected_stdout: null))
  let result = measurement.collect_runtime_phase_diagnostic(p"/tool/xsht", p"/input/main.xsh", report, sampler, {LC_ALL: "C"}, b"7\n")?
  let call = json.read(fp"{report}.call")?.require(Call)?
  assert call.argv[0..3] == ["/tool/xsht", "runtime-stats", "--json"]
  assert call.cwd == "/input" and call.environment.get("LC_ALL")? == "C" and call.environment.len() == 1 and call.timeout_seconds == 60
  assert result.wall_time_ns.get("preparation_inclusive")? == 31
  assert result.cpu_time_ns.get("execution_finish_exclusive")? == 19
  assert "diagnostic_finish_exclusive" not in result.wall_time_ns.keys()
  assert result.status == 0 and result.stdout_bytes == 2 and result.stderr_bytes == 0
  assert measurement.phase_diagnostic_valid(result)
  assert !measurement.phase_diagnostic_valid({...result, status: 1})
  assert !measurement.phase_diagnostic_valid({...result, cpu_time_ns: {preparation_inclusive: 1}})
  assert "changed program output" in refusal(measurement.collect_runtime_phase_diagnostic(p"/tool/xsht", p"/input/main.xsh", report, sampler, {}, b"8\n"))
}

test test_materialized_module_graph_snapshot_detects_added_or_changed_source { |ctx|
  let workload = (workloads.sized_workloads(64) |> where .family == "module-diamond")[0]
  let root = fp"{test.temp_dir(ctx, name: "sources")?}/sources"
  let paths = measurement.source_maps([workload], root)?
  for variant in measurement.VARIANTS {
    let expected = if variant == "annotated" { workload.annotated_sources } else { workload.reduced_sources }
    let directory = paths.get(workload.name)?.get(variant)?
    let snapshot = measurement.source_map_snapshot(directory)?
    assert snapshot.keys() == expected.keys()
    for {key: name, value: content} in expected {
      assert fp"{directory}/{name}".read_text()? == content
      assert snapshot.get(name)? == bytes.from_text(content).sha256().hex()
    }

    fp"{directory}/extra.xsh".write("let extra = 1\n")
    assert measurement.source_map_snapshot(directory)? != snapshot
  }

  assert "File exists" in refusal(measurement.source_maps([workload], root))
  assert "is missing" in refusal(measurement.source_map_snapshot(fp"{root}/absent"))
}

test test_environment_is_clean_private_and_fresh { |ctx|
  let directory = test.temp_dir(ctx, name: "environment")?
  let environment = measurement.environment_for(directory)?
  assert environment.get("HOME")? == fp"{directory}/home".display()
  assert environment.get("XSH_PREPARED_CACHE")? == "off"
  assert environment.get("PATH")? == "/usr/local/bin:/usr/bin:/bin"
  assert environment.keys().len() == 12
  for name in ["home", "tmp", "config", "cache", "data"] { assert fp"{directory}/{name}".is_dir()? }
  assert measurement.environment_for(directory)? == environment
}

# Python's `repr` of the effects dict in the mismatch message, and the
# int/float distinction its JSON decoder keeps.
test test_mismatch_reports_the_effects_repr_and_frontend_json_keeps_python_decoding {
  let message = refusal(measurement.validate_output(observation(b"64\n", effects: {leftover: "file", other: "x'y"}), b"64\n"))
  assert message.ends_with("""effects={'leftover': 'file', 'other': "x'y"}"""), message
  let entry = p"/src/main.xsh"
  let whole = measurement.frontend_json(bytes.from_text(frontend_result()), entry)?
  assert measurement.canonical_inference_metrics(whole) is Ok(_)
  let floated = measurement.frontend_json(bytes.from_text(frontend_result().replace("\"evidence_nodes\": 2", with: "\"evidence_nodes\": 2.0")), entry)?
  assert measurement.canonical_inference_metrics(floated) is Err(_)
  assert "did not return JSON" in refusal(measurement.frontend_json(b"{", entry))
  assert "did not return JSON" in refusal(measurement.frontend_json(b"\xff", entry))
  assert "exact entry root" in refusal(measurement.frontend_json(bytes.from_text(frontend_result(entry: "/other.xsh")), entry))
}
