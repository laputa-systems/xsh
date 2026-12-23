##! run_trial for Luna cells and for the pilot route's cells: the initial prompt, the author call,
##! extraction, the judge, and up to three programs with repair prompts, recorded in trial.json as Python records it.

use boundary
use config
use evaluate
use luna
use model
use parity
use prompts
use pytext
use tasks

## The schema of a pilot-route trial.json.
export const TRIAL_SCHEMA = "codemode-trial/1"
const LUNA_TRIAL_SCHEMA = "codemode-luna-trial/1"
const ALLOWED_CONTENT = ["text", "thinking"]

## What marks the file of a program that was judged after its exact repairs; the submission keeps the unmarked name.
export const REPAIRED = ".repaired"

## A task ready to run: what the prompt reads, what the judge reads, and the digest the run pinned.
export type Ready = {task: tasks.Task, judged: evaluate.Task, digest: Str}

## The judge over the frozen toolchain, the harness's service and this port's fixture host.
export proc judge_for(paths: config.Paths) -> evaluate.Judge {
  evaluate.Judge(
    toolchain: boundary.Toolchain(xsh: fp"{paths.toolchain}/xsh", xsht: fp"{paths.toolchain}/xsht"),
    harness: paths.harness, host: fp"{paths.port}/fixture_host.py",
  )
}

## A task with the digest it pins and the definition the judge reads.
export proc ready_task(task: tasks.Task) [fs, error] -> Result[Ready, Error] {
  Ok(Ready(task:, judged: evaluate.load_task(task.directory)?, digest: tasks.digest(task)?))
}

## A live author: its caller and the run's shared backoff.
export type LiveAuthor = {caller: model.Caller, backoff: model.Backoff}

## The pilot author: pi on the HY4 route, with the run's shared backoff.
export type PilotAuthor = {pi: Path, backoff: model.Backoff}

## Who writes the programs: the live provider, fixed replies replayed as the smoke's synthetic author, or the pilot route.
export enum Author { Live(LiveAuthor), Replay(List[Str]), Pilot(PilotAuthor) }

type Identity = {schema: Str, model: Str, thinking: Str}

## The author reply plus any interruptions that preceded it.
export type Called = {authored: model.Authored, interruptions: List[model.Interruption]}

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

proc author_call(author: Author, prompt: Str, index: Int, cell: Cell, directory: Path) [fs, io, process, time, error] -> Result[Called, Error] {
  let events = fp"{directory}/events-{index}.jsonl"
  match author {
    Pilot(pilot) => {
      let piloted = model.ask_pilot_with_backoff(pilot.pi, prompt, directory, events, pilot.backoff)?
      let authored = model.Authored(reply: piloted.reply, source: .ProviderResponse)
      Ok(Called(authored:, interruptions: piloted.interruptions))
    }
    Live(live) => {
      let authored = tempdir room {
        model.ask_with_backoff(live.caller, prompt, room, events, live.backoff)?
      }?
      Ok(Called(authored:, interruptions: []))
    }
    Replay(replies) => {
      let authored = tempdir room {
        replay(replies, index, cell.condition.arm, room)?
      }?
      Ok(Called(authored:, interruptions: []))
    }
  }
}

## The route an author requests, or null for the pilot route, which no plan names; the smoke's replayed replies stand in for Luna.
export pure route_of(author: Author) -> config.AuthorRoute? {
  match author {
    Live(live) => model.route_of(live.caller)
    Replay(_) => .Luna
    Pilot(_) => null
  }
}

pure identity_of(author: Author) -> Identity {
  if let route = route_of(author) {
    let wanted = model.requested(route)
    Identity(schema: LUNA_TRIAL_SCHEMA, model: f"{wanted.provider ?? ""}/{wanted.model ?? ""}", thinking: wanted.reasoning ?? "")
  } else {
    Identity(schema: TRIAL_SCHEMA, model: config.PILOT_MODEL, thinking: config.PILOT_THINKING)
  }
}

pure same_route(record: luna.TrialRecord, digest: Str?, wanted: Identity) -> Bool {
  record.schema == wanted.schema
    and record.model == wanted.model
    and record.thinking_requested == wanted.thinking
    and record.context_digest == digest
}

pure attest(author: Author, reply: model.Reply, source: model.Source, synthetic: Bool) -> model.Evidence? {
  if let route = route_of(author) { model.attestation(route, reply, source, synthetic) } else { null }
}

pure synthetic_of(attempt: luna.Attempt) -> Bool? {
  if let Ok(flag) = json.get(attempt.reply, ["attestation", "synthetic"], null).require(Bool) { flag } else { null }
}

pure extension(arm: luna.Arm) -> Str {
  if arm == .Xsh { ".xsh" } else { ".mts" }
}

## trial.run_trial: resumes a record, asks for up to three programs, judges each. A Luna author's replies are attested; the
## pilot route's are recorded as they came. With `repair`, a rejected XSH program gets its exact repairs before it is judged.
export proc run_trial(cell: Cell, author: Author, synthetic: Bool, repair: Bool = false) [fs, io, process, time, error] -> Result[luna.TrialRecord, Error] {
  run_with(cell, author, synthetic, author_call, if repair { evaluate.repairing() } else { evaluate.containers() })
}

## One turn of the author. The trial still owns attestation, budgets and program extraction.
export type Ask = proc(author: Author, prompt: Str, index: Int, cell: Cell, directory: Path) [fs, io, process, time, error] -> Result[Called, Error]

## Run the same trial with explicit author and execution boundaries.
export proc run_with(cell: Cell, author: Author, synthetic: Bool, ask: Ask, engine: evaluate.Engine) [fs, io, process, time, error] -> Result[luna.TrialRecord, Error] {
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
  let wanted = identity_of(author)
  var record = if let found = load(file)? {
    found
  } else {
    luna.TrialRecord(
      schema: wanted.schema, cell: f"{task.id}/{condition.name}/{cell.sample}", task: task.id, task_digest: cell.digest,
      track: task.track, condition: f"{condition.name}", arm: arm_text, context_digest: digest, sample: cell.sample,
      model: wanted.model, thinking_requested: wanted.thinking, state: .Running,
      attempts: [], started: now_seconds(), finished: null,
    )
  }
  guard same_route(record, digest, wanted) else {
    fail f"{record.cell}: trial route or context differs from the requested route"
  }
  let measured = record.attempts |> all { |attempt| synthetic_of(attempt) == synthetic }
  guard route == null or measured else {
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
    let called = ask(author, prompt, index, cell, directory)?
    let reply = called.authored.reply
    var evidence = attest(author, reply, called.authored.source, synthetic)
    let reply_file = fp"{directory}/reply-{index}.md"
    reply_file.write(reply.text)
    var stopped = if let found = evidence { found.status != .Attested } else { false }
    let foreign = [kind for kind in reply.content_kinds if kind not in ALLOWED_CONTENT]
    if let found = evidence {
      if !stopped and !foreign.is_empty() {
        evidence = model.Evidence(
          requested: found.requested, reported_actual: found.reported_actual, source: found.source,
          synthetic: found.synthetic, status: .AuthorBoundaryError,
        )
        stopped = true
      }
    }
    let extracted = if stopped { prompts.Extracted(code: "", rule: "not-graded") } else { prompts.extract(reply.text, condition.arm) }
    let reply_data: Any = if let found = evidence { model.recorded(reply, found) } else { reply }
    let sections: Any = parity.prompt_sections(prompt)
    let interruptions: List[Any] = [interruption for interruption in called.interruptions]
    if extracted.code.is_empty() {
      let status = if let found = evidence {
        if stopped { f"{found.status}" } else if reply.error != null and reply.stop_reason != "length" { "provider-error" } else { "no-answer" }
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
        reply_file: reply_file.name(), reply: reply_data, interruptions:, extraction: extracted.rule, code_file: null,
        evaluation: null, status:, detail:, feedback: null, started:, finished: now_seconds(),
      )]
      break
    }
    let code_name = f"code-{index}{extension(condition.arm)}"
    fp"{directory}/{code_name}".write(extracted.code + "\n")
    let evaluation = evaluate.evaluate_with(engine, cell.judge, arm_text, cell.judged, extracted.code, fp"{directory}/attempt-{index}")?
    let evaluated: Any = evaluation
    let judged = fp"{directory}/attempt-{index}/program/main{extension(condition.arm)}".read_text()?
    let judged_name = if judged.trim() == extracted.code.trim() { code_name } else { f"code-{index}{REPAIRED}{extension(condition.arm)}" }
    fp"{directory}/{judged_name}".write(judged) unless judged_name == code_name
    record.attempts += [luna.Attempt(
      index:, prompt_file: prompt_file.name(), prompt_chars: prompt.count_chars(), prompt_sections: sections,
      reply_file: reply_file.name(), reply: reply_data, interruptions:, extraction: extracted.rule, code_file: judged_name,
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
