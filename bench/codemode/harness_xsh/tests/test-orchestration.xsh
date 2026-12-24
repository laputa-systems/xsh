use bench.codemode.harness_xsh.boundary
use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.evaluate
use bench.codemode.harness_xsh.luna
use bench.codemode.harness_xsh.model
use bench.codemode.harness_xsh.prompts
use bench.codemode.harness_xsh.smoke
use bench.codemode.harness_xsh.tasks
use bench.codemode.harness_xsh.trial

const TASK = "dev-file-inventory"

# Use the dev fixture's real metadata, contexts and variants, but request no API facts from the frozen toolchain.
proc prepared(port: Path, out: Path, name: prompts.ConditionName) [fs, env, error] -> Result[trial.Cell, Error] {
  let paths = config.paths(port)?
  let selected = tasks.load(fp"{paths.bench}/tasks", .Dev, [TASK])?
  var ready = trial.ready_task(selected[0])?
  ready.task.xsh_api = []
  let condition = prompts.luna_condition(name)
  let contexts = fp"{paths.bench}/contexts"
  Ok(trial.Cell(
    ...ready, condition:, sample: 0, out:, contexts:, expected_context: prompts.context_digest(contexts, condition)?,
    judge: trial.judge_for(paths),
  ))
}

# The reply script is also a hard call limit: a fourth ask or a repair after a hidden failure runs out.
proc scripted(author: trial.Author, prompt: Str, index: Int, cell: trial.Cell, directory: Path) [fs, io, process, time, error] -> Result[trial.Called, Error] {
  guard fp"{directory}/prompt-{index}.md".read_text()? == prompt else {
    fail "stored prompt differs from the author input"
  }
  let code = match author {
    trial.Replay(lines) => lines[index]
    trial.Live(_) => { fail "scripted calls cannot use the live route" }
    trial.Pilot(_) => { fail "scripted calls cannot use the pilot route" }
  }
  if index > 0 and "public diagnostic" not in prompt {
    fail "the repair prompt lost checker feedback"
  }
  let usage = model.Usage(
    input: 40, output: if code == "missing" { null } else if code == "tokens" { 9000 } else { 9 },
    cache_read: 0, cache_write: 0, reasoning: 0, total: 49, cost_estimate: null, cost_from_provider: null,
  )
  let reply = model.Reply(
    text: trial.fenced(cell.condition.arm, code), usage:, stop_reason: "stop", error: null, provider_interruption: false,
    model: config.LUNA_MODEL, provider: if code == "drift" { "other" } else { config.LUNA_PROVIDER },
    thinking_level: config.LUNA_REASONING, duration_ms: null, wall_seconds: if code == "wall" { 200.0 } else { 1.0 },
    exit: 0, content_kinds: if code == "tool" { ["toolCall"] } else { ["text"] }, events: 1,
  )
  let source: model.Source = if code == "missing" { .ProviderResponse } else { .Fixture }
  Ok(trial.Called(model.Authored(reply, source), []))
}

proc program_text(arm: Str, program: Path) [fs, error] -> Result[Str, Error] {
  let file = if arm == "xsh" { "main.xsh" } else { "main.mts" }
  Ok(fp"{program}/{file}".read_text()?.trim())
}

pure execution(exit: Int, stderr: Str) -> boundary.Execution {
  boundary.Execution(command: [], exit:, stdout: "", stderr:, seconds: 0.0, timed_out: false)
}

proc check(arm: Str, program: Path, tools: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let _ = tools
  let code = program_text(arm, program)?
  if code in ["drift", "tool", "tokens", "wall", "missing"] {
    fail "unattested program reached the checker"
  }
  Ok(if code.starts_with("repair") { execution(2, "public diagnostic") } else { execution(0, "") })
}

proc run_stub(
  judge: evaluate.Judge, arm: Str, task: evaluate.Task, program: Path, variant: Str, directory: Path, public: Bool,
) [fs, process, time, error] -> Result[evaluate.VariantRun, Error] {
  let _ = judge
  let first = variant == task.variants[0]
  guard task.id == TASK and first == public else {
    fail "wrong task or public variant"
  }
  let code = program_text(arm, program)?
  guard !directory.exists() else {
    fail "a retry reused its first work tree"
  }
  directory.mkdir()
  if public and code in ["retry", "twice"] {
    guard directory.name().ends_with(".retry") else {
      return Err(boundary.BoundaryError.ServiceDown("fixture exited early: EACCES"))
    }
    return Err(boundary.BoundaryError.Unstarted("second failure")) when code == "twice"
  }
  let reason = if variant != "tricky" { "" } else if code == "wrong-output" { "listing differs" } else if code == "wrong-effect" { "changed /work/data" } else { "" }
  let verdict: Any = {correct: reason.is_empty(), reason: reason, effects: []}
  let tree = evaluate.Tree(created: [], deleted: [], modified: [], rewritten_same_content: [])
  Ok(evaluate.VariantRun(
    variant:, setup: evaluate.SetupRecord([], {}, null, false),
    execution: execution(0, ""), completed: true, verdict:, calls: [], effects: evaluate.Effects(tree:, calls: 0),
  ))
}

proc play(cell: trial.Cell, replies: List[Str]) [fs, io, process, time, error] -> Result[luna.TrialRecord, Error] {
  let engine = evaluate.Engine(check:, repair: null, variant: run_stub)
  let record = trial.run_with(cell, .Replay(replies), replies[0] != "missing", scripted, engine)?
  let dir = trial.trial_directory(cell.out, TASK, cell.condition.name, cell.sample)
  guard let saved = trial.load(fp"{dir}/trial.json")? else {
    fail "missing trial record"
  }
  guard record.state == saved.state else {
    fail "stale trial state"
  }
  Ok(saved)
}

test retry_uses_a_fresh_tree_keeps_the_cause_and_surfaces_a_second_failure { |ctx|
  tempdir root {
    for code in ["retry", "twice"] {
      let cell = prepared(ctx.file.parent().parent(), fp"{root}/{code}", .XshLuna)?
      let record = play(cell, [code])?
      let attempt = record.attempts[0]
      let dir = trial.trial_directory(cell.out, TASK, .XshLuna, 0)
      assert fp"{dir}/attempt-0/variant-public.infra-retry.txt".read_text()? == "fixture exited early: EACCES\n"
      assert fp"{dir}/attempt-0/variant-public.retry".exists()?
      assert !fp"{dir}/attempt-0/variant-public.retry.retry".exists()?
      if code == "retry" {
        assert record.state == .Done and attempt.status == "correct"
      } else {
        assert record.state == .InfraError and attempt.status == "infra-error"
        assert attempt.detail == "public: second failure"
      }
    }
  }?
}

proc unreachable_check(arm: Str, program: Path, tools: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let _ = [arm, program.display(), tools.xsh.display()]
  fail "a refused task reached the checker"
}

test case_distinct_tasks_are_refused_where_the_scratch_directory_folds_case { |ctx|
  let paths = config.paths(ctx.file.parent().parent())?
  let judge = trial.judge_for(paths)
  let engine = evaluate.Engine(check: unreachable_check, repair: null, variant: run_stub)
  for id in ["pre-symlink-audit", "pre-rename-batch"] {
    let task = evaluate.load_task(fp"{paths.bench}/tasks/pre/{id}")?
    tempdir scratch {
      fp"{scratch}/.CASE-PROBE".write("")
      let refused = evaluate.evaluate_with(engine, judge, "xsh", task, "good", scratch)?
      assert refused.status == "infra-error" and refused.feedback == null
      assert id in refused.detail and "case-insensitive" in refused.detail, refused.detail
      assert !fp"{scratch}/program".exists()?
    }?
  }
}

test case_distinct_tasks_are_judged_where_names_keep_their_case { |ctx|
  let paths = config.paths(ctx.file.parent().parent())?
  let task = evaluate.load_task(fp"{paths.bench}/tasks/pre/pre-symlink-audit")?
  let engine = evaluate.Engine(check:, repair: null, variant: run_stub)
  tempdir scratch {
    if evaluate.folds_case(scratch)? { test.skip("the scratch directory is case-insensitive"); return }
    let judged = evaluate.evaluate_with(engine, trial.judge_for(paths), "xsh", task, "repair", scratch)?
    assert judged.status == "rejected", judged.detail
    assert !fp"{scratch}/.case-probe".exists()?
  }?
}

test hidden_output_and_effect_failures_end_both_arms_without_author_feedback { |ctx|
  tempdir root {
    for condition in prompts.luna_conditions(.XshLuna) {
      for code in ["wrong-output", "wrong-effect"] {
        let cell = prepared(ctx.file.parent().parent(), fp"{root}/{code}", condition.name)?
        let record = play(cell, [code])?
        let found = smoke.Case(
          name: code, task: cell.task, condition: condition.name, sample: 0, replies: [code],
          expected: ["wrong"], control: "no hidden feedback",
        )
        assert smoke.row(found, record).passed
        let attempt = record.attempts[0]
        assert attempt.feedback == null
        assert attempt.detail == (if code == "wrong-output" { "tricky: listing differs" } else { "tricky: changed /work/data" })
      }
    }
  }?
}

test public_repair_is_capped_at_three_programs_and_failed_cells_still_cost_tokens { |ctx|
  tempdir root {
    for condition in prompts.luna_conditions(.XshLuna) {
      let port = ctx.file.parent().parent()
      let failed = play(prepared(port, fp"{root}/failed", condition.name)?, ["repair", "repair", "repair"])?
      let repaired = play(prepared(port, fp"{root}/repaired", condition.name)?, ["repair", "good"])?
      let solved = play(prepared(port, fp"{root}/solved", condition.name)?, ["good"])?
      assert failed.state == .Done and (failed.attempts |> map .status) == ["rejected", "rejected", "rejected"]
      assert (repaired.attempts |> map .status) == ["rejected", "correct"]
      let table = luna.token_table([luna.cell_of(failed)?, luna.cell_of(solved)?], [TASK], true)
      assert luna.evaluate(.PerSolved(table), [0])? == 196.0
    }
  }?
}

test drift_foreign_content_budget_breaches_and_missing_live_tokens_never_reach_the_checker { |ctx|
  tempdir root {
    for code in ["drift", "tool", "tokens", "wall", "missing"] {
      let cell = prepared(ctx.file.parent().parent(), fp"{root}/{code}", .XshLuna)?
      let record = play(cell, [code])?
      let statuses: Map[Str] = {drift: "attestation-mismatch", tool: "author-boundary-error", tokens: "author-budget-error", wall: "author-budget-error", missing: "attestation-unavailable"}
      assert record.state == .Unscored and record.attempts.len() == 1
      let attempt = record.attempts[0]
      assert attempt.status == statuses.get(code)?
      assert attempt.code_file == null and attempt.evaluation == null and attempt.extraction == "not-graded"
    }
  }?
}

proc repair_stub(program: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let _ = toolchain
  match program_text("xsh", program)? {
    "repair" => {
      fp"{program}/main.xsh".write("fixed\n")
      Ok(execution(0, ""))
    }
    "repair in part" => {
      fp"{program}/main.xsh".write("repair\n")
      Ok(execution(2, "public diagnostic"))
    }
    "repair crash" => Ok(execution(4, "disk full"))
    "repair late" => Ok({...execution(0, ""), exit: null, timed_out: true})
    else => Ok(execution(2, "public diagnostic"))
  }
}

test a_repaired_program_is_the_one_judged_and_the_submission_is_kept { |ctx|
  tempdir root {
    let engine = evaluate.Engine(check:, repair: repair_stub, variant: run_stub)
    let cell = prepared(ctx.file.parent().parent(), root, .XshLuna)?
    let record = trial.run_with(cell, .Replay(["repair in part", "repair hopeless", "repair"]), true, scripted, engine)?
    let dir = trial.trial_directory(cell.out, TASK, .XshLuna, 0)
    assert (record.attempts |> map .status) == ["rejected", "rejected", "correct"]
    assert [attempt.code_file ?? "" for attempt in record.attempts] == ["code-0.repaired.xsh", "code-1.xsh", "code-2.repaired.xsh"]
    assert fp"{dir}/code-2.repaired.xsh".read_text()? == "fixed\n"
    assert fp"{dir}/code-2.xsh".read_text()? == "repair\n"
    assert "public diagnostic" in fp"{dir}/attempt-2/submitted-check.json".read_text()?
    assert !fp"{dir}/attempt-1/submitted-check.json".exists()?
  }?
}

test a_failed_repair_is_not_the_authors_rejection { |ctx|
  tempdir root {
    let engine = evaluate.Engine(check:, repair: repair_stub, variant: run_stub)
    for {code, detail} in [{code: "repair crash", detail: "exited 4: disk full"}, {code: "repair late", detail: "timed out: "}] {
      let cell = prepared(ctx.file.parent().parent(), fp"{root}/{code}", .XshLuna)?
      let record = trial.run_with(cell, .Replay([code]), true, scripted, engine)?
      assert record.state != .Done
      assert record.attempts[0].status == "infra-error"
      assert record.attempts[0].detail == f"xsht lint --fix {detail}"
    }
  }?
}
