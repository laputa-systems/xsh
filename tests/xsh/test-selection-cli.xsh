type Captured = {status: Status, stdout: Str, stderr: Str}

proc project(ctx: TestContext, files: Map[Str, Str]) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  for name in files.keys() {
    fp"{root}/tests/{name}".write(files[name])
  }
  Ok(root)
}

proc invoke(ctx: TestContext, root: Path, args: List[Str], timeout: Duration? = null, environment: Record = {}) -> Result[Captured] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let command = if let budget = timeout {
    process.command_argv(tool, [tool, "test", @args], cwd: root, env: environment, stdout: out, stderr: err, timeout: budget)
  } else {
    process.command_argv(tool, [tool, "test", @args], cwd: root, env: environment, stdout: out, stderr: err)
  }
  let status = process.run(command)?
  Ok({status, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_selection_lists_tests_and_invalid_files_in_sorted_order { |ctx|
  let root = project(ctx, {
    "z.xsh": "test zeta { |_| }\n",
    "a.xsh": "test alpha { |_| }\n",
    "m.xsh": "test mu { |_| }\n",
    "bad.xsh": "test broken { |ctx| let value: Int = \"wrong\" }\n",
  })?
  let output = invoke(ctx, root, ["--list"])?
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "tests/a.xsh::alpha\ntests/bad.xsh\ntests/m.xsh::mu\ntests/z.xsh::zeta\n"
  assert output.stderr.is_empty()
}

test test_selection_rejects_unmatched_exact_filters { |ctx|
  let root = project(ctx, {"present.xsh": "test present { |_| }\n"})?
  for mode in [[], ["--list"]] {
    let output = invoke(ctx, root, [@mode, "--exact", "tests/present.xsh::missing"])?
    assert output.status.exited_with(2)
    assert output.stdout.is_empty()
    assert output.stderr == "xsht: no native tests matched exact filter: tests/present.xsh::missing\n"
  }
}

test test_selection_refuses_to_run_with_an_unmatched_filter { |ctx|
  let root = project(ctx, {"present.xsh": "test present { |_| }\n"})?
  let output = invoke(ctx, root, ["present", "tests/unlisted.xsh"])?
  assert output.status.exited_with(2)
  assert output.stdout.is_empty()
  assert output.stderr == "xsht: no native tests matched filter: tests/unlisted.xsh\n"
  let listed = invoke(ctx, root, ["--list", "tests/unlisted.xsh"])?
  assert listed.status.exited_with(0), listed.stderr
  assert listed.stdout.is_empty()
}

test test_selection_reports_the_compiler_error_of_a_filtered_invalid_file { |ctx|
  let root = project(ctx, {"bad.xsh": "test broken { |ctx| let value: Int = \"wrong\" }\n"})?
  let output = invoke(ctx, root, ["broken"])?
  assert output.status.exited_with(1), output.stderr
  assert "no native tests matched" not in output.stderr, output.stderr
}

test test_selection_unions_matching_filters { |ctx|
  let root = project(ctx, {
    "a.xsh": "test alpha { |_| }\n",
    "b.xsh": "test beta { |_| assert false }\n",
    "c.xsh": "test gamma { |_| }\ntest delta { |_| }\n",
  })?
  let filters = ["tests/c.xsh", "alpha", "tests/c.xsh::gamma"]
  let listed = invoke(ctx, root, ["--list", @filters])?
  assert listed.status.exited_with(0), listed.stderr
  assert listed.stdout == "tests/a.xsh::alpha\ntests/c.xsh::delta\ntests/c.xsh::gamma\n"
  let executed = invoke(ctx, root, ["--events-jsonl", "union-events.jsonl", @filters])?
  assert executed.status.exited_with(0), executed.stderr
  let _ = reconcile_events(fp"{root}/union-events.jsonl".read_text()?, [
    {id: "tests/a.xsh::alpha", outcome: "passed"},
    {id: "tests/c.xsh::delta", outcome: "passed"},
    {id: "tests/c.xsh::gamma", outcome: "passed"},
  ], 0)?
  let exact = invoke(ctx, root, ["--list", "--exact", "tests/c.xsh::gamma", "tests/a.xsh::alpha"])?
  assert exact.status.exited_with(0), exact.stderr
  assert exact.stdout == "tests/a.xsh::alpha\ntests/c.xsh::gamma\n"
  let missing = invoke(ctx, root, ["--list", "--exact", "tests/a.xsh::alpha", "tests/b.xsh::missing"])?
  assert missing.status.exited_with(2)
  assert missing.stdout.is_empty()
  assert missing.stderr == "xsht: no native tests matched exact filter: tests/b.xsh::missing\n"
}

test test_selection_loads_only_the_explicit_file_for_listing_and_execution { |ctx|
  let root = project(ctx, {
    "chosen.xsh": "test alpha { |_| }\ntest omega { |_| }\n",
    "other.xsh": "test excluded { |_| assert false }\n",
    "invalid.xsh": "pure",
  })?
  let file = "tests/chosen.xsh"
  let ids = ["tests/chosen.xsh::alpha", "tests/chosen.xsh::omega"]
  let listed = invoke(ctx, root, ["--list-json", "--progress", file])?
  assert listed.status.exited_with(0), listed.stderr
  assert json.decode(listed.stdout)?.require(List[Str])? == ids
  assert "xsht: native test files to load: 1\n" in listed.stderr, listed.stderr
  assert "xsht: native test files to check: 1\n" in listed.stderr, listed.stderr

  let executed = invoke(ctx, root, ["--progress", "--events-jsonl", "file-events.jsonl", file])?
  assert executed.status.exited_with(0), executed.stderr
  assert executed.stderr == listed.stderr, executed.stderr
  let _ = reconcile_events(fp"{root}/file-events.jsonl".read_text()?, [{id: id, outcome: "passed"} for id in ids], 0)?
}

test test_selection_validates_same_exact_inventory_for_listing_and_execution { |ctx|
  let root = project(ctx, {
    "a.xsh": "test alpha { |_| }\ntest excluded { |_| assert false }\n",
    "b.xsh": "test beta { |_| }\n",
  })?
  let args = ["--jobs", "1", "--exact-id", "tests/b.xsh::beta", "--exact-id", "tests/a.xsh::alpha"]
  let listed = invoke(ctx, root, [@args, "--list"])?
  assert listed.status.exited_with(0), listed.stderr
  assert listed.stdout == "tests/a.xsh::alpha\ntests/b.xsh::beta\n"
  let executed = invoke(ctx, root, args)?
  assert executed.status.exited_with(0), executed.stderr
  assert "running 2 tests" in executed.stdout
  assert "tests/a.xsh::alpha" in executed.stdout and "tests/b.xsh::beta" in executed.stdout
  assert "excluded" not in executed.stdout
  for mode in [[], ["--list"]] {
    for pair in [["tests/a.xsh::alpha", "duplicate exact test ID"], ["tests/b.xsh::missing", "missing exact test ID"]] {
      let output = invoke(ctx, root, ["--exact-id", "tests/a.xsh::alpha", "--exact-id", pair[0], @mode])?
      assert output.status.exited_with(2)
      assert output.stdout.is_empty(), output.stdout
      assert pair[1] in output.stderr, output.stderr
    }
  }

  for conflict in ["alpha", "--exact"] {
    let output = invoke(ctx, root, ["--exact-id", "tests/a.xsh::alpha", conflict])?
    assert output.status.exited_with(2)
    assert "cannot combine" in output.stderr, output.stderr
  }
}

test test_selection_round_trips_newline_ids_via_json { |ctx|
  let root = project(ctx, {"with\nnewline.xsh": "test chosen { |_| }\ntest excluded { |_| assert false }\n"})?
  let listed = invoke(ctx, root, ["--list-json", "chosen"])?
  assert listed.status.exited_with(0), listed.stderr
  assert json.decode(listed.stdout)?.require(List[Str])? == ["tests/with\nnewline.xsh::chosen"]
  fp"{root}/ids.json".write(listed.stdout)
  let selected = invoke(ctx, root, ["--list-json", "--exact-ids-file", "ids.json"])?
  assert selected.status.exited_with(0), selected.stderr
  assert selected.stdout == listed.stdout
  let executed = invoke(ctx, root, ["--exact-ids-file", "ids.json", "--events-jsonl", "newline-events.jsonl"])?
  assert executed.status.exited_with(0), executed.stderr
  let _ = reconcile_events(fp"{root}/newline-events.jsonl".read_text()?, [{id: "tests/with\nnewline.xsh::chosen", outcome: "passed"}], 0)?
  for extra in [["--list"], ["--events-jsonl", "events.jsonl"]] {
    let output = invoke(ctx, root, ["--list-json", @extra])?
    assert output.status.exited_with(2)
    assert "cannot combine" in output.stderr, output.stderr
  }
}

test test_exact_inventory_keeps_colon_and_newline_paths_opaque { |ctx|
  let root = project(ctx, {
    "gate.xsh": "test excluded { |_| assert false }\n",
    "gate.xsh0.xsh": "test earlier { |_| }\n",
    "gate.xsh::with\nnewline.xsh": "test chosen { |_| }\ntest excluded { |_| assert false }\n",
    "unrelated.xsh": "pure",
  })?
  let earlier = "tests/gate.xsh0.xsh::earlier"
  let chosen = "tests/gate.xsh::with\nnewline.xsh::chosen"
  fp"{root}/ids.json".write(json.encode([chosen, earlier])?)
  let args = ["--progress", "--exact-ids-file", "ids.json"]

  let listed = invoke(ctx, root, [@args, "--list-json"])?
  assert listed.status.exited_with(0), listed.stderr
  assert json.decode(listed.stdout)?.require(List[Str])? == [earlier, chosen]
  # The shorter file is a conservative prefix match, not a selected test.
  # The invalid unrelated file must not reach the loader.
  assert "xsht: native test files to load: 3\n" in listed.stderr, listed.stderr
  assert "xsht: native test files to check: 3\n" in listed.stderr, listed.stderr

  let executed = invoke(ctx, root, [@args, "--events-jsonl", "opaque-events.jsonl"])?
  assert executed.status.exited_with(0), executed.stderr
  let _ = reconcile_events(fp"{root}/opaque-events.jsonl".read_text()?, [
    {id: earlier, outcome: "passed"},
    {id: chosen, outcome: "passed"},
  ], 0)?
}

test test_selection_refuses_duplicate_discovered_ids_before_listing_or_execution { |ctx|
  let root = project(ctx, {"good.xsh": "test good { |_| }\n"})?
  let first = b"tests/a\x80.xsh" as Path
  let second = b"tests/a\x81.xsh" as Path
  if let Err(failure) = fp"{root}/{first}".write("test chosen { |_| }\n") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let id = f"{first}::chosen"
  assert first != second and first.display() == second.display()
  let single = invoke(ctx, root, ["--list-json", "--exact-id", id])?
  assert single.status.exited_with(0), single.stderr
  assert json.decode(single.stdout)?.require(List[Str])? == [id]
  assert invoke(ctx, root, ["--exact-id", id])?.status.exited_with(0)

  fp"{root}/{second}".write("test chosen { |_| }\n")
  fp"{root}/ids.json".write(json.encode([id])?)
  let expected = f"xsht: duplicate discovered test ID: {id}\n"
  for mode in [[], ["--list"], ["--list-json"]] {
    for selector in [[], ["chosen"], ["--exact", id], ["--exact-id", id], ["--exact-ids-file", "ids.json"]] {
      let output = invoke(ctx, root, [@mode, @selector])?
      assert output.status.exited_with(2), output.stdout
      assert output.stdout.is_empty(), output.stdout
      assert output.stderr == expected, output.stderr
    }
    let missing = invoke(ctx, root, [@mode, "--exact-id", id, "--exact-id", "tests/good.xsh::missing"])?
    assert missing.status.exited_with(2), missing.stdout
    assert missing.stderr == "xsht: missing exact test ID: tests/good.xsh::missing\n", missing.stderr
    let legacy = invoke(ctx, root, [@mode, "--exact", id, "tests/good.xsh::missing"])?
    assert legacy.status.exited_with(2), legacy.stdout
    assert legacy.stderr == "xsht: no native tests matched exact filter: tests/good.xsh::missing\n", legacy.stderr
  }
  let fuzzy = invoke(ctx, root, ["chosen", "absent-selector"])?
  assert fuzzy.status.exited_with(2), fuzzy.stdout
  assert fuzzy.stderr == "xsht: no native tests matched filter: absent-selector\n", fuzzy.stderr

  fp"{root}/tests/bad.xsh".write("test bad { |_| let value: Int = \"wrong\" }\n")
  for mode in [[], ["--list"], ["--list-json"]] {
    let invalid = invoke(ctx, root, [@mode, "--exact-id", id, "--exact-id", "tests/bad.xsh::bad"])?
    assert invalid.status.exited_with(2), invalid.stdout
    assert invalid.stdout.is_empty(), invalid.stdout
    assert invalid.stderr.starts_with("xsht: invalid selected native test module tests/bad.xsh:\n"), invalid.stderr
    assert "wrong" in invalid.stderr, invalid.stderr
  }
}

type Header = {event: Str, schema: Int, run_id: Str}
type Started = {selected: List[Str], workers: Int}
type CaseStart = {case_id: Str, worker: Int, start_offset_ns: Int}
type CaseEnd = {case_id: Str, outcome: Str, duration_ns: Int}
type Outcome = {id: Str, outcome: Str}
type Counts = {passed: Int, failed: Int, skipped: Int, timed_out: Int, cancelled: Int, not_executed: Int}
type Finished = {status: Int, selected: Int, completed: Int, counts: Counts, duration_ns: Int}

test test_selection_file_matches_repeated_ids_and_events_reconcile { |ctx|
  let root = project(ctx, {"cases.xsh": "test alpha { |_| }\ntest beta { |_| }\ntest excluded { |_| assert false }\n"})?
  let alpha = "tests/cases.xsh::alpha"
  let beta = "tests/cases.xsh::beta"
  fp"{root}/ids.json".write(json.encode([beta, alpha])?)
  let repeated = invoke(ctx, root, ["--list", "--exact-id", beta, "--exact-id", alpha])?
  let file = invoke(ctx, root, ["--list", "--exact-ids-file", "ids.json"])?
  assert repeated.status.exited_with(0), repeated.stderr
  assert file.status.exited_with(0), file.stderr
  assert file.stdout == repeated.stdout and file.stdout == f"{alpha}\n{beta}\n"
  let executed = invoke(ctx, root, ["--exact-ids-file", "ids.json", "--events-jsonl", "events.jsonl"])?
  assert executed.status.exited_with(0), executed.stderr
  let _ = reconcile_events(fp"{root}/events.jsonl".read_text()?, [{id: alpha, outcome: "passed"}, {id: beta, outcome: "passed"}], 0)?
}

proc reconcile_events(ledger: Str, expected: List[Outcome], status: Int) -> Result[Record] {
  assert ledger.ends_with("\n")
  let rows = ledger.split("\n")
  assert rows.len() >= 3
  let selected = [case.id for case in expected]
  let first = json.decode(rows[0])?
  let run_header = first.require(Header)?
  let started = first.require(Started)?
  assert run_header.event == "run_started"
  assert started.workers > 0
  assert started.selected.len() == selected.len()
  for id in selected { assert id in started.selected }
  var active = []
  var done = []
  for line in rows[1..-2] {
    let row = json.decode(line)?
    let header = row.require(Header)?
    assert header.schema == 1 and header.run_id == run_header.run_id
    if header.event == "case_started" {
      let case = row.require(CaseStart)?
      assert case.case_id in started.selected and case.case_id not in active and case.case_id not in done
      assert case.worker >= 0 and case.worker < started.workers and case.start_offset_ns >= 0
      active += [case.case_id]
    } else {
      assert header.event == "case_finished"
      assert "reason" in row.require(Record)?
      let case = row.require(CaseEnd)?
      assert case.case_id in selected and case.case_id not in done and case.duration_ns >= 0
      if case.outcome == "not_executed" {
        assert case.case_id not in active
      } else {
        assert case.case_id in active
        active = [id for id in active if id != case.case_id]
      }
      assert {id: case.case_id, outcome: case.outcome} in expected
      done += [case.case_id]
    }
  }

  let last = json.decode(rows[-2])?
  let header = last.require(Header)?
  let end = last.require(Finished)?
  assert run_header.schema == 1 and header.event == "run_finished" and header.schema == 1 and header.run_id == run_header.run_id
  assert active.is_empty() and done.len() == selected.len()
  for id in selected { assert id in done }
  assert end.status == status and end.selected == selected.len() and end.completed == selected.len() and end.duration_ns >= 0
  assert end.counts == {
    passed: [case for case in expected if case.outcome == "passed"].len(),
    failed: [case for case in expected if case.outcome == "failed"].len(),
    skipped: [case for case in expected if case.outcome == "skipped"].len(),
    timed_out: [case for case in expected if case.outcome == "timed_out"].len(),
    cancelled: [case for case in expected if case.outcome == "cancelled"].len(),
    not_executed: [case for case in expected if case.outcome == "not_executed"].len(),
  }
  Ok(last.require(Record)?)
}

test test_exact_set_events_preserve_portable_outcomes_and_refusals { |ctx|
  let root = project(ctx, {"cases.xsh": """
test pass { |_| }
test skip { |_| test.skip("capability unavailable") }
test fail { |_| assert false }
test unstarted { |_| assert false }
"""})?
  let passed = {id: "tests/cases.xsh::pass", outcome: "passed"}
  let skipped = {id: "tests/cases.xsh::skip", outcome: "skipped"}
  let failed = {id: "tests/cases.xsh::fail", outcome: "failed"}
  let unstarted = {id: "tests/cases.xsh::unstarted", outcome: "not_executed"}
  for scenario in [
    {name: "pass", status: 0, extra: [], expected: [passed]},
    {name: "skip", status: 2, extra: [], expected: [passed, skipped]},
    {name: "fail-fast", status: 1, extra: ["--fail-fast"], expected: [failed, unstarted]},
  ] {
    let events = f"{scenario.name}.jsonl"
    let ids = [arg for case in scenario.expected for arg in ["--exact-id", case.id]]
    let output = invoke(ctx, root, ["--jobs", "2", "--events-jsonl", events, @scenario.extra, @ids])?
    assert output.status.exited_with(scenario.status), output.stdout + output.stderr
    let _ = reconcile_events(fp"{root}/{events}".read_text()?, scenario.expected, scenario.status)?
  }

  let legacy = invoke(ctx, root, ["--exact", skipped.id])?
  assert legacy.status.exited_with(0), legacy.stderr
  fp"{root}/existing.jsonl".write("retained result")
  let existing = invoke(ctx, root, ["--exact-id", passed.id, "--events-jsonl", "existing.jsonl"])?
  assert existing.status.exited_with(2), existing.stderr
  assert existing.stdout.is_empty()
  assert fp"{root}/existing.jsonl".read_text()? == "retained result"
  let listed = invoke(ctx, root, ["--list", "--events-jsonl", "list.jsonl"])?
  assert listed.status.exited_with(2), listed.stderr
  assert !fp"{root}/list.jsonl".exists()?
}

type FailureReason = {kind: Str}
type CoverageFailure = {reason: FailureReason}

test test_exact_set_events_reconcile_timeout_and_pass { |ctx|
  let root = project(ctx, {
    "cases.xsh": "test pass { |_| }\ntest timeout { |_| var n = 0; while true { n += 1 } }\n",
  })?
  let passed = "tests/cases.xsh::pass"
  let timed = "tests/cases.xsh::timeout"
  let output = invoke(ctx, root, ["--jobs", "2", "--events-jsonl", "timeout.jsonl", "--timeout", "100ms", "--exact-id", passed, "--exact-id", timed], timeout: 10s)?
  assert output.status.exited_with(1), output.stdout + output.stderr
  let _ = reconcile_events(fp"{root}/timeout.jsonl".read_text()?, [
    {id: passed, outcome: "passed"},
    {id: timed, outcome: "timed_out"},
  ], 1)?
}

type FailureDetail = {kind: Str, detail: Str}
type CleanupCoverageFailure = {reason: FailureDetail}

test test_event_summary_does_not_pass_when_native_directory_cleanup_fails { |ctx|
  # Only the nested runner's scratch directory is altered. Its fixture replaces
  # the current case's temporary directory with an empty regular file.
  let root = project(ctx, {"cleanup.xsh": r"""test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()} }
test unstarted { |_| }
"""})?
  let temp = fp"{root}/runner-temp"
  temp.mkdir()
  let environment = {TMPDIR: temp.display()}
  let id = "tests/cleanup.xsh::interferes"
  let unstarted = "tests/cleanup.xsh::unstarted"
  let cleanup = invoke(ctx, root, ["--jobs", "1", "--events-jsonl", "cleanup.jsonl", "--exact-id", id, "--exact-id", unstarted], timeout: 10s, environment:)?
  assert cleanup.status.exited_with(2), cleanup.stdout + cleanup.stderr
  let cleanup_end = reconcile_events(fp"{root}/cleanup.jsonl".read_text()?, [
    {id, outcome: "passed"},
    {id: unstarted, outcome: "not_executed"},
  ], 2)?
  assert cleanup_end.require(CoverageFailure)?.reason.kind == "cleanup_failure"

  let source = fp"{root}/tests/cleanup.xsh"
  source.write(r"""test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()}; assert false }
""")
  let failed = invoke(ctx, root, ["--jobs", "1", "--events-jsonl", "failed-cleanup.jsonl", "--exact-id", id], timeout: 10s, environment:)?
  assert failed.status.exited_with(1), failed.stdout + failed.stderr
  let failed_end = reconcile_events(fp"{root}/failed-cleanup.jsonl".read_text()?, [{id, outcome: "failed"}], 1)?
  assert failed_end.require(CoverageFailure)?.reason.kind == "cleanup_failure"

  source.write(r"""test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()} }
""")
  fp"{root}/coverage-directory".mkdir()
  let coverage = invoke(ctx, root, ["--jobs", "1", "--events-jsonl", "coverage-cleanup.jsonl", "--exact-id", id, "--cov-json", "coverage-directory"], timeout: 10s, environment:)?
  assert coverage.status.exited_with(1), coverage.stdout + coverage.stderr
  let coverage_end = reconcile_events(fp"{root}/coverage-cleanup.jsonl".read_text()?, [{id, outcome: "passed"}], 1)?
  let reason = coverage_end.require(CleanupCoverageFailure)?.reason
  assert reason.kind == "coverage_failure"
  assert "cleanup" in reason.detail, reason.detail
}

test test_event_write_failure_preserves_failed_case_status { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the event write limit fixture is qualified on Linux")
    return
  }
  let message = "x".repeat(4096)?
  let root = project(ctx, {"failed.xsh": f"test fails {{ assert false, \"{message}\" }}\n"})?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let limit = r"""ulimit -f 1; trap '' XFSZ; exec "$@" """.trim()
  # Keep stdout and stderr as pipes; the child's limit applies to regular
  # files, so redirecting either stream to a file would change the witness.
  let output = cd (root) {
    run.capture --text --timeout=10s /bin/sh -c $limit limited $xsht test --exact-id "tests/failed.xsh::fails" --events-jsonl "limited-events.jsonl"
  }?
  assert output.status.exited_with(1), output.stdout + output.stderr
  assert "FAILED" in output.stdout, output.stdout
  assert "cannot write test events" in output.stderr, output.stderr
  assert "run_finished" not in fp"{root}/limited-events.jsonl".read_text()?
}

test test_coverage_output_refusal_preserves_the_passing_case { |ctx|
  let root = project(ctx, {"pass.xsh": "test pass { |_| }\n"})?
  fp"{root}/coverage-directory".mkdir()
  let id = "tests/pass.xsh::pass"
  for extra in [[], ["--events-jsonl", "coverage-events.jsonl"]] {
    let output = invoke(ctx, root, ["--exact-id", id, "--cov-json", "coverage-directory", @extra])?
    assert output.status.exited_with(1), output.stdout + output.stderr
    assert "coverage-json ... FAILED" in output.stdout, output.stdout
    if !extra.is_empty() {
      let end = reconcile_events(fp"{root}/coverage-events.jsonl".read_text()?, [{id, outcome: "passed"}], 1)?
      assert end.require(CoverageFailure)?.reason.kind == "coverage_failure"
    }
  }
}

test test_selection_rejects_invalid_exact_id_files_and_conflicting_options { |ctx|
  let root = project(ctx, {})?
  let ids = fp"{root}/ids.json"
  for case in [
    ["[", "invalid exact IDs JSON"],
    ["{}", "nonempty JSON array of strings"],
    ["[]", "nonempty JSON array of strings"],
    ["[1]", "nonempty JSON array of strings"],
    ["[\"\"]", "exact test ID must not be empty"],
    ["[\"a\",\"a\"]", "duplicate exact test ID"],
    ["[\"tests/missing.xsh::case\"]", "missing exact test ID"],
  ] {
    ids.write(case[0])
    let output = invoke(ctx, root, ["--exact-ids-file", "ids.json"])?
    assert output.status.exited_with(2), case[0]
    assert case[1] in output.stderr, output.stderr
  }

  ids.write("[\"a\"]")
  for extra in [["filter"], ["--exact"], ["--exact-id", "a"]] {
    let output = invoke(ctx, root, ["--exact-ids-file", "ids.json", @extra])?
    assert output.status.exited_with(2)
    assert "cannot combine" in output.stderr, output.stderr
  }

  let unreadable = invoke(ctx, root, ["--exact-ids-file", "missing.json"])?
  assert unreadable.status.exited_with(2)
  assert "cannot read exact IDs file" in unreadable.stderr, unreadable.stderr
}

test test_exact_ids_file_rejects_nonregular_and_oversized_files { |ctx|
  let root = project(ctx, {})?
  fs.mkfifo(fp"{root}/ids.fifo", 0o600)
  for name in ["ids.fifo", "."] {
    let output = invoke(ctx, root, ["--exact-ids-file", name], timeout: 5s)?
    assert output.status.exited_with(2), output.stderr
    assert output.stdout.is_empty(), output.stdout
    assert "must be a regular file" in output.stderr, output.stderr
  }

  let oversized = fp"{root}/oversized.json"
  oversized.write("")
  oversized.truncate(16MiB + 1)
  let refused = invoke(ctx, root, ["--exact-ids-file", "oversized.json"], timeout: 5s)?
  assert refused.status.exited_with(2), refused.stderr
  assert refused.stdout.is_empty(), refused.stdout
  assert "exceeds 16 MiB" in refused.stderr, refused.stderr
}

test test_exact_ids_file_accepts_selection_larger_than_argument_limit { |ctx|
  let names = [f"selected_case_number_{index + 10000}" for index in range(4000)]
  let source = [f"test {name} {{ |_| }}\n" for name in names].join("")
  let root = project(ctx, {"cases.xsh": source})?
  let ids = [f"tests/cases.xsh::{name}" for name in names]
  let json = json.encode(ids)?
  assert json.byte_len() > 131072
  fp"{root}/ids.json".write(json)

  let listed = invoke(ctx, root, ["--list", "--exact-ids-file", "ids.json"])?
  assert listed.status.exited_with(0), listed.stderr
  assert listed.stderr.is_empty(), listed.stderr
  assert listed.stdout == ids.join("\n") + "\n"
}

test test_selection_preserves_selected_module_diagnostics { |ctx|
  let root = project(ctx, {
    "good.xsh": "test good { |_| }\n",
    "malformed.xsh": "pure",
    "bad.xsh": "test bad { |_| let value: Int = \"wrong\"; assert value == 1 }",
  })?
  for mode in [[], ["--list"]] {
    for case in [["tests/bad.xsh::bad", "wrong"], ["tests/malformed.xsh::requested", "pure"]] {
      let output = invoke(ctx, root, ["--exact-id", case[0], @mode])?
      assert output.status.exited_with(2)
      assert case[1] in output.stderr and "missing exact test ID" not in output.stderr, output.stderr
    }

    let good = invoke(ctx, root, ["--exact-id", "tests/good.xsh::good", @mode])?
    assert good.status.exited_with(0), good.stderr
    let missing = invoke(ctx, root, ["--exact-id", "tests/good.xsh::missing", @mode])?
    assert missing.status.exited_with(2)
    assert "missing exact test ID" in missing.stderr, missing.stderr
  }
}

test test_selection_exact_requires_filter_for_listing_and_execution { |ctx|
  let root = project(ctx, {})?
  let empty = invoke(ctx, root, ["--exact"])?
  assert empty.status.exited_with(2) and empty.stdout.is_empty()
  assert empty.stderr == "xsht: `--exact` requires FILTER\n"
  fp"{root}/tests/present.xsh".write("test present { |_| }\n")
  let populated = invoke(ctx, root, ["--list", "--exact"])?
  assert populated.status.exited_with(2) and populated.stdout.is_empty()
  assert populated.stderr == "xsht: `--exact` requires FILTER\n"
}

test test_discovery_progress_is_opt_in_and_separate_from_list_json { |ctx|
  let root = project(ctx, {"progress.xsh": "test pass { |_| }\n"})?
  let quiet = invoke(ctx, root, ["--list-json"])?
  let shown = invoke(ctx, root, ["--list-json", "--progress"])?
  assert quiet.status.exited_with(0), quiet.stderr
  assert shown.status.exited_with(0), shown.stderr
  assert quiet.stdout == "[\"tests/progress.xsh::pass\"]\n"
  assert shown.stdout == quiet.stdout
  assert quiet.stderr.is_empty()
  assert shown.stderr == "xsht: finding native test files\nxsht: native test files to load: 1\nxsht: native test files to check: 1\nxsht: checked 1/1 native test files\n"

  let ran = invoke(ctx, root, ["--progress", "--events-jsonl", "run.jsonl"])?
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stdout.starts_with("running 1 tests\n"), ran.stdout
  assert ran.stderr == shown.stderr
  let _ = reconcile_events(fp"{root}/run.jsonl".read_text()?, [{id: "tests/progress.xsh::pass", outcome: "passed"}], 0)?
}

test test_runner_admits_another_file_while_one_file_is_at_its_active_limit { |ctx|
  let names = ["01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12"]
  let hot = [f"""test hot_{name} [fs, time, error] {{
  p"markers/hot-{name}".write("")?
  wait until p"markers/release".exists()? within 5s every 10ms
}}
""" for name in names].join("")
  let cold = r"""test cold_file_progresses_while_hot_file_runs [fs, time, error] {
  wait until p"markers/hot-08".exists()? within 5s every 10ms
  let ninth = try {
    wait until p"markers/hot-09".exists()? within 2s every 10ms
  }
  p"markers/release".write("")?
  assert ninth is Err(_), "the hot file must not exceed its active limit"
}
"""
  let root = project(ctx, {"same::a-hot.xsh": hot, "same::z-cold.xsh": cold})?
  fp"{root}/markers".mkdir()
  let output = invoke(ctx, root, ["--jobs", "16", "--timeout", "10s"], timeout: 15s)?
  assert output.status.exited_with(0), output.stdout + output.stderr
  assert output.stderr.is_empty(), output.stderr
  assert "13 passed; 0 failed; 0 skipped" in output.stdout, output.stdout
  assert fp"{root}/markers/hot-12".exists()?
}
