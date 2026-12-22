use performance.consolidation_fixtures as fixtures
use performance.measure
use performance.results
use performance.workloads

# Native port of the workload cases in dev/performance/test_check.py
# (CohortTests) and test_focused.py (the frozen cohort selection), plus real
# workload runs and a real syscall trace with the checkout's binaries, and the
# places where the port reads or writes JSON as Python's `json` module did.

const original_names = [
  "startup-trivial",
  "startup-template",
  "stream-count-n",
  "stream-map-where-n",
  "stream-count-2n",
  "stream-map-where-2n",
  "stream-count-4n",
  "stream-map-where-4n",
  "json-n",
  "directory-n",
  "json-2n",
  "directory-2n",
  "json-4n",
  "directory-4n",
  "spawn-128",
]

pure argument() -> Map[Any] {
  {display: "x", hex: "78"}
}

pure ok_status() -> Map[Any] {
  {kind: "exit", code: 0, success: true}
}

pure span() -> Map[Any] {
  {
    file: "script.xsh",
    start_offset: 0,
    end_offset: 1,
    start_line: 1,
    start_column: 1,
    end_line: 1,
    end_column: 2,
  }
}

proc fake_fixtures(root: Path) [fs, error] {
  for count in workloads.PACKAGE_ROW_SHAPES + workloads.DEMANDING_PACKAGE_ROW_SHAPES {
    let expected = fp"{root}/{count}/expected"
    expected.mkdir()
    fp"{expected}/json".write("[]\n")
    fp"{expected}/directory".write("")
  }
}

pure value_of(row: Map[Any], key: Str) -> Any {
  if key in row { row[key] } else { null }
}

pure set_field(row: Map[Any], key: Str, value: Any) -> Map[Any] {
  var copy = row
  copy[key] = value
  copy
}

pure payload_of(row: Map[Any]) -> Map[Any] {
  if let Ok(payload) = value_of(row, "payload").require(Map[Any]) { payload } else { {} }
}

pure payload_with(row: Map[Any], key: Str, value: Any) -> Map[Any] {
  set_field(row, "payload", set_field(payload_of(row), key, value))
}

pure start_payload() -> Map[Any] {
  {type: "run.start", target: argument(), argv: [], cwd: argument(), env: []}
}

pure run_start(identity: Int) -> Map[Any] {
  {kind: "run.start", event_id: identity, payload: start_payload()}
}

pure run_end(identity: Int, parent: Int, pid: Int) -> Map[Any] {
  {
    kind: "run.end",
    event_id: identity,
    parent_event_id: parent,
    payload: {type: "run.end", pid: pid, status: ok_status(), error: null},
  }
}

pure summary(count: Int) -> Map[Any] {
  {type: "syscall.summary", syscall_count: count}
}

pure handle_event(kind: Str, identity: Int, payload: Map[Any]) -> Map[Any] {
  {kind: kind, event_id: identity, parent_event_id: 1, source_span: span(), payload: payload}
}

pure segment_end(identity: Int, index: Int, pid: Int) -> Map[Any] {
  {
    kind: "pipeline.segment.end",
    event_id: identity,
    parent_event_id: 3,
    payload: {type: "pipeline.segment.end", index: index, pid: pid, error: null, status: ok_status()},
  }
}

proc rejected(rows: List[Map[Any]], detail: Str, segments: List[Int]? = null) [error] -> Bool {
  match workloads.trace_counts(rows, expected_pipeline_segments: segments) {
    Ok(_) => false
    Err(failure) => detail in failure.message
  }
}

test test_frozen_constants_match_their_owners { |ctx|
  assert fixtures.PACKAGE_ROW_SHAPES == workloads.PACKAGE_ROW_SHAPES
  assert fixtures.DEMANDING_PACKAGE_ROW_SHAPES == workloads.DEMANDING_PACKAGE_ROW_SHAPES
  let expected_environment: Map[Str] = {XSH_PREPARED_CACHE: "off"}
  assert workloads.FRESH_SOURCE_ENVIRONMENT == expected_environment
  let environment = workloads.workload_environment(ctx.temp_root)
  assert environment["XSH_PREPARED_CACHE"] == "off"
  assert environment["HOME"] == fp"{ctx.temp_root}/home".display()
  assert environment["PATH"] == "/usr/local/bin:/usr/bin:/bin"
}

test test_demanding_cases_append_after_the_exact_r13_cohort { |ctx|
  let fixtures = ctx.temp_root
  fake_fixtures(fixtures)
  let cases = workloads.frozen_workloads(fixtures, p"/source")?
  assert [case.name for case in cases[..15]] == original_names
  let demanding = cases[15..]
  let counts = [16384, 16384, 32768, 32768, 65536, 65536]
  let scripts = ["json", "directory", "json", "directory", "json", "directory"]
  assert [case.name for case in demanding] == [f"{scripts[index]}-package-range-{counts[index]}" for index in range(6)]
  assert [case.shape for case in demanding] == [f"package-range-{count}" for count in counts]
  let families = [
    "algorithms",
    "filesystem-process",
    "algorithms",
    "filesystem-process",
    "algorithms",
    "filesystem-process",
  ]
  assert [case.family for case in demanding] == families
  assert [case.arguments for case in demanding] == [[fp"{fixtures}/{count}".display()] for count in counts]
}

test test_frozen_cohort_selection_and_its_errors { |ctx|
  let fixtures = ctx.temp_root
  fake_fixtures(fixtures)
  assert workloads.frozen_workloads(fixtures, p"/source")?.len() == 21
  let selected = workloads.frozen_workloads(fixtures, p"/source", selected: ["json-n"])?
  assert [case.name for case in selected] == ["json-n"]
  assert selected[0].script == p"/source/bench/consolidation/xsh/json.xsh"
  assert selected[0].arguments == [fp"{fixtures}/2048".display()]
  match workloads.frozen_workloads(fixtures, p"/source", selected: ["unknown"]) {
    Ok(_) => test.fail("an unknown workload was selected")
    Err(failure) => assert "unknown selected workload" in failure.message
  }

  match workloads.frozen_workloads(fixtures, p"/source", selected: []) {
    Ok(_) => test.fail("an empty selection was accepted")
    Err(failure) => assert "nonempty" in failure.message
  }
}

test test_workload_argv_prefix_and_record_counts { |ctx|
  let fixtures = ctx.temp_root
  fake_fixtures(fixtures)
  fp"{fixtures}/2048/expected/json".write("[1,2,3]\n")
  fp"{fixtures}/2048/expected/directory".write("a\nb\nc\n")
  let cases = workloads.frozen_workloads(fixtures, p"/source")?
  let by_name = {case.name: case for case in cases}
  assert workloads.argv(by_name["startup-trivial"], p"/bin/xsh") == [
    "/bin/xsh",
    "/source/bench/stdlib-port/cold_trivial.xsh",
  ]
  let stream_argv = ["/bin/xsh", "/source/bench/stream-stage-cost.xsh", "--", "count", "65536"]
  assert workloads.argv(by_name["stream-count-n"], p"/bin/xsh") == stream_argv
  assert workloads.useful_stdout_prefix(by_name["spawn-128"])? == b"probe 0\n"
  assert workloads.useful_stdout_prefix(by_name["directory-n"])? == b"a\n"
  assert workloads.expected_records(by_name["stream-map-where-4n"])? == 262144
  assert workloads.expected_records(by_name["json-n"])? == 3
  assert workloads.expected_records(by_name["directory-n"])? == 3
  assert workloads.expected_records(by_name["spawn-128"])? == 128
  assert workloads.expected_records(by_name["startup-template"])? == null
  assert by_name["spawn-128"].expected_subprocesses == 128
}

test test_syscall_summary_and_complete_helper_lifecycles_are_required {
  let rows = [summary(17), run_start(1), run_end(2, 1, 19)]
  let counts = workloads.trace_counts(rows)?
  assert counts.syscalls == 17 and counts.subprocesses == 1
  let failed_end: Map[Any] = {payload: {type: "run.end", pid: null, error: "failed"}}
  let variants = [
    rows[1..],
    rows[..2],
    rows + [rows[0]],
    rows[..2] + [failed_end],
    [set_field(rows[0], "syscall_count", -1)] + rows[1..],
  ]
  for variant in variants {
    assert rejected(variant, "attribution unavailable")
  }
}

test test_syscall_summary_cannot_double_as_a_process_event {
  let doubled = set_field(set_field(run_end(2, 1, 19), "type", "syscall.summary"), "syscall_count", 1)
  assert rejected([run_start(1), doubled], "attribution unavailable")
}

test test_non_object_trace_payload_is_incomplete {
  let payloads: List[Any] = [null, 42, "bad", []]
  for payload in payloads {
    let event: Map[Any] = {kind: "trace.event", payload: payload}
    assert rejected([event, summary(1)], "helper attribution unavailable")
  }
}

test test_pipeline_segments_are_not_reported_as_zero_helpers {
  let rows: List[Map[Any]] = [
    {kind: "pipeline.enter", payload: {type: "none"}},
    {kind: "pipeline.segment.end", payload: {type: "pipeline.segment.end", index: 0, pid: 19, error: null}},
    summary(17),
  ]
  assert rejected(rows, "helper attribution unavailable")
}

test test_run_helper_completions_match_distinct_starts {
  let rows = [run_start(3), run_start(4), run_end(5, 3, 19), run_end(6, 4, 20), summary(17)]
  let counts = workloads.trace_counts(rows)?
  assert counts.syscalls == 17 and counts.subprocesses == 2
  let malformed_end = payload_with(rows[2], "status", {})
  let missing_error = set_field(rows[2], "payload", payload_of(rows[2]).remove("error"))
  let malformed_start = payload_with(rows[0], "target", {display: "x", hex: "zz"})
  let failed_exit = payload_with(rows[2], "status", {kind: "exit", code: 1, success: true})
  let signalled = payload_with(rows[2], "status", {kind: "signal", code: 9, success: true})
  let variants = [
    rows[..3] + [rows[2], rows[4]],
    rows[..3] + [set_field(rows[3], "parent_event_id", 9), rows[4]],
    rows[..2] + [malformed_end] + rows[3..],
    rows[..2] + [missing_error] + rows[3..],
    [malformed_start] + rows[1..],
    rows[..2] + [rows[2].remove("event_id")] + rows[3..],
    rows[..3] + [set_field(rows[3], "event_id", 5), rows[4]],
    rows[..2] + [failed_exit] + rows[3..],
    rows[..2] + [signalled] + rows[3..],
  ]
  for variant in variants {
    assert rejected(variant, "helper attribution unavailable")
  }

  let bare: Map[Any] = {kind: "spawn.start", payload: {type: "spawn.start"}}
  assert rejected([bare, rows[4]], "helper attribution unavailable")
}

test test_spawned_helpers_require_matched_ready_and_wait_events {
  let rows = [
    handle_event(
      "spawn.start",
      2,
      {
        type: "spawn.start",
        handle_id: null,
        target: argument(),
        argv: [],
        cwd: argument(),
        env: [],
        detached: false,
      },
    ),
    handle_event("spawn.ready", 3, {type: "spawn.ready", handle_id: 1, pid: 21}),
    handle_event("wait.start", 4, {type: "wait.start", handle_ids: [1]}),
    handle_event("wait.end", 5, {type: "wait.end", handle_id: 1, pid: 21, status: ok_status(), error: null}),
    summary(10),
  ]
  let counts = workloads.trace_counts(rows)?
  assert counts.syscalls == 10 and counts.subprocesses == 1
  let cancel = handle_event(
    "spawn.cancel",
    6,
    {type: "spawn.cancel", handle_id: 1, pid: null, signal: "TERM", kill_after_ms: 2000, error: null},
  )
  let cancelled = workloads.trace_counts(rows[..4] + [cancel, rows[4]])?
  assert cancelled.syscalls == 10 and cancelled.subprocesses == 1
  let bad_span: Map[Any] = {file: "bad"}
  let other_span: Map[Any] = {file: "other"}
  let variants = [
    rows[..1] + rows[2..],
    rows[..3] + rows[4..],
    [rows[0], set_field(rows[1], "source_span", other_span)] + rows[2..],
    rows[..3] + [payload_with(rows[3], "pid", 22), rows[4]],
    [payload_with(rows[0], "detached", true)] + rows[1..],
    [rows[0], rows[1], set_field(rows[2], "payload", {type: "wait.start", handle_ids: [1, 1]})] + rows[3..],
    rows[..3] + [set_field(rows[3], "event_id", 3), rows[4]],
    rows[..2] + [set_field(rows[2], "event_id", 9)] + rows[3..],
    [set_field(row, "source_span", bad_span) for row in rows[..4]] + [rows[4]],
    rows[..2] + [payload_with(set_field(cancel, "event_id", 4), "pid", 21)] + rows[2..],
  ]
  for variant in variants {
    assert rejected(variant, "helper attribution unavailable")
  }
}

test test_empty_wait_is_a_completed_noop {
  let rows = [handle_event("wait.start", 2, {type: "wait.start", handle_ids: []}), summary(1)]
  let counts = workloads.trace_counts(rows)?
  assert counts.syscalls == 1 and counts.subprocesses == 0
}

test test_pipeline_completions_require_exact_declared_segments {
  let enter: Map[Any] = {kind: "pipeline.enter", event_id: 3, payload: {type: "none"}}
  let exit: Map[Any] = {
    kind: "pipeline.exit",
    event_id: 6,
    parent_event_id: 3,
    payload: {type: "pipeline.end", error: null, status: ok_status()},
  }
  let rows = [enter, segment_end(4, 0, 19), segment_end(5, 1, 20), exit, summary(17)]
  let counts = workloads.trace_counts(rows, expected_pipeline_segments: [2])?
  assert counts.syscalls == 17 and counts.subprocesses == 2
  let duplicate_pid = payload_with(rows[2], "pid", 19)
  let failed = payload_with(rows[2], "status", {kind: "exit", code: 1, success: false})
  let forged = set_field(rows[0], "payload", start_payload())
  let loose_start: Map[Any] = {payload: start_payload()}
  let loose_end: Map[Any] = {payload: {type: "run.end", pid: 21, error: null}}
  let variants = [
    rows[..2] + rows[3..],
    rows[..3] + rows[4..],
    rows[..3] + [rows[2]] + rows[3..],
    rows[..2] + [duplicate_pid] + rows[3..],
    rows[..2] + [failed] + rows[3..],
    [rows[0], rows[1].remove("event_id")] + rows[2..],
    rows[..2] + [set_field(rows[2], "event_id", 4)] + rows[3..],
    rows[..3] + [rows[3].remove("event_id"), rows[4]],
    [rows[0], set_field(rows[1], "payload", payload_of(rows[1]).remove("error"))] + rows[2..],
    [forged] + rows[1..],
    rows[..4] + [loose_start, loose_end, rows[4]],
  ]
  for variant in variants {
    assert rejected(variant, "helper attribution unavailable", segments: [2])
  }

  assert rejected(rows, "helper attribution unavailable", segments: [1, 1])
  for kind in ["wait.start", "wait.end", "spawn.cancel"] {
    let typed: Map[Any] = {payload: {type: kind}}
    let kinded: Map[Any] = {kind: kind, payload: {type: "none"}}
    assert rejected(rows[..4] + [typed, rows[4]], "helper attribution unavailable", segments: [2])
    assert rejected(rows[..4] + [kinded, rows[4]], "helper attribution unavailable", segments: [2])
  }

  let segment_start: Map[Any] = {kind: "pipeline.segment.start", payload: {type: "none"}}
  assert rejected(rows[..4] + [segment_start, rows[4]], "helper attribution unavailable", segments: [2])
  assert rejected(rows, "helper attribution unavailable")
}

pure trace_text(rows: List[Map[Any]]) -> Result[Str, Error] {
  let lines = [json.encode(row)? for row in rows]
  Ok(lines.join("\n") + "\n")
}

test test_trace_records_read_only_complete_ordered_traces { |ctx|
  let root_event: Map[Any] = {
    kind: "script.enter",
    event_id: 1,
    parent_event_id: null,
    depth: 0,
    payload: {type: "none"},
  }
  let exit_event: Map[Any] = {kind: "script.exit", event_id: 2, parent_event_id: 1, depth: 0, payload: {type: "none"}}
  let good = trace_text([root_event, exit_event, summary(3)])?
  let file = fp"{ctx.temp_root}/good.jsonl"
  file.write(good)
  assert results.trace_records(file)?.len() == 3
  let bad_cases = [
    good.trim(),
    trace_text([root_event, exit_event])?,
    trace_text([root_event, summary(3), exit_event])?,
    trace_text([root_event, set_field(exit_event, "event_id", 3), summary(3)])?,
    trace_text([root_event, exit_event])? + "[]\n",
    trace_text([root_event, exit_event, set_field(summary(3), "kind", "run.end")])?,
    "",
  ]
  for text in bad_cases {
    let bad = fp"{ctx.temp_root}/bad.jsonl"
    bad.write(text)
    assert results.trace_records(bad) is Err(_), text
  }
}

test test_a_real_syscall_trace_counts_its_helpers { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("xsht trace --syscalls is only supported on Linux")
    return
  }

  let root = fs.cwd()?
  let script = fp"{root}/dev/performance/fixtures/core-cases/spawn.xsh"
  return unless script.exists()

  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let file = fp"{ctx.temp_root}/spawn.trace.jsonl"
  let argv = [
    xsht.display(),
    "trace",
    "--syscalls",
    "--trace-format",
    "jsonl",
    "--trace-file",
    file.display(),
    script.display(),
    "--",
    "3",
  ]
  let traced = measure.launch(argv, root, {}, [], 120s, ctx.temp_root)?
  assert traced.status == 0, traced.stderr.utf8() ?? ""
  let counts = workloads.trace_counts(results.trace_records(file)?)?
  assert counts.subprocesses == 3
  assert counts.syscalls > 0
}

# Temporary investigation of XSH-568. The original acceptance test above
# remains unchanged. The shorter diagnostic watchdog leaves time for a report
# before the native test runner's existing 120-second deadline.
test test_diagnostic_repeat_real_syscall_helper_trace { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("xsht trace --syscalls is only supported on Linux")
    return
  }
  let root = fs.cwd()?
  let script = fp"{root}/dev/performance/fixtures/core-cases/spawn.xsh"
  assert script.exists()?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let started = time.now()
  for index in range(80) {
    assert time.now() - started < 60000, f"diagnostic total budget exceeded after {index} traces"
    let scratch = fp"{ctx.temp_root}/repeat-{index}"
    scratch.mkdir()
    let file = fp"{scratch}/spawn.trace.jsonl"
    let witness = fp"{scratch}/stall.txt"
    let argv = [xsht.display(), "trace", "--syscalls", "--trace-format", "jsonl", "--trace-file", file.display(), script.display(), "--", "3"]
    let traced = measure.launch(argv, root, {XSH_TRACE_STALL_WITNESS: witness.display()}, [], 8s, scratch) ?? { |failure|
      let detail = if let Ok(info) = fs.stat(witness, follow_symlinks: false) {
        let length = if info.size < 16384 { info.size } else { 16384 }
        if info.kind == "file" { bytes.read_at(witness, 0, length, regular: true)?.utf8()? } else { "stall receipt is not a regular file" }
      } else { "no stall receipt" }
      test.fail(f"trace {index}: {failure.message}; {detail}")
      return
    }
    assert traced.status == 0, traced.stderr.utf8() ?? ""
    let counts = workloads.trace_counts(results.trace_records(file)?)?
    assert counts.subprocesses == 3
    assert counts.syscalls > 0
  }
}

test test_real_workloads_reproduce_their_expected_output { |ctx|
  let root = fs.cwd()?
  let fixtures = fp"{ctx.temp_root}/fixtures"
  fake_fixtures(fixtures)
  let names = ["startup-trivial", "startup-template", "stream-count-n", "stream-map-where-n", "spawn-128"]
  for case in workloads.frozen_workloads(fixtures, root, selected: names)? {
    let directory = fp"{ctx.temp_root}/{case.name}"
    directory.mkdir()
    for name in ["home", "tmp", "config", "cache", "data"] {
      fp"{directory}/{name}".mkdir()
    }

    let launched = measure.launch(
      workloads.argv(case, ctx.xsh_bin),
      directory,
      workloads.workload_environment(directory),
      [],
      120s,
      ctx.temp_root,
    )?
    assert launched.status == 0, case.name
    assert launched.stdout == case.expected_stdout, case.name
    assert launched.stderr.is_empty(), case.name
    assert launched.stdout.starts_with(workloads.useful_stdout_prefix(case)?), case.name
  }
}

# Sampler stand-ins for run_cohort. Their settings and call log live in the
# test's root, two levels above each workload directory.
proc settings_of(root: Path) [fs, error] -> Result[Map[Any], Error] {
  json.decode(fp"{root}/fake.json".read_text()?)?.require()
}

pure position(items: List[Str], wanted: Str) -> Int {
  for index in range(items.len()) {
    return index when items[index] == wanted
  }

  -1
}

proc write_fake_trace(file: Path, settings: Map[Any]) [fs, error] {
  let helper = value_of(settings, "helper") != false
  let events = if helper {
    [set_field(run_start(2), "parent_event_id", 1), run_end(3, 2, 19)]
  } else {
    []
  }
  let enter: Map[Any] = {kind: "script.enter", event_id: 1, parent_event_id: null, depth: 0, payload: {type: "none"}}
  let leave: Map[Any] = {
    kind: "script.exit",
    event_id: events.len() + 2,
    parent_event_id: 1,
    depth: 0,
    payload: {type: "none"},
  }
  let count = if let Ok(given) = value_of(settings, "syscall_count").require(Int) { given } else { 17 }
  let last: Map[Any] = {
    type: "syscall.summary",
    syscall_count: count,
    syscall_seconds: 0,
    top_syscalls_by_count: [],
    per_program_top_syscalls: [],
    per_process_top_syscalls: [],
  }
  file.write(trace_text([enter] + events + [leave, last])?)
}

pure phase_report() -> Map[Any] {
  let usage: Map[Any] = {live_bytes: 1, peak_bytes: 2, alloc_count: 3, alloc_bytes: 4}
  let times: Map[Any] = {
    preparation_inclusive: 4,
    project_parse_load_exclusive: 1,
    check_solve_fact_build_exclusive: 1,
    declaration_publication_exclusive: 1,
    lower_verify_install_exclusive: 1,
    preparation_other_exclusive: 0,
    execution_finish_exclusive: 1,
    diagnostic_finish_exclusive: null,
  }
  {
    tracking_active: true,
    status: 0,
    stdout_bytes: 6,
    stderr_bytes: 0,
    construction: usage,
    controller: usage,
    execution: usage,
    workers: {stage_count: 0, alloc_count: 0, alloc_bytes: 0, peak_thread_bytes: 0, attributions: []},
    cpu_time_ns: set_field(times, "clock", "process_cpu"),
    wall_time_ns: set_field(times, "clock", "monotonic_wall"),
  }
}

proc fake_invoke(
  argv: List[Str],
  directory: Path,
  environment: Map[Str],
  timeout: Int,
  measured: Bool,
  useful_prefix: Bytes,
) [fs, process, env, time, error, io] -> Result[Map[Any], Error] {
  let _ = directory
  let root = fp"{env.get("FAKE_COHORT_ROOT")?}"
  let settings = settings_of(root)?
  let log = fp"{root}/calls.jsonl"
  let previous = if log.exists() { log.read_text()? } else { "" }
  let report = fp"{root}/report.json"
  let call: Map[Any] = {
    argv: argv,
    measured: measured,
    prefix: useful_prefix as Str,
    timeout: timeout,
    home: environment["HOME"],
    report_size: if report.exists() { fs.stat(report, follow_symlinks: false)?.size } else { -1 },
  }
  log.write(previous + json.encode(call)? + "\n")
  let diagnostic = value_of(settings, "diagnostic") == true
  var row: Map[Any] = {
    wall_ns: if measured { 10 } else { null },
    first_useful_stdout_ns: if measured { 3 } else { null },
    useful_stdout_observed: true,
    status: 0,
    timed_out: false,
    stdout_base64: b"ready\n".base64(),
    stderr_base64: "",
    effects: {},
  }
  if ! diagnostic {
    row["cpu_ns"] = 7
    row["max_rss_bytes"] = 4096
  }

  if argv[1] == "runtime-stats" {
    fp"{argv[3]}".write(json.encode(phase_report())?)
  } else if argv[1] == "trace" {
    write_fake_trace(fp"{argv[position(argv, "--trace-file") + 1]}", settings)
  }

  if measured or diagnostic {
    if let Ok(failure) = value_of(settings, "failure").require(Map[Any]) {
      for key in failure.keys() {
        row[key] = failure[key]
      }
    }
  }

  Ok(row)
}

# The cohort test's own equivalence, as in test_check.py: stdout alone.
proc fake_equivalent(row: Map[Any], expected: Bytes) [fs, process, env, time, error, io] -> Result[Bool, Error] {
  Ok(value_of(row, "stdout_base64") == expected.base64())
}

# `equivalent` of dev/performance/consolidation_harness.xsh: exit 0, no timeout, the exact
# stdout, and no stderr or effects.
proc run_equivalent(row: Map[Any], expected: Bytes) [fs, process, env, time, error, io] -> Result[Bool, Error] {
  let stdout = value_of(row, "stdout_base64").require(Str)?.base64_decode()?
  let effects = if let Ok(found) = value_of(row, "effects").require(Map[Any]) { found } else { {} }
  Ok(
    value_of(row, "status") == 0 and value_of(row, "timed_out") == false and stdout == expected
      and value_of(row, "stderr_base64") == "" and effects.is_empty(),
  )
}

proc fake_summary(
  samples: List[Any],
  tool: Str,
  workload: Str,
) [fs, process, env, time, error, io] -> Result[Map[Any], Error] {
  assert tool == "xsh" and ! samples.is_empty() and workload != ""
  Ok({samples: 1})
}

# The cgroup snapshot fails after its first call when the settings ask.
proc fake_snapshot() [fs, process, env, time, error, io] -> Result[Any, Error] {
  let root = fp"{env.get("FAKE_COHORT_ROOT")?}"
  let marker = fp"{root}/snapshots"
  let taken = if marker.exists() { marker.read_text()? } else { "" }
  marker.write(taken + "x")
  if taken != "" and value_of(settings_of(root)?, "snapshot_fails") == true {
    fail "snapshot failed"
  }

  Ok({memory_peak: "8192"})
}

proc run_fake_cohort(root: Path, settings: Map[Any], scratch: Path? = null) [fs, net, process, env, time, error, io] {
  fp"{root}/fake.json".write(json.encode(settings)?)
  let cases = [
    workloads.Workload(
      name: "cold",
      family: "startup",
      shape: "common",
      script: fp"{root}/script.xsh",
      arguments: [],
      expected_stdout: b"ready\n",
      expected_subprocesses: 0,
    ),
    workloads.Workload(
      name: "algorithm",
      family: "algorithms",
      shape: "common",
      script: fp"{root}/script.xsh",
      arguments: [],
      expected_stdout: b"ready\n",
      expected_subprocesses: 0,
    ),
  ]
  env ({FAKE_COHORT_ROOT: root.display()}) {
    workloads.run_cohort(
      root,
      fp"{root}/xsh",
      fp"{root}/xsht",
      scratch ?? fp"{root}/work",
      fp"{root}/report.json",
      fake_invoke,
      fake_equivalent,
      fake_summary,
      fake_snapshot,
      root,
      cases:,
    )
  }
}

proc read_report(file: Path) [fs, error] -> Result[Map[Any], Error] {
  json.decode(file.read_text()?)?.require()
}

test test_frozen_sample_counts_and_completion_remain_distinct_from_attribution { |ctx|
  let root = ctx.temp_root
  run_fake_cohort(root, {})
  let report = read_report(fp"{root}/report.json")?
  let samples = report["samples"].require(List[Map[Any]])?
  assert samples.len() == 3 * (60 + 30)
  assert report["parity"].require(List[Any])?.len() == 4
  assert report["timing_complete"] == true
  assert report["complete"] == false
  assert report["attribution"].require(Map[Any])?.is_empty()
  let digest = b"ready\n".sha256().hex()
  for sample in samples {
    assert sample["first_useful_stdout_ns"].require(Int)? < sample["wall_ns"].require(Int)?
    assert "stdout_base64" not in sample and sample["stdout_sha256"] == digest
  }

  let entry = report["summary"].require(Map[Any])?["xsh/cold"].require(Map[Any])?
  assert entry["samples"] == 1 and entry["max_rss_bytes"] == 4096 and entry["median_cpu_ns"] == 7.0
  # Python's statistics.median of an even count is a float.
  assert "\"median_cpu_ns\": 7.0," in fp"{root}/report.json".read_text()?
  assert entry["cpu_range_ns"] == [7, 7] and entry["first_useful_stdout_range_ns"] == [3, 3]
  assert report["timed_batch_cgroup_before"] == report["timed_batch_cgroup_after"]
  assert fp"{root}/calls.jsonl".read_text()?.split("\n").len() == 4 + samples.len() + 1
  # The report is published once per round, not once per sample: the sampler
  # sees fewer than one report size in ten calls.
  let sizes = [
    json.decode(line)?.require(Map[Any])?["report_size"].require(Int)?
    for line in fp"{root}/calls.jsonl".read_lines()?
  ]
  assert sizes.to_set().len() < samples.len() / 10, f"{sizes.to_set().len()} publications"
}

test test_wrong_output_and_absent_cpu_retain_failed_sample_without_completion { |ctx|
  let wrong: Map[Any] = {stdout_base64: b"wrong\n".base64()}
  let absent: Map[Any] = {cpu_ns: null}
  for item in [["wrong", "output/status/effects"], ["cpu", "CPU/RSS accounting unavailable"]] {
    let root = fp"{ctx.temp_root}/{item[0]}"
    root.mkdir()
    let failure = if item[0] == "wrong" { wrong } else { absent }
    match run_fake_cohort(root, {failure: failure}) {
      Ok(_) => test.fail(f"{item[0]} completed")
      Err(problem) => assert item[1] in problem.message, problem.message
    }

    let report = read_report(fp"{root}/report.json")?
    assert report["complete"] == false and report["timing_complete"] == false
    assert report["samples"].require(List[Any])?.len() == 1
  }
}

test test_failed_finalization_does_not_replace_wrong_output { |ctx|
  let failure: Map[Any] = {stdout_base64: ""}
  match run_fake_cohort(ctx.temp_root, {failure: failure, snapshot_fails: true}) {
    Ok(_) => test.fail("a wrong output completed")
    Err(problem) => {
      assert "output/status/effects" in problem.message, problem.message
      assert "failed resource/report finalization: snapshot failed" in problem.message, problem.message
    }
  }
}

proc run_diagnostic(
  root: Path,
  name: Str,
  settings: Map[Any],
  scratch: Path? = null,
) [fs, net, process, env, time, error, io] {
  fp"{root}/fake.json".write(json.encode(set_field(settings, "diagnostic", true))?)
  let case = workloads.Workload(
    name: "helper",
    family: "filesystem-process",
    shape: "common",
    script: fp"{root}/script.xsh",
    arguments: ["argument with space"],
    expected_stdout: b"ready\n",
    expected_subprocesses: 1,
  )
  env ({FAKE_COHORT_ROOT: root.display()}) {
    workloads.run_cohort(
      root,
      fp"{root}/xsh",
      fp"{root}/xsht",
      scratch ?? fp"{root}/{name}",
      fp"{root}/{name}.json",
      fake_invoke,
      run_equivalent,
      fake_summary,
      fake_snapshot,
      root,
      diagnostic: true,
      cases: [case],
    )
  }
}

proc helper_entry(report: Map[Any]) [error] -> Result[Map[Any], Error] {
  report["attribution"].require(Map[Any])?["helper"].require()
}

test test_two_diagnostic_reports_in_one_parent_keep_distinct_sidecars { |ctx|
  let root = ctx.temp_root
  run_diagnostic(root, "first", {})
  let first = read_report(fp"{root}/first.json")?
  let helper = helper_entry(first)?
  let keys = ["runtime_stats", "syscall_trace"]
  let paths = [fp"{helper[key].require(Str)?}" for key in keys]
  let before = [file.read_bytes()? for file in paths]
  run_diagnostic(root, "second", {syscall_count: 23})
  let other = helper_entry(read_report(fp"{root}/second.json")?)?
  for index in range(2) {
    assert paths[index].read_bytes()? == before[index]
    assert paths[index].display() != other[keys[index]]
    assert paths[index].display().starts_with(fp"{root}/first/".display())
  }

  assert first["attribution_complete"] == true and first["timing_complete"] == false
  assert helper["subprocesses"] == 1 and helper["syscalls"] == 17 and other["syscalls"] == 23
  let calls = [json.decode(line)?.require(Map[Any])? for line in fp"{root}/calls.jsonl".read_lines()?]
  for call in calls {
    assert call["measured"] == false and call["prefix"] == "ready\n" and call["timeout"] == 60
  }

  let first_argv = calls[0]["argv"].require(List[Str])?
  let tail = [fp"{root}/script.xsh".display(), "--", "argument with space"]
  assert first_argv[first_argv.len() - 3..] == tail
  let second_argv = calls[1]["argv"].require(List[Str])?
  assert second_argv[second_argv.len() - 3..] == tail
}

test test_diagnostic_output_status_effects_and_helper_mismatch_reject { |ctx|
  let cases: List[Map[Any]] = [
    {name: "stdout", settings: {failure: {stdout_base64: ""}}, message: "output/status/effects"},
    {name: "status", settings: {failure: {status: 7}}, message: "output/status/effects"},
    {name: "effects", settings: {failure: {effects: {leak: {after: "file"}}}}, message: "output/status/effects"},
    {name: "helper", settings: {helper: false}, message: "unexpected helper count"},
  ]
  for item in cases {
    let name = item["name"].require(Str)?
    let root = fp"{ctx.temp_root}/{name}"
    root.mkdir()
    match run_diagnostic(root, "failed", item["settings"].require()?) {
      Ok(_) => test.fail(f"{name} completed")
      Err(problem) => assert item["message"].require(Str)? in problem.message, problem.message
    }

    let report = read_report(fp"{root}/failed.json")?
    assert report["complete"] == false and report["attribution_complete"] == false
    assert ! helper_entry(report)?["observations"].require(List[Any])?.is_empty()
  }
}

type Counted = {text: Str, count: Int}

test test_expected_records_count_lines_and_json_values_as_python_does { |ctx|
  let fixtures_root = ctx.temp_root
  fake_fixtures(fixtures_root)
  # Python's bytes.splitlines ends a line at \n, \r\n or a lone \r; len() of a
  # decoded JSON object counts its keys and of a string its characters.
  let directory_cases = [
    Counted("a\rb\rc", 3),
    Counted("a\r\r\nb\n", 3),
    Counted("a\n\rb\r\n", 3),
    Counted("one\n\n", 2),
    Counted("\r", 1),
    Counted("x", 1),
    Counted("", 0),
  ]
  for item in directory_cases {
    fp"{fixtures_root}/2048/expected/directory".write(item.text)
    let cases = workloads.frozen_workloads(fixtures_root, p"/source", selected: ["directory-n"])?
    assert workloads.expected_records(cases[0])? == item.count, item.text
  }

  let json_cases = [
    Counted("[1, 2, 3]\n", 3),
    Counted("{\"a\": 1, \"b\": 2}\n", 2),
    Counted("\"abc\"\n", 3),
    Counted("[]\n", 0),
  ]
  for item in json_cases {
    fp"{fixtures_root}/2048/expected/json".write(item.text)
    let cases = workloads.frozen_workloads(fixtures_root, p"/source", selected: ["json-n"])?
    assert workloads.expected_records(cases[0])? == item.count, item.text
  }

  for text in ["5\n", "null\n", "{bad\n"] {
    fp"{fixtures_root}/2048/expected/json".write(text)
    let cases = workloads.frozen_workloads(fixtures_root, p"/source", selected: ["json-n"])?
    assert workloads.expected_records(cases[0]) is Err(_), text
  }
}

test test_integral_floats_are_not_integers_in_a_trace {
  # Python's `type(value) is int` refuses 1.0, so the trace reader of
  # `results` keeps it a Float.
  let floated = results.decode_json("{\"type\": \"syscall.summary\", \"syscall_count\": 1.0}", true)?.require(Map[Any])?
  assert rejected([floated], "syscall attribution unavailable")
  let start = results.decode_json(
    "{\"kind\": \"run.start\", \"event_id\": 1.0, \"payload\": {\"type\": \"run.start\", \"target\": {\"display\": \"x\", \"hex\": \"78\"}, \"argv\": [], \"cwd\": {\"display\": \"x\", \"hex\": \"78\"}, \"env\": []}}",
    true,
  )?.require(Map[Any])?
  assert rejected([start, run_end(2, 1, 19), summary(1)], "helper attribution unavailable")
}

test test_pipeline_enter_accepts_a_row_that_the_python_faithful_decoder_built {
  # A row with a fraction takes the decoder's own object builder; its payload
  # must still be the `{"type": "none"}` object.
  let enter = results.decode_json(
    "{\"kind\": \"pipeline.enter\", \"event_id\": 3, \"payload\": {\"type\": \"none\"}, \"seconds\": 0.5}",
    true,
  )?.require(Map[Any])?
  let exit: Map[Any] = {
    kind: "pipeline.exit",
    event_id: 6,
    parent_event_id: 3,
    payload: {type: "pipeline.end", error: null, status: ok_status()},
  }
  let counts = workloads.trace_counts(
    [enter, segment_end(4, 0, 19), segment_end(5, 1, 20), exit, summary(17)],
    expected_pipeline_segments: [2],
  )?
  assert counts.syscalls == 17 and counts.subprocesses == 2
  let other = results.decode_json(
    "{\"kind\": \"pipeline.enter\", \"event_id\": 3, \"payload\": {\"type\": \"other\"}, \"seconds\": 0.5}",
    true,
  )?.require(Map[Any])?
  assert rejected([other, summary(1)], "pipeline lifecycle is not reconciled", segments: [2])
}

test test_published_report_is_python_json_text { |ctx|
  # A resumed report keeps its floats, and the text is what `json.dumps` with
  # `ensure_ascii` writes: escaped non-ASCII, `7.0`, `1e-05`, `1e+16`.
  let root = ctx.temp_root
  fp"{root}/first.json".write(
    r"""{"schema": 1, "samples": [], "parity": [], "attribution": {}, "summary": {"xsh/old": {"median_cpu_ns": 7.0, "small": 1e-5, "large": 1e16, "ratio": 0.25}}, "note": "caf\u00e9 \ud83d\ude00"}""",
  )
  run_diagnostic(root, "first", {})
  let text = fp"{root}/first.json".read_text()?
  for line in [
    "      \"large\": 1e+16,",
    "      \"median_cpu_ns\": 7.0,",
    "      \"ratio\": 0.25,",
    "      \"small\": 1e-05",
    "  \"note\": \"caf\\u00e9 \\ud83d\\ude00\",",
  ] {
    assert f"{line}\n" in text, line
  }

  let report = read_report(fp"{root}/first.json")?
  assert report["attribution_complete"] == true and "xsh/old" in report["summary"].require(Map[Any])?
}

test test_scratch_must_not_exist_and_its_parents_are_created { |ctx|
  let root = ctx.temp_root
  run_diagnostic(root, "first", {}, scratch: fp"{root}/deep/er/work")
  assert fp"{root}/deep/er/work/helper/home".exists()?
  let taken = fp"{root}/taken"
  taken.mkdir()
  fp"{taken}/marker".write("kept")
  match run_diagnostic(root, "second", {}, scratch: taken) {
    Ok(_) => test.fail("an existing scratch directory was reused")
    Err(failure) => assert failure.message == f"[Errno 17] File exists: '{taken}'", failure.message
  }

  assert fp"{taken}/marker".read_text()? == "kept"
}

test test_demanding_fixtures_preserve_row_and_tree_outputs { |ctx|
  let root = fp"{ctx.temp_root}/16384"
  fixtures.generate(root, 16384)
  assert json.decode(fp"{root}/index.json".read_text()?)?.require(List[Any])?.len() == 16385
  assert json.decode(fp"{root}/expected/json".read_text()?)?.require(List[Any])?.len() == 16386
  let listed = fp"{root}/expected/directory".read_bytes()?.lines().len()
  assert listed == fixtures.snapshot(fp"{root}/tree")?.len()
  var actual = fixtures.snapshot(root)?
  actual = actual.remove("manifest.json")
  let manifest = json.decode(fp"{root}/manifest.json".read_text()?)?
  assert json.encode(manifest)? == json.encode(actual)?
}
