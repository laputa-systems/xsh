enum TestEvent: Str { RunStarted = "run_started", CaseStarted = "case_started", CaseFinished = "case_finished", RunFinished = "run_finished" }
enum Terminal: Str { Passed = "passed", Failed = "failed", Skipped = "skipped", TimedOut = "timed_out", Cancelled = "cancelled", NotExecuted = "not_executed" }

type Captured = {status: Status, stdout: Str, stderr: Str}
type Impact = {selected_ids: List[Str], omitted_ids: List[Str], missed_failures: List[Str], fallback: Str?}
type Header = {event: TestEvent}
type Started = {selected: List[Str]}
type CaseEnd = {case_id: Str, outcome: Terminal}
type Finished = {status: Int, selected: Int, completed: Int}
type Outcome = {id: Str, outcome: Terminal}

proc git(root: Path, args: List[Str]) {
  let out = fp"{root}/.work/git-out"
  let err = fp"{root}/.work/git-err"
  let command = process.command_argv("git", ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", @args], cwd: root, env: {GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null"}, stdout: out, stderr: err)
  let status = process.run(command)?
  assert status.exited_with(0), err.read_text()?
}

proc invoke(ctx: TestContext, root: Path, args: List[Str]) -> Result[Captured] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/.work/stdout"
  let err = fp"{root}/.work/stderr"
  let command = process.command_argv(tool, [tool, "test", "--jobs", "1", @args], cwd: root, stdout: out, stderr: err, timeout: 10s)
  let status = process.run(command)?
  Ok({status, stdout: out.read_text()?, stderr: err.read_text()?})
}

proc project(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/.work".mkdir()
  fp"{root}/tests".mkdir()
  fp"{root}/.gitignore".write(".work/\n")
  fp"{root}/tests/a.xsh".write("test alpha { |_| assert true }\n")
  fp"{root}/tests/b.xsh".write("test beta { |_| assert true }\n")
  git(root, ["init", "-q"])
  git(root, ["add", "."])
  git(root, ["commit", "-qm", "baseline"])
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  Ok(root)
}

proc check_events(root: Path, expected: List[Outcome], status: Int) {
  let rows = fp"{root}/.work/events".read_text()?.split("\n")
  let first = json.decode(rows[0])?
  assert first.require(Header)?.event == .RunStarted
  let started = first.require(Started)?
  assert started.selected.len() == expected.len()
  let ended: List[Outcome] = collect {
    for line in rows[1..-2] {
      let row = json.decode(line)?
      if row.require(Header)?.event == .CaseFinished {
        let case = row.require(CaseEnd)?
        yield {id: case.case_id, outcome: case.outcome}
      }
    }
  }
  assert ended.len() == expected.len()
  for case in expected { assert case.id in started.selected and case in ended }
  let last = json.decode(rows[-2])?
  assert last.require(Header)?.event == .RunFinished
  let finished = last.require(Finished)?
  assert finished.status == status and finished.selected == expected.len() and finished.completed == expected.len()
}

proc block(root: Path) {
  fs.mkfifo(fp"{root}/.work/gate", 0o600)
  fp"{root}/tests/a.xsh".write("test alpha [process, error] { |_| run sh -c \"echo ready > .work/ready; read value < .work/gate\" }\n")
}

proc previous_report(ctx: TestContext, root: Path) {
  let result = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/report"])?
  assert result.status.exited_with(0), result.stdout + result.stderr
  let report = json.read(fp"{root}/.work/report")?.require(Impact)?
  assert report.missed_failures == []
}

proc cancel_impact(ctx: TestContext, shadow: Bool) {
  let root = project(ctx)?
  previous_report(ctx, root)
  block(root)
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let extra = if shadow { ["--shadow"] } else { [] }
  let command = process.command_argv(tool, [tool, "test", "--jobs", "1", "--affected", ".work/index", "--impact-json", ".work/report", "--events-jsonl", ".work/events", @extra], cwd: root, stdout: fp"{root}/.work/out", stderr: fp"{root}/.work/err", new_session: true)
  let child = spawn command?
  defer child.cancel(signal: "KILL", kill_after: 0ms)
  wait until fp"{root}/.work/ready".exists() within 5s every 10ms
  process.kill(child.pid, signal: "TERM")
  let status = wait child?
  assert status.exited_with(130), fp"{root}/.work/err".read_text()?
  let alpha = Outcome("tests/a.xsh::alpha", Cancelled)
  let expected = if shadow { [alpha, {id: "tests/b.xsh::beta", outcome: NotExecuted}] } else { [alpha] }
  check_events(root, expected, 130)
  assert !fp"{root}/.work/report".exists()?, "cancelled run left a stale impact report"
}

test test_affected_cancellation { |ctx| cancel_impact(ctx, false) }
test test_shadow_cancellation { |ctx| cancel_impact(ctx, true) }

proc timeout_impact(ctx: TestContext, shadow: Bool) {
  let root = project(ctx)?
  block(root)
  let extra = if shadow { ["--shadow"] } else { [] }
  let result = invoke(ctx, root, ["--affected", ".work/index", "--timeout", "200ms", "--impact-json", ".work/report", "--events-jsonl", ".work/events", @extra])?
  assert result.status.exited_with(1), result.stdout + result.stderr
  let alpha = Outcome("tests/a.xsh::alpha", TimedOut)
  let expected = if shadow { [alpha, {id: "tests/b.xsh::beta", outcome: Passed}] } else { [alpha] }
  check_events(root, expected, 1)
  let impact = json.read(fp"{root}/.work/report")?.require(Impact)?
  assert impact.selected_ids == ["tests/a.xsh::alpha"] and impact.omitted_ids == ["tests/b.xsh::beta"]
  assert impact.missed_failures == []
}

test test_affected_timeout_reconciles { |ctx| timeout_impact(ctx, false) }
test test_shadow_timeout_reconciles { |ctx| timeout_impact(ctx, true) }

test test_failed_recording_cannot_reuse_old_evidence { |ctx|
  let root = project(ctx)?
  let old = fp"{root}/.work/index".read_text()?
  fp"{root}/tests/a.xsh".write("test alpha { |_| assert false }\n")
  git(root, ["add", "tests/a.xsh"])
  git(root, ["commit", "-qm", "failure"])
  let failed = invoke(ctx, root, ["--record-impact", ".work/fresh", "--events-jsonl", ".work/events"])?
  assert failed.status.exited_with(1), failed.stdout + failed.stderr
  check_events(root, [{id: "tests/a.xsh::alpha", outcome: Failed}, {id: "tests/b.xsh::beta", outcome: Passed}], 1)
  assert !fp"{root}/.work/fresh".exists()?
  let replacing = invoke(ctx, root, ["--record-impact", ".work/index"])?
  assert replacing.status.exited_with(1), replacing.stdout + replacing.stderr
  assert fp"{root}/.work/index".read_text()? == old
  let selected = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/report"])?
  assert selected.status.exited_with(1), selected.stdout + selected.stderr
  let impact = json.read(fp"{root}/.work/report")?.require(Impact)?
  assert "tests/a.xsh::alpha" in impact.selected_ids
  assert "tests/a.xsh::alpha" not in impact.omitted_ids
}

test test_new_change_during_execution_invalidates_affected_run { |ctx|
  let root = project(ctx)?
  fp"{root}/tests/a.xsh".write("test alpha { |_| p\"tests/b.xsh\".write(\"test beta { |_| assert false }\\n\") }\n")
  let result = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/report", "--events-jsonl", ".work/events"])?
  assert result.status.exited_with(2), result.stdout + result.stderr
  assert "workspace changed" in result.stderr, result.stderr
  check_events(root, [{id: "tests/a.xsh::alpha", outcome: Passed}], 2)
  assert !fp"{root}/.work/report".exists()?
}

test test_incomplete_event_ledger_cannot_leave_stale_report { |ctx|
  let root = project(ctx)?
  previous_report(ctx, root)
  let message = "x".repeat(4096)?
  fp"{root}/tests/a.xsh".write(f"test alpha {{ |_| assert false, \"{message}\" }}\n")
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let limit = r"""ulimit -f 1; trap '' XFSZ; exec "$@" """.trim()
  let result = cd (root) {
    run.capture --text --timeout=10s /bin/sh -c $limit limited $tool test --jobs 1 --affected .work/index --impact-json .work/report --events-jsonl .work/events
  }?
  assert result.status.exited_with(1), result.stdout + result.stderr
  assert "run_finished" not in fp"{root}/.work/events".read_text()?
  assert !fp"{root}/.work/report".exists()?, "incomplete event ledger left a stale impact report"
}

enum Query { Read, Recording, Recheck }

proc cancel_git_read(ctx: TestContext, query: Query) {
  let root = project(ctx)?
  if query == .Recheck {
    fp"{root}/tests/a.xsh".write("test alpha [fs, error] { |_| p\".work/recheck\".write(\"ready\") }\n")
  }
  let directory = fp"{root}/.work/bin"
  directory.mkdir()
  let stub = fp"{directory}/git"
  stub.write(r"""#!/bin/sh
if test "$WAIT_RECHECK" = 1 && ! test -f .work/recheck; then PATH=/usr/bin:/bin; exec git "$@"; fi
printf '%s\n' "$$" > .work/git-pid
exec 3<>.work/git-gate
: > .work/git-ready
read -r release <&3
exit 1
""")
  run chmod 755 $stub
  let gate = fp"{root}/.work/git-gate"
  fs.mkfifo(gate, 0o600)
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let options = if query == .Recording { ["--record-impact", ".work/fresh"] } else { ["--affected", ".work/index", "--impact-json", ".work/report"] }
  let command = process.command_argv(tool, [tool, "test", "--jobs", "1", @options], cwd: root, env: {PATH: f"{directory}:/usr/bin:/bin", WAIT_RECHECK: if query == .Recheck { "1" } else { "0" }}, stdout: fp"{root}/.work/out", stderr: fp"{root}/.work/err", new_session: true)
  let child = spawn command?
  defer child.cancel(signal: "KILL", kill_after: 0ms)
  wait until fp"{root}/.work/git-ready".exists() within 5s every 10ms
  let stub_pid = fp"{root}/.work/git-pid".read_text()?.trim() as Int
  process.kill(child.pid, signal: "TERM")
  let prompt = process.wait_timeout([child], 1s)?
  let stub_exited = process.kill(stub_pid, signal: "0") is Err(_)
  run /bin/sh -c "exec 3<>\"$1\"; printf 'release\\n' >&3" -- $gate
  let completion = if prompt == null { process.wait_timeout([child], 5s)? } else { prompt }
  wait until process.kill(stub_pid, signal: "0") is Err(_) within 5s every 10ms
  assert prompt != null, "xsht did not stop while Git kept stdout open"
  assert stub_exited, "xsht left the Git process running"
  assert completion != null
  assert completion.status.exited_with(130), fp"{root}/.work/err".read_text()?
  assert "git command failed" not in fp"{root}/.work/err".read_text()?
  assert !fp"{root}/.work/fresh".exists()?
  assert !fp"{root}/.work/report".exists()?
}

test test_cancel_during_git_read_affected { |ctx| cancel_git_read(ctx, .Read) }
test test_cancel_during_git_read_recording { |ctx| cancel_git_read(ctx, .Recording) }
test test_cancel_during_git_recheck { |ctx| cancel_git_read(ctx, .Recheck) }
