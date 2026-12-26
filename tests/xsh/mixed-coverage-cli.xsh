type MixedCliSite = {kind: Str, name: Str, calls: Int, scalar_plan_calls: Int}
type MixedCliCompleteness = {dropped: Int, omitted_path_calls: Int}
type MixedCliProfile = {complete: Bool, execution_status: Int, completeness: MixedCliCompleteness, sites: List[MixedCliSite]}

proc pure_counts(report: MixedCliProfile, name: Str) -> List[Int] {
  var calls = 0
  var scalar = 0
  for site in report.sites {
    if site.kind == "pure" and site.name == name {
      calls += site.calls
      scalar += site.scalar_plan_calls
    }
  }
  [calls, scalar]
}

test test_mixed_scalar_cli_observations_match_forced_frames { |ctx|
  let root = test.temp_dir(ctx, name: "mixed-scalar-cli")?.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let sources = [
    {name: "success", source: r"""pure multi(x: Int) -> Int {
  let y = if x > 0 { x + 1 } else if x == 0 { 5 } else { x - 1 }
  y + 7
}
pure bool_value(x: Int) -> Bool {
  let y = if x > 0 { x == 2 } else { x == 0 }
  y
}
pure skip_later(x: Int) -> Int {
  let y = if x > 0 { 11 } else if x != 0 and 100 / x > 3 { 29 } else { 22 }
  y + 7
}
pure masked_arm(x: Int) -> Int {
  let y = if x == 0 { 31 } else { 100 / x }
  y + 1
}
pure nested(x: Int) -> Int {
  let y = if x > 0 { if x > 3 { 17 } else { 18 } } else { 19 }
  y + 1
}
pure inner(x: Int) -> Int { x + 3 }
pure nested_call(x: Int) -> Int {
  let y = if x > 0 { inner(x) } else { 8 }
  y + 1
}
pure method_call(x: Int) -> Int {
  let y = if x > 0 { x.bit_or(4) } else { 8 }
  y + 1
}
pure terminal_mix(x: Int) -> Int {
  let chosen = x > 0
  let negated = !chosen
  if negated { return 11 } else { return 12 }
}
pure terminal_call(x: Int) -> Int {
  if x > 0 { return inner(x) } else { return x - 3 }
}
pure terminal_method(x: Int) -> Int {
  if x > 0 { return inner(x).bit_or(4) } else { return x - 3 }
}
pure extra_value_block(x: Int) -> Int {
  let y = if x > 0 { let a = x + 1; a } else { 5 }
  y + 7
}
for x in [-1, 0, 2, 50] {
  print multi(x)
  print bool_value(x)
  print nested(x)
  print nested_call(x)
  print method_call(x)
  print terminal_mix(x)
  print extra_value_block(x)
}
print skip_later(1)
print masked_arm(0)
assert terminal_call(2) == 5
assert terminal_call(0) == -3
assert terminal_method(2) == 5
assert terminal_method(0) == -3
"""},
    {name: "call-fault", source: r"""pure inner_fault(value: Int) -> Int {
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}
pure outer_fault(value: Int) -> Int {
  let first = value + 1
  let nested = if first > 0 { inner_fault(value) } else { 8 }; nested
}
let _ = outer_fault(0)
print "unreached"
"""},
    {name: "argument-fault", source: r"""pure inner_fault(value: Int) -> Int {
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}
pure outer_fault(value: Int) -> Int {
  let first = value + 1
  if first > 0 { return inner_fault(100 / value) } else { return 8 }
}
let _ = outer_fault(0)
print "unreached"
"""},
    {name: "method-fault", source: r"""pure inner_fault(value: Int) -> Int {
  let before = value + 1
  let bad = before / value
  let after = bad + 3
  after
}
pure outer_fault(value: Int) -> Int {
  let first = value + 1
  let nested = if first > 0 { (value - 1).bit_or(4) } else { 8 }; nested
}
let _ = outer_fault(0)
print "unreached"
"""},
  ]
  let success_output = r"""5
false
20
9
9
11
12
12
true
20
9
9
11
12
10
true
19
6
7
12
10
58
false
18
54
55
12
58
18
32
"""
  for item in sources {
    let script = fp"{root}/{item.name}.xsh"
    script.write(item.source)
    var normal_stdout = ""
    var normal_stderr = ""
    var covered_trace = ""
    for mode in ["plain", "covered", "forced"] {
      let traces = fp"{root}/{item.name}-{mode}-traces"
      let report = fp"{root}/{item.name}-{mode}.json"
      let stdout = fp"{root}/{item.name}-{mode}.stdout"
      let stderr = fp"{root}/{item.name}-{mode}.stderr"
      var environment: Map[Str, Bytes] = {HOME: root.bytes(), XSH_PREPARED_CACHE: b"off"}
      if mode != "plain" {
        environment["XSH_COVERAGE_TRACE_DIR"] = traces.bytes()
        environment["XSH_COVERAGE_COUNTED_V1_DIR"] = traces.bytes()
      }
      if mode == "forced" { environment["XSH_INTERNAL_TEST_FORCE_FRAMES"] = b"1" }
      let command = process.command_argv(tool, [tool, "profile", "--quiet", "--json", report, script], cwd: root, stdout:, stderr:, env_clear: true, env: environment)
      let status = process.run(command)?
      let expected_status = if item.name == "success" { 0 } else { 3 }
      assert status.exited_with(expected_status), stderr.read_text()?
      let actual_stdout = stdout.read_text()?
      let actual_stderr = stderr.read_text()?
      if item.name == "success" {
        assert actual_stdout == success_output and actual_stderr == ""
      } else {
        assert actual_stdout == ""
        let error = if item.name == "method-fault" { "integer-bitset" } else { "division-by-zero" }
        assert error in actual_stderr, actual_stderr
      }
      if mode == "plain" {
        normal_stdout = actual_stdout
        normal_stderr = actual_stderr
      } else {
        assert actual_stdout == normal_stdout and actual_stderr == normal_stderr, item.name
        let files = traces.glob("*.jsonl")?
        assert files.len() == 1, item.name
        let trace = files[0].read_text()?
        assert "coverage.statement" in trace and "count" in trace, item.name
        if mode == "covered" { covered_trace = trace } else { assert trace == covered_trace, item.name }
      }
      let profile = json.read(report)?.require(MixedCliProfile)?
      assert profile.complete and profile.execution_status == expected_status, item.name
      assert profile.completeness.dropped == 0 and profile.completeness.omitted_path_calls == 0, item.name
      if item.name == "success" {
        for name in ["multi", "bool_value", "nested", "nested_call", "method_call", "terminal_mix", "extra_value_block", "inner", "skip_later", "masked_arm", "terminal_call", "terminal_method"] {
          let calls = if name in ["skip_later", "masked_arm"] { 1 } else if name in ["terminal_call", "terminal_method"] { 2 } else { 4 }
          let scalar = if mode == "forced" or name == "extra_value_block" { 0 } else { calls }
          assert pure_counts(profile, name) == [calls, scalar], f"{mode} {name}"
        }
      } else {
        assert pure_counts(profile, "outer_fault")[0] == 1, item.name
        assert pure_counts(profile, "inner_fault")[0] == (if item.name == "call-fault" { 1 } else { 0 }), item.name
        if mode == "forced" {
          assert pure_counts(profile, "outer_fault")[1] == 0 and pure_counts(profile, "inner_fault")[1] == 0
        }
      }
    }
  }
}

type MixedCoverageRunHeader = {event: Str, schema: Int, run_id: Str}
type MixedCoverageRunStart = {selected: List[Str], workers: Int}
type MixedCoverageCaseStart = {case_id: Str}
type MixedCoverageCaseEnd = {case_id: Str, outcome: Str}
type MixedCoverageCounts = {passed: Int, failed: Int, skipped: Int, timed_out: Int, cancelled: Int, not_executed: Int}
type MixedCoverageRunEnd = {status: Int, selected: Int, completed: Int, counts: MixedCoverageCounts}

test test_coverage_decisions_and_pipeline_files_on_forced_frames { |ctx|
  let root = test.temp_dir(ctx, name: "forced-coverage-files")?.resolve()?
  let checkout = ctx.file.parent().parent().parent().resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let events = fp"{root}/events.jsonl"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let expected = [
    "tests/xsh/coverage-decisions.xsh::test_coverage_calibrates_lines_decisions_and_child_gaps",
    "tests/xsh/coverage-decisions.xsh::test_coverage_counts_repeated_native_parallel_and_child_calls",
    "tests/xsh/coverage-decisions.xsh::test_coverage_keeps_lazy_boolean_reports_equal_on_both_routes",
    "tests/xsh/coverage-decisions.xsh::test_coverage_keeps_regex_pattern_reports_equal_on_both_routes",
    "tests/xsh/coverage-decisions.xsh::test_coverage_keeps_stream_pattern_reports_equal_across_batches",
    "tests/xsh/coverage-decisions.xsh::test_coverage_keeps_value_method_reports_equal_on_both_routes",
    "tests/xsh/coverage-decisions.xsh::test_coverage_reports_fused_byte_scanner_without_selecting_branch_arms",
    "tests/xsh/coverage-decisions.xsh::test_coverage_reports_fused_line_scan_decisions",
    "tests/xsh/coverage-decisions.xsh::test_coverage_reports_match_loop_and_assertion_decisions",
    "tests/xsh/coverage-decisions.xsh::test_coverage_reports_the_lines_of_a_block_that_only_gives_a_value",
    "tests/xsh/coverage-decisions.xsh::test_nested_coverage_counted_wire_requires_reader_opt_in",
    "tests/xsh/coverage-pipeline-blocks.xsh::test_coverage_keeps_pipeline_value_block_reports_equal",
  ]
  let environment: Map[Str, Bytes] = {
    HOME: root.bytes(),
    TMPDIR: root.bytes(),
    PATH: bytes.from_text(env.get_or("PATH", "/usr/bin:/bin")?),
    XSH_PREPARED_CACHE: b"off",
  }
  let command = process.command_argv(
    tool, [tool, "test", "--force-frames", "-j", "1", "--events-jsonl", events,
      "tests/xsh/coverage-decisions.xsh::", "tests/xsh/coverage-pipeline-blocks.xsh::"],
    cwd: checkout, env_clear: true, env: environment, stdout:, stderr:, timeout: 30s,
  )
  let status = process.run(command)?
  assert status.exited_with(0), stdout.read_text()? + stderr.read_text()?
  let ledger = events.read_text()?
  assert ledger.ends_with("\n")
  let rows = [json.decode(line)? for line in ledger.trim().split("\n")]
  assert rows.len() == expected.len() * 2 + 2
  let first = rows[0].require(MixedCoverageRunHeader)?
  assert first.event == "run_started" and first.schema == 1
  let start = rows[0].require(MixedCoverageRunStart)?
  assert start.selected == expected and start.workers == 1
  var started = []
  var completed = []
  for row in rows[1..-1] {
    let header = row.require(MixedCoverageRunHeader)?
    assert header.schema == 1 and header.run_id == first.run_id
    if header.event == "case_started" {
      let item = row.require(MixedCoverageCaseStart)?
      assert item.case_id in expected and item.case_id not in started
      started += [item.case_id]
    } else {
      assert header.event == "case_finished"
      let item = row.require(MixedCoverageCaseEnd)?
      assert item.case_id in started and item.case_id not in completed and item.outcome == "passed", item.case_id
      completed += [item.case_id]
    }
  }
  assert started == expected and completed == expected
  let last = rows[-1].require(MixedCoverageRunHeader)?
  assert last.event == "run_finished" and last.schema == 1 and last.run_id == first.run_id
  let summary = rows[-1].require(MixedCoverageRunEnd)?
  assert summary.status == 0 and summary.selected == expected.len() and summary.completed == expected.len()
  assert summary.counts == {passed: expected.len(), failed: 0, skipped: 0, timed_out: 0, cancelled: 0, not_executed: 0}
}
