use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.feedback_replay
use bench.codemode.harness_xsh.luna_queue
use bench.codemode.harness_xsh.model
use bench.codemode.harness_xsh.plan
use bench.codemode.harness_xsh.prompts
use bench.codemode.harness_xsh.tasks
use bench.codemode.harness_xsh.trial

const TASK = "dev-file-inventory"
const EMPTY = r"""{"type":"message_end","message":{"role":"assistant","content":[],"usage":{"input":5,"output":1},"stopReason":"stop","model":"gpt-6-luna","thinkingLevel":"medium","provider":"openai"}}"""

# An absolute, local pi double. Empty text on the registered route gives a scored no-answer without a checker;
# a different provider gives an unscored cell. Only the fourth call can recover.
proc caller(root: Path, recover: Bool) [fs, error] -> Result[model.Caller, Error] {
  let pi = fp"{root}/pi"
  let drift = EMPTY.replace("openai", with: "other")
  let fourth = if recover { EMPTY } else { drift }
  pi.write(
    r"""#!/bin/sh
cat >/dev/null
n=0
if test -f "$0.calls"; then read -r n < "$0.calls"; fi
n=$((n + 1))
printf '%s\n' "$n" > "$0.calls"
if test "$n" = 4; then printf '%s\n' '@FOURTH@'; else printf '%s\n' '@DRIFT@'; fi
""".replace("@FOURTH@", with: fourth).replace("@DRIFT@", with: drift),
    mode: 0o755,
  )
  Ok(.Pi(model.PiCaller(pi:, agent_dir: root, key: "fixture")))
}

proc run_for(port: Path, out: Path, recover: Bool) [env, fs, error] -> Result[luna_queue.Run, Error] {
  let paths = config.paths(port)?
  let selected = tasks.load(fp"{paths.bench}/tasks", .Dev, [TASK])?
  let ready = trial.ready_task(selected[0])?
  let digest = prompts.context_digest(fp"{paths.bench}/contexts", prompts.luna_condition(.Ts))?
  let pin = luna_queue.Pin(file: "typescript-sx.md", sha256: digest ?? "")
  let author = trial.LiveAuthor(caller(out, recover)?, model.new_backoff(fp"{out}/backoff.json", 0)?)
  Ok(luna_queue.Run(
    out:, paths:, contexts: {ts: pin}, ready: {[TASK]: ready}, judge: trial.judge_for(paths),
    author:, rerun_unscored: true, state: fp"{out}/state.json",
  ))
}

type Event = {event: Str, cell: Str}

test unscored_cells_rerun_once_and_a_spent_rerun_is_skipped_on_resume { |ctx|
  tempdir root {
    let live = run_for(ctx.file.parent().parent(), root, true)?
    let schedule = plan.schedule([TASK], [.Ts], 4, 7)?
    let pending = luna_queue.pending_cells(root, schedule, [], 2, false, true)?
    assert pending.len() == 2
    assert luna_queue.run_pending(live, pending, 1)? == 0
    assert fp"{root}/pi.calls".read_text()? == "4\n"
    let events = fp"{root}/events.jsonl".read_lines()?
    assert events.len() == 1
    let exclusion = json.decode(events[0])?.require(Event)?
    assert exclusion.event == "luna-exclude" and exclusion.cell == pending[0].cell
    let resumed = luna_queue.pending_cells(root, schedule, [], 1, false, true)?
    assert (resumed |> map .cell) == [schedule[2].cell]
  }?
}

test three_consecutive_exclusions_stop_the_next_cell_before_another_author_call { |ctx|
  tempdir root {
    let live = run_for(ctx.file.parent().parent(), root, false)?
    let schedule = plan.schedule([TASK], [.Ts], 4, 7)?
    assert luna_queue.run_pending(live, schedule, 1)? == 3
    assert fp"{root}/pi.calls".read_text()? == "6\n"
    let lines = fp"{root}/events.jsonl".read_lines()?
    let events = [json.decode(line)?.require(Event)? for line in lines]
    assert (events |> map .event) == ["luna-exclude", "luna-exclude", "luna-exclude", "luna-stop"]
    assert events[-1].cell == schedule[2].cell and json.get(json.decode(lines[-1])?, ["state"], null).require(Str)? == "excluded-in-a-row"
    let resumed = luna_queue.pending_cells(root, schedule, [], null, false, true)?
    assert (resumed |> map .cell) == [schedule[3].cell]
  }?
}

type ReplayRow = {case: Str, variant: Str, status: Str, attestation: Str, codes: List[Str]}

test feedback_replay_records_a_repair_prompt_but_does_not_grade_a_drifted_reply { |ctx|
  tempdir root {
    let paths = config.paths(ctx.file.parent().parent())?
    let out = fp"{root}/out"
    fp"{root}/cases".mkdir()
    fp"{root}/cases.json".write(json.encode([{id: "bad", task: TASK, split: "dev", dir: root.display()}])?)
    fp"{root}/prompt-0.md".write("Original task")
    fp"{root}/cases/bad.program.txt".write("broken program\n")
    fp"{root}/cases/bad.public.txt".write("public diagnostic\n")
    let request = feedback_replay.Request(cases: root, variants: ["public"], samples: 1, jobs: 1, out:)
    feedback_replay.replay_prepared(paths, request, caller(root, false)?)
    let prompt = fp"{out}/public/bad-0/prompt.md".read_text()?
    assert "Original task" in prompt and "broken program" in prompt and "public diagnostic" in prompt
    let rows = json.read(fp"{out}/rows.json")?.require(List[ReplayRow])?
    assert rows.len() == 1 and rows[0].case == "bad" and rows[0].variant == "public"
    assert rows[0].status == "unscored" and rows[0].attestation == "attestation-mismatch" and rows[0].codes.is_empty()
    assert !fp"{out}/public/bad-0/attempt".exists()?
  }?
}
