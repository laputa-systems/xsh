##! harness/trial.py's run_trial for Luna cells: the initial prompt, the author call, extraction, the judge,
##! and up to three programs with repair prompts, recorded in trial.json as Python records it.

use config
use evaluate
use luna
use model
use parity
use prompts
use pytext
use tasks

const LUNA_TRIAL_SCHEMA = "codemode-luna-trial/1"
const ALLOWED_CONTENT = ["text", "thinking"]

## A live author: its caller and the run's shared backoff.
export type LiveAuthor = {caller: model.Caller, backoff: model.Backoff}

## Who writes the programs: the live provider, or fixed replies replayed as the smoke's synthetic author.
export enum Author { Live(LiveAuthor), Replay(List[Str]) }

## What a trial needs beyond the task: where it writes, the judge, and the plan's context digest.
export type Cell = {
  task: tasks.Task,
  judged: evaluate.Task,
  digest: Str,
  condition: prompts.Condition,
  sample: Int,
  out: Path,
  contexts: Path,
  expected_context: Str?,
  judge: evaluate.Judge,
}

## trial.trial_directory.
export pure trial_directory(out: Path, task: Str, condition: prompts.ConditionName, sample: Int) -> Path {
  fp"{out}/trials/{task}/{condition}-{sample}"
}

## trial.load: the record at path, if one exists.
export proc load(file: Path) [fs, error] -> Result[luna.TrialRecord?, Error] {
  guard file.exists() and file.is_file() else {
    return Ok(null)
  }
  let record: luna.TrialRecord? = json.read(file)?.require_exact(luna.TrialRecord)?
  Ok(record)
}

proc save(record: luna.TrialRecord, file: Path) [fs, error] {
  file.write_atomic(json.encode(record, pretty: true)?)
}

proc now_seconds() [time] -> Float {
  time.now().float() / 1000.0
}

## The fenced block a replay author returns, smoke.fenced.
export pure fenced(arm: luna.Arm, code: Str) -> Str {
  let tag = if arm == .Xsh { "xsh" } else { "ts" }
  "\x60\x60\x60" + tag + "\n" + pytext.rstrip(code) + "\n\x60\x60\x60\n"
}

proc replay(replies: List[Str], index: Int, arm: luna.Arm, room: Path) [fs, error] -> Result[model.Authored, Error] {
  let entries = fs.children(room)? |> count()
  guard entries == 0 else {
    fail "the author room is not empty"
  }
  let usage = model.Usage(input: 0, output: 0, cache_read: 0, cache_write: 0, reasoning: 0, total: 0, cost_estimate: null, cost_from_provider: null)
  let reply = model.Reply(
    text: fenced(arm, replies[index]), usage:, stop_reason: "stop", error: null, provider_interruption: false,
    model: config.LUNA_MODEL, provider: config.LUNA_PROVIDER, thinking_level: config.LUNA_REASONING, duration_ms: null,
    wall_seconds: 0.0, exit: 0, content_kinds: ["text"], events: 0,
  )
  Ok(model.Authored(reply:, source: .Fixture))
}

proc author_call(author: Author, prompt: Str, index: Int, arm: luna.Arm, events: Path) [fs, io, process, time, error] -> Result[model.Authored, Error] {
  tempdir room {
    match author {
      Live(live) => model.ask_with_backoff(live.caller, prompt, room, events, live.backoff)?
      Replay(replies) => replay(replies, index, arm, room)?
    }
  }?
}

## The route an author requests; the smoke's replayed replies stand in for Luna.
export pure route_of(author: Author) -> config.AuthorRoute {
  match author {
    Live(live) => model.route_of(live.caller)
    Replay(_) => .Luna
  }
}

pure same_route(record: luna.TrialRecord, digest: Str?, wanted: model.Route) -> Bool {
  record.schema == LUNA_TRIAL_SCHEMA
    and record.model == f"{wanted.provider ?? ""}/{wanted.model ?? ""}"
    and record.thinking_requested == wanted.reasoning
    and record.context_digest == digest
}

pure synthetic_of(attempt: luna.Attempt) -> Bool? {
  if let Ok(flag) = json.get(attempt.reply, ["attestation", "synthetic"], null).require(Bool) { flag } else { null }
}

pure extension(arm: luna.Arm) -> Str {
  if arm == .Xsh { ".xsh" } else { ".mts" }
}

## trial.run_trial with a Luna author: resumes a record, asks for up to three programs, judges each.
export proc run_trial(cell: Cell, author: Author, synthetic: Bool) [fs, io, process, time, error] -> Result[luna.TrialRecord, Error] {
  let {task, condition, ..} = cell
  let directory = trial_directory(cell.out, task.id, condition.name, cell.sample)
  directory.mkdir()
  let file = fp"{directory}/trial.json"
  let digest = prompts.context_digest(cell.contexts, condition)?
  guard digest == cell.expected_context else {
    fail f"{condition.name}: context digest {digest ?? "None"} differs from the manifest's {cell.expected_context ?? "None"}"
  }
  let arm_text = f"{condition.arm}"
  let route = route_of(author)
  let wanted = model.requested(route)
  var record = if let found = load(file)? {
    found
  } else {
    luna.TrialRecord(
      schema: LUNA_TRIAL_SCHEMA, cell: f"{task.id}/{condition.name}/{cell.sample}", task: task.id, task_digest: cell.digest,
      track: task.track, condition: f"{condition.name}", arm: arm_text, context_digest: digest, sample: cell.sample,
      model: f"{wanted.provider ?? ""}/{wanted.model ?? ""}", thinking_requested: wanted.reasoning ?? "", state: .Running,
      attempts: [], started: now_seconds(), finished: null,
    )
  }
  guard same_route(record, digest, wanted) else {
    fail f"{record.cell}: trial route or context differs from the requested route"
  }
  guard record.attempts |> all { |attempt| synthetic_of(attempt) == synthetic } else {
    fail f"{record.cell}: cannot mix synthetic and measured attempts"
  }
  guard record.task_digest == cell.digest else {
    fail f"{record.cell}: the task changed since the trial started"
  }
  return Ok(record) when record.state != .Running
  let original = prompts.prompt_for(task, condition, cell.contexts, cell.judge.toolchain)?
  while record.attempts.len() < config.MAX_PROGRAMS {
    let index = record.attempts.len()
    let previous: List[parity.Previous] = collect {
      for attempt in record.attempts {
        let code = if let code_file = attempt.code_file {
          parity.recorded_code(fp"{directory}/{code_file}".read_text()?)
        } else {
          ""
        }
        yield parity.Previous(code:, feedback: attempt.feedback ?? "")
      }
    }
    let prompt = if index == 0 { original } else { parity.repair_prompt(original, previous, arm_text) }
    let prompt_file = fp"{directory}/prompt-{index}.md"
    prompt_file.write(prompt)
    let started = now_seconds()
    let authored = author_call(author, prompt, index, condition.arm, fp"{directory}/events-{index}.jsonl")?
    let reply = authored.reply
    var evidence = model.attestation(route, reply, authored.source, synthetic)
    let reply_file = fp"{directory}/reply-{index}.md"
    reply_file.write(reply.text)
    var stopped = evidence.status != .Attested
    let foreign = [kind for kind in reply.content_kinds if kind not in ALLOWED_CONTENT]
    if !stopped and !foreign.is_empty() {
      evidence = model.Evidence(
        requested: evidence.requested, reported_actual: evidence.reported_actual, source: evidence.source,
        synthetic: evidence.synthetic, status: .AuthorBoundaryError,
      )
      stopped = true
    }
    let extracted = if stopped { prompts.Extracted(code: "", rule: "not-graded") } else { prompts.extract(reply.text, condition.arm) }
    let reply_data: Any = model.recorded(reply, evidence)
    let sections: Any = parity.prompt_sections(prompt)
    if extracted.code.is_empty() {
      let status = if stopped {
        f"{evidence.status}"
      } else if reply.error != null and reply.stop_reason != "length" {
        "provider-error"
      } else {
        "no-answer"
      }
      if stopped {
        record.state = .Unscored
      }
      let detail = reply.error ?? (if stopped { status } else { "empty reply" })
      record.attempts += [luna.Attempt(
        index:, prompt_file: prompt_file.name(), prompt_chars: prompt.count_chars(), prompt_sections: sections,
        reply_file: reply_file.name(), reply: reply_data, interruptions: [], extraction: extracted.rule, code_file: null,
        evaluation: null, status:, detail:, feedback: null, started:, finished: now_seconds(),
      )]
      break
    }
    let code_name = f"code-{index}{extension(condition.arm)}"
    fp"{directory}/{code_name}".write(extracted.code + "\n")
    let evaluation = evaluate.evaluate(cell.judge, arm_text, cell.judged, extracted.code, fp"{directory}/attempt-{index}")?
    let evaluated: Any = evaluation
    record.attempts += [luna.Attempt(
      index:, prompt_file: prompt_file.name(), prompt_chars: prompt.count_chars(), prompt_sections: sections,
      reply_file: reply_file.name(), reply: reply_data, interruptions: [], extraction: extracted.rule, code_file: code_name,
      evaluation: evaluated, status: evaluation.status, detail: evaluation.detail, feedback: evaluation.feedback, started:,
      finished: now_seconds(),
    )]
    save(record, file)
    if evaluation.status == "infra-error" {
      record.state = .InfraError
      break
    }
    break when evaluation.status == "correct" or evaluation.feedback == null
  }
  if record.state == .Running {
    record.state = .Done
  }
  record.finished = now_seconds()
  save(record, file)
  Ok(record)
}
