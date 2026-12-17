use performance.results

# The ID of the one selected native case.
const CASE = "tests/a.xsh::case"

# The native event stream of one selected case with `outcome`, recorded by a
# run that exited with `status`; Python's `native_rows` fixture.
pure native_rows(outcome = "passed", status = 0) -> List[Map[Any]] {
  let kinds: Map[Str] = {failed: "test_failure", skipped: "test_skip", timed_out: "timeout", cancelled: "cancellation",
    not_executed: "not_admitted"}
  var reason: Any = null
  if outcome != "passed" {
    var detail: Map[Any] = {kind: kinds.get(outcome) ?? "", detail: "fixture outcome"}
    detail["limit"] = "1s" when outcome == "timed_out"
    reason = detail
  }
  var counts: Map[Any] = {}
  for name in results.OUTCOMES {
    counts[name] = if name == outcome { 1 } else { 0 }
  }
  let selected: List[Any] = ["tests/a.xsh::case"]
  let started: Map[Any] = {schema: 1, run_id: "native-fixture", event: "run_started", selected: selected, workers: 2}
  let begun: Map[Any] = {schema: 1, run_id: "native-fixture", event: "case_started", case_id: "tests/a.xsh::case", worker: 0,
    start_offset_ns: 0}
  let finished: Map[Any] = {schema: 1, run_id: "native-fixture", event: "case_finished", case_id: "tests/a.xsh::case", outcome: outcome,
    reason: reason, duration_ns: 7}
  let summary: Map[Any] = {schema: 1, run_id: "native-fixture", event: "run_finished", status: status, reason: null, selected: 1,
    completed: 1, counts: counts, duration_ns: 11}
  [started, begun, finished, summary]
}

# One JSON line per row; Python's `encode` fixture.
pure encode(rows: List[Map[Any]]) -> Result[Str, Error] {
  var text = ""
  for row in rows {
    let value: Any = row
    text += results.py_dumps(value)? + "\n"
  }
  Ok(text)
}

# A row of Cargo's libtest JSON output.
pure cargo_row(kind: Str, event: Str, name = "") -> Map[Any] {
  var row: Map[Any] = {type: kind, event: event}
  row["name"] = name when name != ""
  row
}

# The suite totals row of Cargo's libtest JSON output.
pure cargo_suite(event: Str, passed: Int, failed: Int) -> Map[Any] {
  {type: "suite", event: event, passed: passed, failed: failed, ignored: 0}
}

# The suite start row of Cargo's libtest JSON output.
pure cargo_start(count: Int) -> Map[Any] {
  {type: "suite", event: "started", test_count: count}
}

# The trace rows of a script run with one child event.
pure trace_rows() -> List[Map[Any]] {
  let none: Map[Any] = {type: "none"}
  let root: Map[Any] = {kind: "script.enter", event_id: 1, parent_event_id: null, depth: 0, payload: none}
  let child: Map[Any] = {kind: "run.start", event_id: 2, parent_event_id: 1, depth: 1, payload: none}
  let close: Map[Any] = {kind: "script.exit", event_id: 3, parent_event_id: 1, depth: 0, payload: none}
  let summary: Map[Any] = {type: "syscall.summary", syscall_count: 1}
  [root, child, close, summary]
}

# `rows` with `key` of row `index` set to `value`.
pure changed(rows: List[Map[Any]], index: Int, key: Str, value: Any) -> List[Map[Any]] {
  var copy = rows
  var row = copy[index]
  row[key] = value
  copy[index] = row
  copy
}

# `rows` without `key` in row `index`.
pure dropped(rows: List[Map[Any]], index: Int, key: Str) -> List[Map[Any]] {
  var copy = rows
  var row: Map[Any] = {}
  for name in copy[index].keys() {
    row[name] = copy[index].get(name) ?? null when name != key
  }
  copy[index] = row
  copy
}

# `text` repeated `count` times.
pure repeat(text: Str, count: Int) -> Str {
  let pieces: List[Str] = collect {
    for _ in range(count) {
      yield text
    }
  }
  pieces.join("")
}

# The reconciled native fixture.
pure native(rows: List[Map[Any]], status: Int) -> Result[results.Reconciled, Error] {
  results.reconcile_xsht(encode(rows)?, [CASE], status)
}

# `text` reconciled by the `runner` it came from.
pure reconciled(runner: Str, text: Str, selected: List[Str], status: Int) -> Result[results.Reconciled, Error] {
  if runner == "cargo" { results.reconcile_cargo(text, selected, status) } else { results.reconcile_xsht(text, selected, status) }
}

# The selected IDs and event stream files of a command line.
type CliFiles = {cases: Path, events: Path}

# Files for the command line: the selected IDs and the event stream.
proc cli_files(ctx: TestContext, events: Str, ids = [CASE]) [fs, error] -> Result[CliFiles] {
  let root = test.temp_dir(ctx)?
  let cases = fp"{root}/cases.json"
  let selected: List[Any] = [@ids]
  cases.write(results.py_dumps(selected)?)
  let file = fp"{root}/events.jsonl"
  file.write(events)
  CliFiles(cases:, events: file)
}

test test_trace_records_stream_large_complete_jsonl_and_reject_bad_inputs [fs, process, net, error] { |ctx|
  test.timeout(ctx, 120s)
  let file = fp"{test.temp_dir(ctx)?}/trace.jsonl"
  let filler = repeat("x", 1000)
  var parts = ["""{"kind": "script.enter", "event_id": 1, "parent_event_id": null, "depth": 0, "payload": {"type": "none"}}\n"""]
  for identity in range(2, 17002) {
    parts += [f"""{{"kind": "ordinary", "event_id": {identity}, "parent_event_id": 1, "payload": {{"data": "{filler}"}}}}\n"""]
  }
  parts += ["""{"kind": "script.exit", "event_id": 17002, "parent_event_id": 1, "depth": 0, "payload": {"type": "none"}}\n"""]
  parts += ["""{"type": "syscall.summary", "syscall_count": 1}\n"""]
  file.write(parts.join(""))
  assert fs.stat(file)?.size > 16MiB
  let rows = results.trace_records(file)?
  assert rows.len() == 17003
  assert results.str_of(results.field(rows[16982], "kind")) == "ordinary"
  assert results.str_of(results.field(rows[17002], "type")) == "syscall.summary"
  let huge = "{\"x\":\"" + repeat("x", 1MiB) + "\"}\n"
  for data in ["", """{"a":1}""", """{"a":1,"a":2}\n""", "[]\n", huge] {
    file.write(data)
    assert results.trace_records(file) is Err(results.ResultError.Invalid {..}), data[..20]
  }
  file.write(bytes.from_ints([255, 10])?)
  assert results.trace_records(file) is Err(results.ResultError.Invalid {..})
  file.truncate(129MiB)
  if let Err(results.ResultError.Invalid {message}) = results.trace_records(file) {
    assert "trace file exceeds" in message, message
  } else {
    test.fail("an oversized trace was accepted")
  }

  file.remove()
  fs.mkfifo(file, 0o600)
  if let Err(results.ResultError.Invalid {message}) = results.trace_records(file) {
    assert "regular file" in message, message
  } else {
    test.fail("a FIFO trace was accepted")
  }

  file.remove()
  fp"{file.parent()}/target".write("{}\n")
  file.symlink(to: p"target")
  assert results.trace_records(file) is Err(results.ResultError.Os {..})
}

test test_trace_stream_requires_root_and_contiguous_events_before_summary [fs, process, net, error] { |ctx|
  let rows = trace_rows()
  let file = fp"{test.temp_dir(ctx)?}/trace.jsonl"
  file.write(encode(rows)?)
  let read = results.trace_records(file)?
  let expected: Any = rows
  let actual: Any = read
  assert results.py_dumps(actual)? == results.py_dumps(expected)?
  let root = rows[0]
  let child = rows[1]
  let close = rows[2]
  let summary = rows[3]
  var later = summary
  later["kind"] = "run.end"
  later["event_id"] = 4
  later["parent_event_id"] = 2
  let empty: Map[Any] = {}
  later["payload"] = empty
  let variants = [
    rows[1..],
    [root, child, summary],
    [root, close, summary],
    changed(rows, 0, "depth", false),
    changed(rows, 2, "depth", 0.0),
    changed(rows, 1, "parent_event_id", 99),
    changed(rows, 1, "parent_event_id", null),
    [root, child, close, later],
    [root, child, close, summary, summary],
    [root, child, close],
    [root, child, summary, close],
  ]
  for variant in variants {
    file.write(encode(variant)?)
    assert results.trace_records(file) is Err(results.ResultError.Invalid {..}), encode(variant)?
  }
}

test test_trace_stream_rejects_changed_or_replaced_file [fs, process, net, error] { |ctx|
  let directory = test.temp_dir(ctx)?
  let file = fp"{directory}/trace.jsonl"
  let rows = trace_rows()
  for replace in [false, true] {
    file.write(encode([rows[0], changed(rows, 2, "event_id", 2)[2], rows[3]])?)
    let opened = results.trace_open(file)?
    if replace {
      file.rename(to: fp"{directory}/old", overwrite: true)
    }
    file.write("{\"event\":3}\n{\"event\":4}\n")
    if let Err(results.ResultError.Invalid {message}) = results.trace_read(opened) {
      assert "trace file changed" in message, message
    } else {
      test.fail(f"a changed trace was accepted (replace {replace})")
    }
  }
}

test test_cargo_diagnostics_reject_nonregular_input_without_blocking [fs, process, net, error] { |ctx|
  test.timeout(ctx, 10s)
  let fifo = fp"{test.temp_dir(ctx)?}/cargo.fifo"
  fs.mkfifo(fifo, 0o600)
  let outcome = results.cli_main(["--runner", "cargo", "--events", fifo.display(), "--cargo-diagnostics"])
  assert outcome.status == 2, outcome.stderr
  assert "regular file" in outcome.stderr, outcome.stderr
}

test test_cargo_diagnostics_caps_input_and_output [fs, process, net, error] { |ctx|
  let file = fp"{test.temp_dir(ctx)?}/cargo.jsonl"
  let rendered = "error: " + repeat("x", 6000)
  let message: Map[Any] = {rendered: rendered}
  let row: Any = {reason: "compiler-message", message: message}
  let line = results.py_dumps(row)? + "\n"
  file.write(repeat(line, 17))
  let output = results.cargo_diagnostics(file)?
  assert output.split("error: ").len() - 1 == 16
  assert "Cargo diagnostics limited to 16 messages" in output
  assert output.count_chars() < 16 * 4100
  file.write("{" + repeat("x", 3MiB))
  assert results.cargo_diagnostics(file)? == "Cargo diagnostic input limited to 2 MiB\n"
}

test test_cargo_discovery_requires_complete_unique_selected_tests [error] {
  let one: Map[Any] = {type: "test", event: "discovered", name: "one", ignore: false}
  let two: Map[Any] = {type: "test", event: "discovered", name: "two", ignore: true}
  let start: Map[Any] = {type: "suite", event: "discovery"}
  let done: Map[Any] = {type: "suite", event: "completed", tests: 2, benchmarks: 0, total: 2, ignored: 1}
  let rows = [start, one, two, done]
  assert results.discover_cargo(encode(rows)?)? == ["one", "two"]
  var empty = done
  empty["tests"] = 0
  empty["total"] = 0
  empty["ignored"] = 0
  for variant in [rows[..3], [start, one, one, two, done], [start, empty]] {
    assert results.discover_cargo(encode(variant)?) is Err(results.ResultError.Invalid {..}), encode(variant)?
  }
}

test test_cargo_timeout_progress_requires_a_running_test_and_terminal_result [error] {
  let rows = [cargo_start(1), cargo_row("test", "started", name: "one"), cargo_row("test", "timeout", name: "one"),
    cargo_row("test", "ok", name: "one"), cargo_suite("ok", 1, 0)]
  assert results.reconcile_cargo(encode(rows)?, ["one"], 0)?.status == 0
  for variant in [[rows[0], rows[2], rows[1], rows[3], rows[4]], [rows[0], rows[1], rows[2], rows[4]]] {
    assert results.reconcile_cargo(encode(variant)?, ["one"], 0) is Err(results.ResultError.Invalid {..}), encode(variant)?
  }
}

test test_native_nonzero_status_requires_a_terminal_or_run_reason [error] {
  let result = native(native_rows(status: 1), 1)?
  assert result.status == 1
  assert ! result.coverage_complete
}

test test_failed_native_invocation_retains_failure_without_events [fs, process, net, error] { |ctx|
  for raw in [1, 17, -9] {
    let result = results.reconcile_xsht("{", [CASE], raw)?
    assert result.status == 1
    assert ! result.coverage_complete
    assert result.unreconciled_selected == [CASE]
  }
  let files = cli_files(ctx, "", ids: ["one"])?
  let missing = fp"{files.events.parent()}/missing"
  let outcome = results.cli_main(["--runner", "xsht", "--events", missing.display(), "--cases-json", files.cases.display(),
    "--child-status", "1"])
  assert outcome.status == 1, outcome.stderr
  assert "No such file or directory" in outcome.stdout, outcome.stdout
}

test test_failed_cargo_invocation_retains_failure_without_events [fs, process, net, error] { |ctx|
  let result = results.reconcile_cargo("{", ["one"], 101)?
  assert result.status == 1
  assert ! result.coverage_complete
  assert result.unreconciled_selected == ["one"]
  let files = cli_files(ctx, "", ids: ["one"])?
  let missing = fp"{files.events.parent()}/missing"
  let outcome = results.cli_main(["--runner", "cargo", "--events", missing.display(), "--cases-json", files.cases.display(),
    "--child-status", "101"])
  assert outcome.status == 1, outcome.stderr
  assert "No such file or directory" in outcome.stdout, outcome.stdout
}

test test_native_failed_case_takes_precedence_while_reporting_cleanup_failure [error] {
  let cleanup: Any = {kind: "cleanup_failure", detail: "cleanup failed"}
  for status in [1, 2] {
    let result = native(changed(native_rows("failed", status), 3, "reason", cleanup), status)?
    assert result.status == 1
    assert result.child_status == status
    assert "cleanup_failure" in results.render_report(result)?
  }
  assert native(native_rows("failed", 2), 2) is Err(results.ResultError.Invalid {..})
  let coverage: Any = {kind: "coverage_failure", detail: "coverage failed; cleanup failure: fixture"}
  let result = native(changed(native_rows("passed", 1), 3, "reason", coverage), 1)?
  assert result.status == 1
  assert "cleanup failure" in results.render_report(result)?
}

test test_native_not_executed_cannot_follow_start [error] {
  assert native(native_rows("not_executed", 2), 2) is Err(results.ResultError.Invalid {..})
}

test test_native_run_reason_must_match_status [error] {
  let coverage: Any = {kind: "coverage_failure", detail: "incomplete"}
  assert native(changed(native_rows(status: 2), 3, "reason", coverage), 2) is Err(results.ResultError.Invalid {..})
}

test test_cancelled_case_cannot_turn_failed_run_into_cancellation [error] {
  let coverage: Any = {kind: "coverage_failure", detail: "coverage failed"}
  let result = native(changed(native_rows("cancelled", 1), 3, "reason", coverage), 1)?
  assert result.status == 1
  assert ! result.coverage_complete
}

test test_cli_reads_selected_ids_from_json_without_argument_expansion [fs, process, net, error] { |ctx|
  let files = cli_files(ctx, encode(native_rows())?, ids: [CASE])?
  let outcome = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", files.cases.display(),
    "--child-status", "0"])
  assert outcome.status == 0, outcome.stderr
  assert "Selected scope: passed" in outcome.stdout, outcome.stdout
}

test test_event_file_rejects_nonregular_and_oversized_input [fs, process, net, error] { |ctx|
  test.timeout(ctx, 10s)
  let files = cli_files(ctx, encode(native_rows())?)?
  let root = files.events.parent()
  let fifo = fp"{root}/events.fifo"
  fs.mkfifo(fifo, 0o600)
  let command = ["--runner", "xsht", "--events", fifo.display(), "--cases-json", files.cases.display(), "--child-status"]
  let blocked = results.cli_main([@command, "0"])
  assert blocked.status == 2, blocked.stderr
  assert "regular file" in blocked.stderr, blocked.stderr
  let oversized = fp"{root}/large.jsonl"
  oversized.write("")
  oversized.truncate(16MiB + 1)
  let large = ["--runner", "xsht", "--events", oversized.display(), "--cases-json", files.cases.display(), "--child-status"]
  let refused = results.cli_main([@large, "0"])
  assert refused.status == 2, refused.stderr
  assert "exceeds 16 MiB" in refused.stderr, refused.stderr
  let failed = results.cli_main([@large, "1"])
  assert failed.status == 1, failed.stderr
  assert "events_unavailable" in failed.stdout, failed.stdout
  let linked = fp"{root}/linked.jsonl"
  linked.symlink(to: files.events)
  let followed = results.cli_main(["--runner", "xsht", "--events", linked.display(), "--cases-json", files.cases.display(),
    "--child-status", "0"])
  assert followed.status == 2, followed.stdout
}

test test_unavailable_selection_preserves_observed_failure_and_cancellation [fs, process, net, error] { |ctx|
  let files = cli_files(ctx, encode(native_rows())?)?
  let missing = fp"{files.events.parent()}/missing"
  for expected in [{raw: "0", status: 2}, {raw: "1", status: 1}, {raw: "2", status: 2}, {raw: "130", status: 130}] {
    let outcome = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", missing.display(),
      "--child-status", expected.raw])
    assert outcome.status == expected.status, expected.raw
    assert "missing" in outcome.stderr, outcome.stderr
  }
  let cargo = results.cli_main(["--runner", "cargo", "--events", files.events.display(), "--cases-json", missing.display(),
    "--child-status", "2"])
  assert cargo.status == 1, cargo.stderr
}

test test_selected_id_file_rejects_nonregular_input_without_blocking [fs, process, net, error] { |ctx|
  test.timeout(ctx, 10s)
  let files = cli_files(ctx, encode(native_rows())?)?
  let root = files.events.parent()
  let fifo = fp"{root}/ids.fifo"
  fs.mkfifo(fifo, 0o600)
  let blocked = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", fifo.display(),
    "--child-status", "0"])
  assert blocked.status == 2, blocked.stderr
  assert "regular file" in blocked.stderr, blocked.stderr
  let oversized = fp"{root}/large.json"
  oversized.write("")
  oversized.truncate(16MiB + 1)
  let refused = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", oversized.display(),
    "--child-status", "0"])
  assert refused.status == 2, refused.stderr
  assert "exceeds 16 MiB" in refused.stderr, refused.stderr
  let command = ["--runner", "xsht", "--events", files.events.display(), "--cases-json", files.cases.display(), "--child-status", "0"]
  let passed = results.cli_main(command)
  assert passed.status == 0, passed.stderr
  files.cases.write(bytes.from_ints([255])?)
  let undecodable = results.cli_main(command)
  assert undecodable.status == 2, undecodable.stderr
  assert "utf-8" in undecodable.stderr, undecodable.stderr
}

test test_cli_preserves_case_reasons_in_full [fs, process, net, error] { |ctx|
  let reason: Any = {kind: "test_failure", detail: "expected 7\nactual 9"}
  let files = cli_files(ctx, encode(changed(native_rows("failed", 1), 2, "reason", reason))?)?
  let outcome = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", files.cases.display(),
    "--child-status", "1"])
  assert outcome.status == 1, outcome.stderr
  let expected = """
    Selected scope: failed (1 cases; xsht)
    Results: failed=1
    Child status: 1
    Coverage: complete
    Unresolved: \"tests/a.xsh::case\": failed {\"detail\": \"expected 7\\nactual 9\", \"kind\": \"test_failure\"}; runner exited 1
    Full: not run

    """
  assert outcome.stdout == expected, outcome.stdout
  var failed = cargo_row("test", "failed", name: "one")
  failed["stdout"] = "assertion failed\n" + repeat("x", 500)
  let rows = [cargo_start(1), cargo_row("test", "started", name: "one"), failed, cargo_suite("failed", 0, 1)]
  let report = results.render_report(results.reconcile_cargo(encode(rows)?, ["one"], 101)?)?
  assert "assertion failed\\n" in report, report
  assert repeat("x", 500) in report
  assert ! ("Details:" in report)
  assert "\"kind\": \"failed\"" in report, report
  assert results.py_splitlines(report).len() <= 8
}

test test_native_run_reason_remains_visible_when_all_cases_passed [error] {
  let cleanup: Any = {kind: "cleanup_failure", detail: "owned worker cleanup unresolved\nretained"}
  let result = native(changed(native_rows(status: 2), 3, "reason", cleanup), 2)?
  let report = results.render_report(result)?
  assert result.status == 2
  assert "cleanup_failure" in report
  assert "owned worker cleanup unresolved" in report
  assert ! ("Unresolved: none" in report)
  assert results.py_splitlines(report).len() <= 8
}

test test_cancellation_preserves_incomplete_coverage_and_raw_status [error] {
  let cargo = encode([cargo_start(1), cargo_row("test", "started", name: "one")])?
  let native_text = encode(native_rows()[..2])?
  for runner in ["cargo", "xsht"] {
    let text = if runner == "cargo" { cargo } else { native_text }
    let selected = if runner == "cargo" { ["one"] } else { [CASE] }
    let result = reconciled(runner, text, selected, 130)?
    assert result.status == 130, runner
    assert result.child_status == 130
    assert ! result.coverage_complete
    assert result.unreconciled_selected == selected
    assert result.cases.is_empty()
    assert "Coverage: incomplete" in results.render_report(result)?
    assert reconciled(runner, text, selected, 1)?.status == 1, runner
  }
}

test test_cli_cancellation_precedes_truncated_stream_but_does_not_pass_it [fs, process, net, error] { |ctx|
  let files = cli_files(ctx, "{", ids: ["one"])?
  for expected in [{raw: 130, status: 130}, {raw: 1, status: 1}] {
    let outcome = results.cli_main(["--runner", "cargo", "--events", files.events.display(), "--cases-json", files.cases.display(),
      "--child-status", f"{expected.raw}"])
    assert outcome.status == expected.status, outcome.stderr
    let report = outcome.stdout + outcome.stderr
    assert ! ("scope: passed" in report), report
    assert "incomplete" in report, report
    assert results.py_splitlines(report).len() <= 8
  }
}

test test_a_reduced_run_does_not_claim_complete_coverage [fs, process, net, error] { |ctx|
  let result = native(native_rows(), 0)?
  let full = results.render_report(result)?
  let reduced = results.render_report(result, outside_lane: 3)?
  assert "Coverage: complete" in full
  assert "Coverage: reduced (3 tests outside the lane)" in reduced
  assert ! ("Coverage: complete" in reduced)
  let files = cli_files(ctx, encode(native_rows())?)?
  let outcome = results.cli_main(["--runner", "xsht", "--events", files.events.display(), "--cases-json", files.cases.display(),
    "--child-status", "0", "--outside-lane", "3"])
  assert outcome.status == 0, outcome.stderr
  assert "Coverage: reduced (3 tests outside the lane)" in outcome.stdout, outcome.stdout
}

test test_native_required_scope_and_compact_report [error] {
  let result = native(native_rows(), 0)?
  assert result.status == 0
  assert result.cases.get(CASE)?.duration_ns == 7
  let report = results.render_report(result)?
  assert results.py_splitlines(report).len() <= 8
  assert "Selected scope: passed (1 cases; xsht)" in report
  assert "Full: not run" in report
}

test test_native_terminal_variants_never_make_required_skip_green [error] {
  let variants = [
    {outcome: "failed", raw: 1, expected: 1},
    {outcome: "timed_out", raw: 1, expected: 1},
    {outcome: "skipped", raw: 2, expected: 2},
    {outcome: "cancelled", raw: 130, expected: 130},
    {outcome: "not_executed", raw: 2, expected: 2},
  ]
  for variant in variants {
    var rows = native_rows(variant.outcome, variant.raw)
    if variant.outcome == "not_executed" {
      rows = [rows[0], rows[2], rows[3]]
    }
    let result = native(rows, variant.raw)?
    assert result.status == variant.expected, variant.outcome
    assert result.child_status == variant.raw
    let report = results.render_report(result)?
    assert "fixture outcome" in report, report
    let reason = results.field(rows[-2], "reason").require(Map[Any])?
    assert (results.str_of(results.field(reason, "kind")) ?? "") in report, report
    assert ! ("Unresolved: none" in report)
  }
}

test test_native_rejects_schema_scope_lifecycle_counts_and_truncation [error] {
  let original = native_rows()
  let doubled: List[Any] = [CASE, CASE]
  let empty: Map[Any] = {}
  var variants = [
    original[..3],
    [@original, original[3]],
    [original[1], original[0], original[2], original[3]],
    [original[0], original[2], original[1], original[3]],
    [original[0], original[1], original[1], original[2], original[3]],
    changed(original, 0, "schema", 2),
    changed(original, 2, "duration_ns", true),
    changed(original, 2, "reason", empty),
    changed(original, 3, "completed", 0),
    changed(original, 2, "case_id", "other"),
    changed(original, 1, "run_id", "other"),
    changed(original, 0, "selected", doubled),
    dropped(original, 2, "reason"),
    dropped(original, 3, "reason"),
    dropped(original, 3, "counts"),
  ]
  for rows in variants {
    assert native(rows, 0) is Err(results.ResultError.Invalid {..}), encode(rows)?
  }
  let text = encode(original)?
  for bad in [text.byte_slice(0, length: text.byte_len() - 1), text.replace("\"schema\": 1", with: "\"schema\": 1, \"schema\": 1"), "{}\n{"] {
    assert results.reconcile_xsht(bad, [CASE], 0) is Err(_), bad
  }
  let contradiction = native(original, 1)?
  assert contradiction.status == 1
  assert ! contradiction.coverage_complete
}

test test_cargo_actual_libtest_shape_reconciles_raw_failure_status [error] {
  var failed = cargo_row("test", "failed", name: "two")
  failed["stdout"] = "assertion failed\n"
  var suite = cargo_suite("failed", 1, 1)
  suite["measured"] = 0
  suite["filtered_out"] = 17
  suite["exec_time"] = 0.01
  let rows = [cargo_start(2), cargo_row("test", "started", name: "one"), cargo_row("test", "ok", name: "one"),
    cargo_row("test", "started", name: "two"), failed, suite]
  let result = results.reconcile_cargo(encode(rows)?, ["two", "one"], 101)?
  assert result.status == 1
  assert result.child_status == 101
  assert result.selected == ["one", "two"]
  let reason = result.cases.get("two")?.reason.require(Map[Any])?
  assert results.str_of(results.field(reason, "detail")) == "assertion failed\n"
  for variant in [rows[..5], [@rows, rows[5]], [rows[0], rows[1], @rows[1..]], [rows[0], @rows[2..]]] {
    let incomplete = results.reconcile_cargo(encode(variant)?, ["one", "two"], 101)?
    assert incomplete.status == 1, encode(variant)?
    assert ! incomplete.coverage_complete
    assert incomplete.unreconciled_selected == ["one", "two"]
  }
}

test test_cli_matches_the_python_usage_and_exit_contract [fs, process, net, error] { |ctx|
  let help = results.cli_main(["-h"])
  assert help.status == 0 and help.stdout == results.HELP and help.stderr == ""
  let missing = results.cli_main([])
  assert missing.status == 2
  assert missing.stderr == results.USAGE + "results.xsh: error: the following arguments are required: --runner, --events\n", missing.stderr
  let choice = results.cli_main(["--runner", "x", "--events", "e"])
  assert "argument --runner: invalid choice: 'x' (choose from 'xsht', 'cargo')" in choice.stderr, choice.stderr
  let rows = [cargo_start(1), cargo_row("test", "started", name: "one"), cargo_row("test", "ok", name: "one"), cargo_suite("ok", 1, 0)]
  let files = cli_files(ctx, encode(rows)?, ids: ["one"])?
  let script = p"dev/performance/cli/results.xsh".read_text()?
  let ran = test.expect(ctx, script, status: 0, args: ["--runner", "cargo", "--events", files.events, "--cases-json",
    files.cases, "--child-status", "0"])?
  assert ran.stdout == "Selected scope: passed (1 cases; cargo)\nResults: passed=1\nChild status: 0\nCoverage: complete\nUnresolved: none\nFull: not run\n", ran.stdout
}

test test_result_rendering_keeps_python_unicode_escapes {
  let text = "a\u{1f}\u{7f}\u{85}é中🦀e\u{301}\u{2028}\u{2029}"
  assert results.py_quote(text) == "\"a\\u001f\\u007f\\u0085\\u00e9\\u4e2d\\ud83e\\udd80e\\u0301\\u2028\\u2029\""
  assert results.py_repr(text) == "'a\\x1f\\x7f\\x85é中🦀e\u{301}\\u2028\\u2029'"
}

test test_json_parity_details_follow_python [error] {
  assert results.decode_json("""{"a": 1, "a": 2}""", true) is Err(_)
  assert results.decode_json("""{"a": 1, "a": 2}""", false) is Ok(_)
  if let Err(failure) = results.records("""{"a": 1, "a": 2}\n""") {
    assert failure.message == "duplicate field: a", failure.message
  } else {
    test.fail("a repeated field was accepted")
  }

  let float_value = results.decode_json("[1.0, 0.5, 1e2]", false)?
  assert results.py_dumps(float_value)? == "[1.0, 0.5, 100.0]"
  assert results.rounded_ns(0.0000000005) == 0
  assert results.rounded_ns(0.0000000015) == 2
  assert results.rounded_ns(0.25) == 250000000
  assert results.py_splitlines("a\r\nb\x0bc\u{2028}d\n") == ["a", "b", "c", "d"]
  assert results.py_splitlines_keepends("a\r\nb\x0bc\u{2028}d\ne") == ["a\r\n", "b\x0b", "c\u{2028}", "d\n", "e"]
  assert results.py_splitlines_keepends("").is_empty() and results.py_splitlines_keepends("\n\n") == ["\n", "\n"]
  assert results.py_path("./a//b/") == "a/b"
}

test test_json_native_float_results_match_python [error] {
  for text in [
    "[1.0, -0.0, -1e-999, 2e2, 5e-324, 1.7976931348623157e308]",
    "[9007199254740993, 9007199254740993e0, 9007199254740993.00000000001]",
    "[0.500000000000000055511151231257827021181583404541015625, 0.500000000000000055511151231257827021181583404541015626]",
    """{"10.0 in a key": {"value": -3.125, "text": "1.0 in a value"}, "other": [false, {"negative": -0e900}]}""",
  ] {
    let decoded = results.decode_json(text, true)?
    assert json.encode(decoded)? == json.encode(results.py_loads(text, true)?)?, text
    assert json.encode(decoded)? == json.encode(json.decode(text)?)?, text
  }
}

test test_json_native_rejections_keep_python_values_and_messages [error] {
  let wide = results.decode_json("9223372036854775808", true)?
  assert wide.require(Map[Any])?[results.BIG_INT_KEY] == "9223372036854775808"
  let duplicate = results.decode_json(r"""{"n": 1.5, "\u006e": 2.5}""", false)?
  assert json.encode(duplicate)? == """{"n":2.5}"""
  if let Err(failure) = results.decode_json("[1.5,]", true) {
    assert failure.message == "Illegal trailing comma before end of array: line 1 column 5 (char 4)", failure.message
  } else {
    test.fail("invalid JSON was accepted")
  }

  assert results.py_dumps(results.decode_json("[NaN, Infinity, -Infinity, 1e999]", false)?)? == "[NaN, Infinity, -Infinity, Infinity]"
}
