enum SelectionMode: Str { Affected = "affected", Shadow = "shadow" }
enum TestEvent: Str { RunStarted = "run_started", CaseStarted = "case_started", CaseFinished = "case_finished", RunFinished = "run_finished" }
enum Terminal: Str { Passed = "passed", Failed = "failed", Skipped = "skipped", TimedOut = "timed_out", Cancelled = "cancelled", NotExecuted = "not_executed" }

type Captured = {status: Status, stdout: Str, stderr: Str}
type Phases = {discovery_us: Int, load_us: Int, check_prepare_us: Int, check_worker_us: Int, prepare_worker_us: Int, execution_us: Int, elapsed_us: Int}
type Impact = {schema: Int, mode: SelectionMode, selected_ids: List[Str], omitted_ids: List[Str], missed_failures: List[Str], fallback: Str?, selected_us: Int, total_us: Int, selection_us: Int, recheck_us: Int, phases: Phases}
type Event = {event: TestEvent}
type RunInventory = {selected: List[Str]}
type FinishedCase = {case_id: Str, outcome: Terminal}
type Outcome = {id: Str, outcome: Terminal}

proc invoke(ctx: TestContext, root: Path, args: List[Str]) -> Result[Captured] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/.work/stdout"
  let err = fp"{root}/.work/stderr"
  let command = process.command_argv(tool, [tool, "test", @args], cwd: root, stdout: out, stderr: err)
  let status = process.run(command)?
  Ok({status, stdout: out.read_text()?, stderr: err.read_text()?})
}

proc git(root: Path, args: List[Str]) -> Result[Str] {
  let out = fp"{root}/.work/git-out"
  let err = fp"{root}/.work/git-err"
  let command = process.command_argv("git", ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", @args], cwd: root, env: {GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null"}, stdout: out, stderr: err)
  let status = process.run(command)?
  assert status.exited_with(0), err.read_text()?
  out.read_text()
}

proc project(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/.work".mkdir()
  fp"{root}/tests".mkdir()
  fp"{root}/.gitignore".write(".work/\n")
  fp"{root}/tests/leaf.xsh".write("##! Leaf.\n## Value.\nexport pure value() -> Int { 1 }\n")
  fp"{root}/tests/middle.xsh".write("##! Middle.\nuse leaf\n## Value.\nexport pure value() -> Int { leaf.value() }\n")
  fp"{root}/tests/a.xsh".write("use middle\ntest alpha { |_| assert middle.value() == 1 }\n")
  fp"{root}/tests/b.xsh".write("test beta { |_| assert true }\n")
  fp"{root}/fixture.txt".write("original\n")
  let _ = git(root, ["init", "-q"])?
  let _ = git(root, ["commit", "--allow-empty", "-qm", "previous"])?
  let _ = git(root, ["add", "."])?
  let _ = git(root, ["commit", "-qm", "baseline"])?
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  Ok(root)
}

proc impact(root: Path) -> Result[Impact] {
  let result = json.read(fp"{root}/.work/impact.json")?.require(Impact)?
  assert result.schema == 1 and result.selected_us >= 0 and result.total_us >= 0 and result.selection_us >= 0
  assert result.selected_us <= result.total_us
  assert result.recheck_us >= 0 and result.recheck_us <= result.selection_us
  let p = result.phases
  assert p.discovery_us >= 0 and p.load_us > 0 and p.check_prepare_us > 0
  assert p.check_worker_us > 0 and p.prepare_worker_us > 0 and p.execution_us > 0
  assert p.elapsed_us >= p.discovery_us + p.load_us + p.check_prepare_us + result.selection_us + p.execution_us
  Ok(result)
}

proc events(root: Path, expected: List[Outcome]) {
  let rows = fp"{root}/.work/events.jsonl".read_text()?.split("\n")
  let first = json.decode(rows[0])?
  assert first.require(Event)?.event == .RunStarted
  let started = first.require(RunInventory)?
  assert started.selected.len() == expected.len()
  let finished: List[Outcome] = collect {
    for line in rows[1..-1] {
      let row = json.decode(line)?
      if row.require(Event)?.event == .CaseFinished {
        let case = row.require(FinishedCase)?
        yield {id: case.case_id, outcome: case.outcome}
      }
    }
  }
  assert finished.len() == expected.len()
  for case in expected {
    assert case.id in started.selected and case in finished
  }
  fp"{root}/.work/events.jsonl".remove()
}

test test_impact_transitive_selection_and_shadow_execute_real_cases { |ctx|
  let root = project(ctx)?
  fp"{root}/tests/leaf.xsh".write("##! Leaf.\n## Value.\nexport pure value() -> Int { 2 }\n")
  let args = ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl", "--explain"]
  let selected = invoke(ctx, root, args)?
  assert selected.status.exited_with(1), selected.stdout + selected.stderr
  let result = impact(root)?
  assert result.mode == .Affected and result.fallback == null
  assert result.selected_ids == ["tests/a.xsh::alpha"]
  assert result.omitted_ids == ["tests/b.xsh::beta"]
  assert "xsht: select tests/a.xsh::alpha: source tests/leaf.xsh" in selected.stderr
  assert "xsht: omit tests/b.xsh::beta: unchanged" in selected.stderr
  events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}])

  let shadow = invoke(ctx, root, [@args, "--shadow"])?
  assert shadow.status.exited_with(1), shadow.stdout + shadow.stderr
  let compared = impact(root)?
  assert compared.mode == .Shadow and compared.fallback == null
  assert compared.selected_ids == ["tests/a.xsh::alpha"] and compared.omitted_ids == ["tests/b.xsh::beta"]
  assert compared.missed_failures == []
  events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}])
}

test test_impact_existing_test_change_is_selected { |ctx|
  let root = project(ctx)?
  fp"{root}/tests/b.xsh".write("test beta { |_| assert false }\n")
  let output = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl"])?
  assert output.status.exited_with(1), output.stdout + output.stderr
  let result = impact(root)?
  assert result.fallback == null
  assert result.selected_ids == ["tests/b.xsh::beta"] and result.omitted_ids == ["tests/a.xsh::alpha"]
  events(root, [{id: "tests/b.xsh::beta", outcome: Failed}])
}

test test_impact_detects_same_size_edit_with_restored_mtime { |ctx|
  let root = project(ctx)?
  let file = fp"{root}/tests/a.xsh"
  file.write("test alpha { |_| assert true  }\n")
  let _ = git(root, ["add", "tests/a.xsh"])?
  let _ = git(root, ["commit", "-qm", "mtime baseline"])?
  let _ = git(root, ["config", "core.trustctime", "false"])?
  let _ = git(root, ["config", "core.checkstat", "minimal"])?
  run sleep 1
  let _ = git(root, ["update-index", "--refresh"])?
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  let reference = fp"{root}/.work/reference"
  run cp -p $file $reference
  file.write("test alpha { |_| assert false }\n")
  run touch -r $reference $file
  assert git(root, ["status", "--porcelain"])? == ""
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let flags = ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl"]
  let selected = invoke(ctx, root, flags)?
  assert selected.status.exited_with(1), selected.stdout + selected.stderr
  let result = impact(root)?
  assert result.fallback == null and result.selected_ids == ["tests/a.xsh::alpha", "tests/b.xsh::beta"]
  events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}])
  let shadow = invoke(ctx, root, [@flags, "--shadow"])?
  assert shadow.status.exited_with(1), shadow.stdout + shadow.stderr
  assert impact(root)?.missed_failures == []
  events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}])
}

test test_impact_moved_checkout_runs_full_suite { |ctx|
  let root = project(ctx)?
  let expected = json.encode(root.display())?
  let source = "test alpha [fs, error] { |_| assert fs.cwd()?.display() == " + expected + "; assert p\"fixture.txt\".read_text()? == \"original\\n\" }\n"
  fp"{root}/tests/a.xsh".write(source)
  let _ = git(root, ["commit", "-am", "cwd test"])?
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  let moved = fp"{root}-moved"
  root.rename(to: moved)
  defer { moved.rename(to: root) }
  fp"{moved}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let flags = ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl"]
  let selected = invoke(ctx, moved, flags)?
  assert selected.status.exited_with(1), selected.stdout + selected.stderr
  let result = impact(moved)?
  assert result.fallback == "runner or project changed"
  assert result.selected_ids == ["tests/a.xsh::alpha", "tests/b.xsh::beta"] and result.omitted_ids == []
  events(moved, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}])
  let shadow = invoke(ctx, moved, [@flags, "--shadow"])?
  assert shadow.status.exited_with(1), shadow.stdout + shadow.stderr
  let compared = impact(moved)?
  assert compared.fallback == "runner or project changed" and compared.missed_failures == [] and compared.omitted_ids == []
  events(moved, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}])
}

test test_impact_fixture_reads_and_negative_lookups_are_selected { |ctx|
  for negative in [false, true] {
    let root = project(ctx)?
    let source = if negative {
      "test alpha [fs, error] { |_| assert !(p\"absent.txt\".exists()?) }\n"
    } else {
      "test alpha [fs, error] { |_| assert p\"fixture.txt\".read_text()? == \"original\\n\" }\n"
    }
    fp"{root}/tests/a.xsh".write(source)
    let _ = git(root, ["add", "tests/a.xsh"])?
    let _ = git(root, ["commit", "-qm", "fixture test"])?
    let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
    assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
    if negative {
      fp"{root}/absent.txt".write("new\n")
    } else {
      fp"{root}/fixture.txt".write("changed\n")
    }
    let output = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl"])?
    assert output.status.exited_with(1), output.stdout + output.stderr
    let result = impact(root)?
    assert result.fallback == null
    assert result.selected_ids == ["tests/a.xsh::alpha"] and result.omitted_ids == ["tests/b.xsh::beta"]
    events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}])
  }
}

test test_impact_negative_lookup_rechecks_ignored_files { |ctx|
  let root = project(ctx)?
  fp"{root}/tests/a.xsh".write("test alpha [fs, error] { |_| assert !(p\"absent.txt\".exists()?) }\n")
  let _ = git(root, ["commit", "-am", "negative lookup"])?
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert recorded.status.exited_with(0), recorded.stderr
  fp"{root}/.git/info/exclude".write("absent.txt\n")
  fp"{root}/absent.txt".write("now present")
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let output = invoke(ctx, root, ["--affected", ".work/index", "--shadow", "--impact-json", ".work/impact.json"])?
  assert output.status.exited_with(1), output.stderr
  let result = impact(root)?
  assert result.omitted_ids == [] and result.missed_failures == []
}

test test_impact_whole_file_scope_is_part_of_the_index { |ctx|
  let root = project(ctx)?
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index", "tests/a.xsh", "tests/b.xsh"])?
  assert recorded.status.exited_with(0), recorded.stderr
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let flags = ["--affected", ".work/index", "--shadow", "--impact-json", ".work/impact.json"]
  let scoped = invoke(ctx, root, [@flags, "tests/a.xsh", "tests/b.xsh"])?
  assert scoped.status.exited_with(0), scoped.stderr
  assert impact(root)?.omitted_ids == ["tests/a.xsh::alpha"]
  let other = invoke(ctx, root, flags)?
  assert other.status.exited_with(0), other.stderr
  let report = impact(root)?
  assert report.omitted_ids == [] and report.fallback != null
}

test test_impact_unsafe_or_empty_selection_runs_full_suite { |ctx|
  let root = project(ctx)?
  let scenarios = ["empty", "fixture", "config", "untracked", "wrong-base", "malformed"]
  for scenario in scenarios {
    if scenario == "fixture" { fp"{root}/fixture.txt".write("changed\n") }
    if scenario == "config" { fp"{root}/.gitignore".write(".work/\nunknown\n") }
    if scenario == "untracked" { fp"{root}/unknown.txt".write("new\n") }
    if scenario == "malformed" { fp"{root}/.work/index".write("not an index\n") }
    let base = if scenario == "wrong-base" { ["--affected-since", "HEAD~1"] } else { [] }
    let output = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl", @base])?
    assert output.status.exited_with(0), output.stdout + output.stderr
    let result = impact(root)?
    assert result.fallback != null, scenario
    assert result.selected_ids == ["tests/a.xsh::alpha", "tests/b.xsh::beta"] and result.omitted_ids == [], scenario
    events(root, [{id: "tests/a.xsh::alpha", outcome: Passed}, {id: "tests/b.xsh::beta", outcome: Passed}])
    if scenario == "fixture" { fp"{root}/fixture.txt".write("original\n") }
    if scenario == "config" { fp"{root}/.gitignore".write(".work/\n") }
    if scenario == "untracked" { fp"{root}/unknown.txt".remove() }
  }
}

test test_impact_rejects_incompatible_options { |ctx|
  let root = project(ctx)?
  let combinations = [
    ["--record-impact", ".work/index", "--affected", ".work/index"],
    ["--record-impact", ".work/future", "--events-jsonl", ".work/../.work/future"],
    ["--affected-since", "HEAD"], ["--shadow"], ["--explain"], ["--impact-json", ".work/result"],
    ["--affected", ".work/index", "alpha"], ["--affected", ".work/index", "--exact", "alpha"],
    ["--affected", ".work/index", "--exact-id", "tests/a.xsh::alpha"],
    ["--affected", ".work/index", "--list"], ["--affected", ".work/index", "--list-json"],
    ["--affected", ".work/index", "--fail-fast"],
    ["--record-impact", ".work/index", "alpha"], ["--record-impact", ".work/index", "--isolate-files"],
  ]
  for options in combinations {
    let output = invoke(ctx, root, options)?
    assert output.status.exited_with(2), output.stdout + output.stderr
  }
}
