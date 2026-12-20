use performance.rank
use performance.results
use performance.test_plan

const CARGO = """
  running 3 tests
  test one ... ok <0.250s>
  test two ... FAILED <1.500s>
  test three ... ignored, manual

  test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 1.75s

  """

# The native event stream of one passed case; Python's `native_rows`
# fixture from `test_results.py`.
pure native_rows() -> List[Map[Any]] {
  var counts: Map[Any] = {}
  for name in results.OUTCOMES {
    counts[name] = if name == "passed" { 1 } else { 0 }
  }
  let selected: List[Any] = ["tests/a.xsh::case"]
  let started: Map[Any] = {schema: 1, run_id: "native-fixture", event: "run_started", selected: selected, workers: 2}
  let begun: Map[Any] = {schema: 1, run_id: "native-fixture", event: "case_started", case_id: "tests/a.xsh::case", worker: 0,
    start_offset_ns: 0}
  let finished: Map[Any] = {schema: 1, run_id: "native-fixture", event: "case_finished", case_id: "tests/a.xsh::case",
    outcome: "passed", reason: null, duration_ns: 7}
  let summary: Map[Any] = {schema: 1, run_id: "native-fixture", event: "run_finished", status: 0, reason: null, selected: 1,
    completed: 1, counts: counts, duration_ns: 11}
  [started, begun, finished, summary]
}

# One JSON line per row.
pure encode(rows: List[Map[Any]]) -> Result[Str, Error] {
  var text = ""
  for row in rows {
    let value: Any = row
    text += results.py_dumps(value)? + "\n"
  }
  Ok(text)
}

# `row` with `key` set to `value`.
pure with_field(row: Map[Any], key: Str, value: Any) -> Map[Any] {
  var copy = row
  copy[key] = value
  copy
}

# The position of `part` in `text`, or -1.
pure position(text: Str, part: Str) -> Int {
  let found = text.find(part)
  if let index = found { index } else { -1 }
}

test test_native_schedule_and_rankings [error] {
  var rows = native_rows()
  let selected: List[Any] = ["tests/a.xsh::case", "tests/b.xsh::slow"]
  rows[0] = with_field(with_field(rows[0], "selected", selected), "workers", 3)
  let slow_start = with_field(with_field(with_field(rows[1], "case_id", "tests/b.xsh::slow"), "worker", 1), "start_offset_ns", 2)
  rows = [rows[0], rows[1], slow_start, @rows[2..]]
  let slow_finish = with_field(with_field(rows[3], "case_id", "tests/b.xsh::slow"), "duration_ns", 9)
  rows = [rows[0], rows[1], rows[2], rows[3], slow_finish, rows[4]]
  var counts: Map[Any] = {}
  for name in results.OUTCOMES {
    counts[name] = if name == "passed" { 2 } else { 0 }
  }
  rows[5] = with_field(with_field(with_field(rows[5], "selected", 2), "completed", 2), "counts", counts)
  let saved = encode(rows)?
  let summary = rank.summarize_native(rank.native_schedule(saved)?, 10)?
  assert summary == rank.native_summary(saved, 10)?
  let output = rank.render_native(summary)
  assert "case sum 0.000000s" in output, output
  assert position(output, "tests/b.xsh::slow") < position(output, "tests/a.xsh::case"), output
  assert "Last to finish: tests/b.xsh::slow" in output, output
  assert "  1: " in output, output
  assert "  2: 0.000000s 0.000000s" in output, output
}

test test_cargo_runner_records_report_time_output_and_preserves_exit_status [fs, process, env, error] { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the cargo runner takes its lock with util-linux `flock`"); return }
  let directory = test.temp_dir(ctx)?
  let harness = fp"{directory}/harness"
  harness.write("#!/bin/sh\nprintf '%s\\n' \"$*\"\nexit 7\n", mode: 0o755)
  let lock = fp"{directory}/lock"
  let script = fp"{fs.cwd()?}/dev/cargo_test_runner.sh"
  let lock_setting = f"XSH_CARGO_TEST_LOCK_FILE={lock}"
  let timings_setting = f"XSH_CARGO_TIMINGS_DIR={directory}"
  let outcome = run.capture --text env $lock_setting $timings_setting flock -x $lock $script $harness
  assert outcome.status.shell_code()? == 7, outcome.stderr
  assert outcome.stdout == "-Z unstable-options --report-time\n", outcome.stdout
  let entries = fs.children(directory)? |> map .name |> sort()
  let timings = entries |> where { .starts_with("cargo-harness.") } |> collect
  assert timings.len() == 1, entries.join(" ")
  assert fp"{directory}/{timings[0]}".read_text()? == outcome.stdout
  assert ! (entries |> any { .ends_with(".status") }), entries.join(" ")
}

test test_cargo_duration_and_missing_duration [error] {
  let output = rank.render_cargo(rank.cargo_summary(CARGO, 10)?)
  assert "Cargo cases: 2, case sum 1.750000s" in output, output
  assert position(output, "1.500000s two") < position(output, "0.250000s one"), output
  assert rank.cargo_summary(CARGO.replace(" <0.250s>", with: ""), 10) is Err(results.ResultError.Invalid {..})
  assert rank.cargo_summary(CARGO.replace("test one ... ok <0.250s>\n", with: ""), 10) is Err(results.ResultError.Invalid {..})
}

test test_json_record_combines_native_and_cargo_summaries [fs, process, net, error] { |ctx|
  let directory = test.temp_dir(ctx)?
  let native = fp"{directory}/native-events.jsonl"
  native.write(encode(native_rows())?)
  let cargo = fp"{directory}/cargo-integration-0123456789abcdef.AbCdEf"
  cargo.write("test one ... ok <0.250s>\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s\n")
  let out = fp"{directory}/health.json"
  let script = p"dev/performance/cli/rank.xsh".read_text()?
  let ran = test.expect(ctx, script, status: 0, args: ["--json", out, "--label", "abc", native, cargo])?
  assert ran.stderr == "", ran.stderr
  let record = json.decode(out.read_text()?)?.require(Map[Any])?
  assert results.str_of(results.field(record, "label")) == "abc"
  let binaries = results.field(record, "cargo").require(List[Map[Any]])?
  assert results.str_of(results.field(binaries[0], "binary")) == "integration"
  assert results.py_dumps(results.field(binaries[0], "cases"))? == """[{"case": "one", "duration_ns": 250000000}]"""
  let natives = results.field(record, "native").require(List[Map[Any]])?
  assert results.str_of(results.field(natives[0], "source")) == "native-events.jsonl"
}

test test_native_ranking_accepts_skipped_cases_and_rejects_unfinished_starts [error] {
  var rows = native_rows()
  rows[2] = with_field(rows[2], "outcome", "skipped")
  assert "Native run:" in rank.render_native(rank.native_summary(encode(rows)?, 10)?)
  let unfinished = [rows[0], rows[1], rows[3]]
  assert rank.native_summary(encode(unfinished)?, 10) is Err(results.ResultError.Invalid {..})
}

test test_cli_reports_usage_errors_and_partial_output_as_python_did [fs, process, net, error] { |ctx|
  let help = rank.cli_main(["-h"])
  assert help.status == 0 and help.stdout == rank.HELP
  let none = rank.cli_main([])
  assert none.status == 2
  assert none.stderr == rank.USAGE + "rank.xsh: error: the following arguments are required: events\n", none.stderr
  let zero = rank.cli_main(["--limit", "0", "x"])
  assert zero.stderr == rank.USAGE + "rank.xsh: error: --limit must be positive\n", zero.stderr
  let directory = test.temp_dir(ctx)?
  let good = fp"{directory}/cargo-x"
  good.write(CARGO)
  let bad = fp"{directory}/bad"
  bad.write("junk\n")
  let out = fp"{directory}/out.json"
  let partial = rank.cli_main(["--json", out.display(), good.display(), bad.display()])
  assert partial.status == 2
  assert partial.stdout == f"{good}:\nCargo cases: 2, case sum 1.750000s\nCases (duration):\n  1.500000s two\n  0.250000s one\n{bad}:\n", partial.stdout
  assert partial.stderr == "rank: incomplete Cargo output: test lines and result summaries disagree\n", partial.stderr
  assert ! out.exists()?
  let rows = native_rows()
  var summary: Map[Any] = {}
  for key in rows[3].keys() {
    summary[key] = rows[3].get(key) ?? null when key != "duration_ns"
  }
  let missing = fp"{directory}/native.jsonl"
  missing.write(encode([rows[0], rows[1], rows[2], summary])?)
  let keyless = rank.cli_main([missing.display()])
  assert keyless.status == 2 and keyless.stderr == "rank: 'duration_ns'\n", keyless.stderr
}

test test_seconds_and_binary_names_follow_python [error] {
  assert rank.seconds(1500000000) == "1.500000s"
  assert rank.seconds(500) == "0.000000s"
  assert rank.seconds(1500) == "0.000002s"
  assert rank.cargo_binary("cargo-integration-0123456789abcdef.AbCdEf") == "integration"
  assert rank.cargo_binary("cargo-x-0123456789ABCDEF.z") == "x-0123456789ABCDEF"
  assert rank.cargo_binary("cargo-a.b.c") == "a.b"
  assert rank.cargo_binary(".hidden") == ""
  let ties = "test a ... ok <0.0000000005s>\ntest b ... ok <0.0000000015s>\ntest result: ok. 2 passed; 0 failed; 0 ignored;\n"
  let summary = rank.cargo_summary(ties, 10)?
  assert summary.case_sum_ns == 2
}

test test_exact_shard_plan_reuses_measured_runs_and_conserves_membership [error] {
  let ids = ["tests/a.xsh::case"]
  let prior = results.reconcile_xsht(encode(native_rows())?, ids, 0)?
  let inventory = ["tests/c.xsh::new", ids[0], "tests/b.xsh::new"]
  let cases = test_plan.cases(inventory, prior)?
  assert cases[0].estimate_ns == 7 and cases[1].estimate_ns == null and cases[2].estimate_ns == null
  let plan = test_plan.plan(cases, 2)?
  assert plan.shards[0].estimated_ns == 7 and plan.shards[1].estimated_ns == 0
  assert plan.shards[0].unknown == 1 and plan.shards[1].unknown == 1
  assert test_plan.exact_ids(plan.shards[0]) == ["tests/a.xsh::case", "tests/c.xsh::new"]
  assert test_plan.exact_ids(plan.shards[1]) == ["tests/b.xsh::new"]
  assert test_plan.plan([cases[2], cases[1], cases[0]], 2)? == plan
  assert test_plan.plan([cases[0], cases[0]], 1) is Err(results.ResultError.Invalid {..})
  assert test_plan.plan(cases, 0) is Err(results.ResultError.Invalid {..})
  assert test_plan.plan([test_plan.TestCase(ids[0], -1)], 1) is Err(results.ResultError.Invalid {..})
}

test test_duration_balancing_uses_longest_jobs_first [error] {
  let cases = [
    test_plan.TestCase("b", 5),
    test_plan.TestCase("a", 5),
    test_plan.TestCase("c", 3),
    test_plan.TestCase("d", 3),
  ]
  let plan = test_plan.plan(cases, 2)?
  assert plan.shards[0].estimated_ns == 8 and plan.shards[1].estimated_ns == 8
  assert test_plan.exact_ids(plan.shards[0]) == ["a", "c"]
  assert test_plan.exact_ids(plan.shards[1]) == ["b", "d"]
}

test test_timing_runs_preserve_skips_without_weakening_exact_acceptance [error] {
  var rows = native_rows()
  let reason = {kind: "skip", detail: "not eligible here"}
  rows[2] = with_field(with_field(rows[2], "outcome", "skipped"), "reason", reason)
  let counts: Map[Int] = {name: if name == "skipped" { 1 } else { 0 } for name in results.OUTCOMES}
  rows[3] = with_field(rows[3], "counts", counts)
  let ids = ["tests/a.xsh::case"]
  let event_text = encode(rows)?
  let history = results.xsht_timing_run(event_text, ids, 0)?
  let cases = test_plan.cases(ids, history)?
  assert cases[0].estimate_ns == null
  assert results.reconcile_xsht(event_text, ids, 0) is Err(results.ResultError.Invalid {..})
  assert results.xsht_timing_run(encode(rows[..3])?, ids, 0) is Err(results.ResultError.Invalid {..})
}

# Run the real native runner in its own fixture root, capturing stdout for
# the canonical inventory and preserving status and diagnostics.
proc fixture_command(root: Path, bin: Path, args: List[Str], output: Path) [fs, process, error] -> Result[Int] {
  let diagnostics = fp"{output.parent()}/diagnostics"
  let cmd = process.command_argv(bin, [bin, @args], root, {}, b"", output, diagnostics, timeout: 30s)
  let status = process.run(cmd)?
  status.shell_code()
}

test test_real_xsht_consumes_exact_shards_and_refuses_missing_ids [fs, process, net, error] { |ctx|
  let repository = fs.cwd()?
  let runner = fp"{ctx.xsh_bin.parent()}/xsht"
  let root = test.temp_dir(ctx, name: "test-plan-runner")?
  fp"{root}/tests".mkdir()
  fp"{root}/tests/test-plan-fixture.xsh".write("""
    test alpha { assert 1 == 1 }
    """)
  let escaped = fp"{root}/tests/test-plan\nwith\rline-breaks.xsh"
  escaped.write("""
    test beta { assert 2 == 2 }
    test gamma { assert 3 == 3 }
    """)
  let inventory_file = fp"{root}/inventory.json"
  let history = fp"{root}/history.jsonl"
  let output = fp"{root}/output"
  assert fixture_command(root, runner, ["test", "--list-json"], inventory_file)? == 0, fp"{root}/diagnostics".read_text()?
  assert fixture_command(root, runner, ["test", "--events-jsonl", history.display()], output)? == 0, fp"{root}/diagnostics".read_text()?
  let inventory = results.ids_of(results.case_file(inventory_file)?)?
  assert inventory == [
    "tests/test-plan\nwith\rline-breaks.xsh::beta",
    "tests/test-plan\nwith\rline-breaks.xsh::gamma",
    "tests/test-plan-fixture.xsh::alpha",
  ]

  # Keep one previously executed test, then normalize its duration to zero
  # so the other eligible cases exercise unknown estimates reproducibly.
  let narrow_ids = fp"{root}/history-ids.json"
  narrow_ids.write(json.encode([inventory[0]])? + "\n")
  let narrow_events = fp"{root}/history-exact.jsonl"
  assert fixture_command(root, runner, ["test", "--exact-ids-file", narrow_ids.display(), "--events-jsonl", narrow_events.display()], output)? == 0
  let narrowed = results.records(results.event_file(narrow_events)?)?
  let zero_history = fp"{root}/history-zero.jsonl"
  let zero_rows = [if results.str_of(results.field(row, "event")) == "case_finished" { with_field(row, "duration_ns", 0) } else { row } for row in narrowed]
  zero_history.write(encode(zero_rows)?)

  let script = fp"{repository}/dev/performance/cli/test-plan.xsh"
  let observed = collect {
    for index in range(3) {
      let shard = fp"{root}/shard-{index}.json"
      let invocation = [script.display(), "--", inventory_file.display(), zero_history.display(), "0", "3", f"{index}"]
      assert fixture_command(repository, ctx.xsh_bin, invocation, shard)? == 0, fp"{root}/diagnostics".read_text()?
      let ids = results.ids_of(results.case_file(shard)?)?
      assert ids.len() == 1
      let events = fp"{root}/shard-{index}.jsonl"
      assert fixture_command(root, runner, ["test", "--exact-ids-file", shard.display(), "--events-jsonl", events.display()], output)? == 0, fp"{root}/diagnostics".read_text()?
      let executed = results.reconcile_xsht(results.event_file(events)?, ids, 0)?
      for id in executed.selected { yield id }
    }
  }
  assert results.ids(observed)? == inventory

  let stale = fp"{root}/stale.json"
  stale.write("[\"tests/test-plan-fixture.xsh::does_not_exist\"]\n")
  assert fixture_command(root, runner, ["test", "--exact-ids-file", stale.display()], output)? != 0
  assert "missing exact test ID" in fp"{root}/diagnostics".read_text()?

  fp"{root}/tests/test-skip-fixture.xsh".write("""test omitted { test.skip("fixture skip") }""")
  let listed_skip = fp"{root}/listed-skip.json"
  assert fixture_command(root, runner, ["test", "--list-json", "test-skip-fixture"], listed_skip)? == 0
  assert results.ids_of(results.case_file(listed_skip)?)?.len() == 1
  let skip_events = fp"{root}/skip-events.jsonl"
  let skip_status = fixture_command(root, runner,
    ["test", "--exact-ids-file", listed_skip.display(), "--events-jsonl", skip_events.display()], output)?
  assert skip_status == 2
  let skip_summary = results.reconcile_xsht(results.event_file(skip_events)?, results.ids_of(results.case_file(listed_skip)?)?, skip_status)?
  assert skip_summary.status == 2 and skip_summary.coverage_complete
}

test test_zero_and_unknown_durations_still_produce_executable_shards [error] {
  let zero_a = test_plan.TestCase("a", 0)
  let zero_b = test_plan.TestCase("b", 0)
  let unknown_a = test_plan.TestCase("a", null)
  let unknown_b = test_plan.TestCase("b", null)
  for cases in [[zero_a, unknown_b], [zero_a, zero_b], [unknown_a, unknown_b]] {
    let planned = test_plan.plan(cases, 2)?
    assert test_plan.exact_ids(planned.shards[0]) == ["a"]
    assert test_plan.exact_ids(planned.shards[1]) == ["b"]
    assert test_plan.plan([cases[1], cases[0]], 2)? == planned
  }
}
