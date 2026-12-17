##! Replays recorded rejected first programs with alternative checker feedback and scores the next program.
##! Each case is a recorded XSH trial whose first program the checker rejected. For every variant (a directory holding each
##! rejected program as NAME.program.txt, kept as text so lint does not read it as source, and NAME.VARIANT.txt feedback
##! files) and sample, the author receives the trial's recorded first prompt, its first program and that feedback in the
##! standard repair prompt, and the reply is judged as a second program would be. Every author call is billable.
##! Retired Python provenance: harness/feedback_replay.py. rows.json lists the rows in job order and indents by two.

use config
use evaluate
use luna
use model
use parity
use plan
use prompts
use pyjson
use pytext
use tasks
use trial

const BACKOFF_BUDGET_S = 7200

## What a feedback replay asks for.
export type Request = {cases: Path, variants: List[Str], samples: Int, jobs: Int, out: Path}

type Case = {id: Str, task: Str, split: tasks.Split, dir: Str}

type Row = {case: Str, task: Str, variant: Str, sample: Int, attestation: model.Attestation, usage: model.Usage, prompt_chars: Int, status: Str, codes: List[Str]}

type Job = {case: Case, variant: Str, sample: Int}

type Shared = {paths: config.Paths, request: Request, caller: model.Caller, backoff: model.Backoff, judge: evaluate.Judge}

pure ljust(text: Str, width: Int) -> Str {
  text + [" " for _ in range(width - text.count_chars())].join("")
}

pure line_of(row: Row) -> Str {
  f"{ljust(row.variant, 9)} {ljust(row.case, 40)} {row.status}"
}

proc replay(shared: Shared, job: Job) [fs, io, process, time, error] -> Result[Row, Error] {
  let {case, variant, sample, ..} = job
  let original = fp"{case.dir}/prompt-0.md".read_text()?
  let code = parity.recorded_code(fp"{shared.request.cases}/cases/{case.id}.program.txt".read_text()?)
  let feedback = pytext.strip(fp"{shared.request.cases}/cases/{case.id}.{variant}.txt".read_text()?)
  let prompt = parity.repair_prompt(original, [parity.Previous(code:, feedback:)], "xsh")
  let directory = fp"{shared.request.out}/{variant}/{case.id}-{sample}"
  directory.mkdir()
  fp"{directory}/prompt.md".write(prompt)
  let authored = tempdir room {
    model.ask_with_backoff(shared.caller, prompt, room, fp"{directory}/events.jsonl", shared.backoff)?
  }?
  let reply = authored.reply
  let evidence = model.attestation(model.route_of(shared.caller), reply, authored.source, false)
  fp"{directory}/reply.md".write(reply.text)
  let unscored = Row(
    case: case.id, task: case.task, variant:, sample:, attestation: evidence.status, usage: reply.usage,
    prompt_chars: prompt.count_chars(), status: "unscored", codes: [],
  )
  return Ok(unscored) when evidence.status != .Attested
  let program = prompts.extract(reply.text, .Xsh).code
  let found = tasks.load(fp"{shared.paths.bench}/tasks", case.split, [case.task])?
  guard !found.is_empty() else {
    fail f"{case.task}: no task in split {case.split}"
  }
  let ready = trial.ready_task(found[0])?
  let evaluation = evaluate.evaluate(shared.judge, "xsh", ready.judged, program, fp"{directory}/attempt")?
  Ok(Row(
    case: case.id, task: case.task, variant:, sample:, attestation: unscored.attestation, usage: reply.usage,
    prompt_chars: unscored.prompt_chars, status: evaluation.status, codes: evaluation.diagnostic_codes,
  ))
}

pure summary(rows: List[Row], variants: List[Str]) -> List[Str] {
  [
    {
      let mine = [row for row in rows if row.variant == variant and row.status != "unscored"]
      let correct = [row for row in mine if row.status == "correct"].len()
      let rejected = [row for row in mine if row.status == "rejected"].len()
      let tokens = mine |> map { |row| row.usage.total ?? 0 } |> sum()
      f"{variant}: {correct}/{mine.len()} correct, {rejected} rejected again, {tokens} tokens"
    }
    for variant in variants
  ]
}

## Replays every (sample, case, variant), prints one line per row and a summary per variant, and writes rows.json.
export proc replay_all(paths: config.Paths, request: Request, caller: model.Caller) [fs, io, process, time, error] {
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  replay_prepared(paths, request, caller)
}

## Replay after the live command verifies the toolchain and images.
export proc replay_prepared(paths: config.Paths, request: Request, caller: model.Caller) [fs, io, process, time, error] {
  let cases: List[Case] = json.decode(fp"{request.cases}/cases.json".read_text()?)?.require()?
  request.out.mkdir()
  let jobs = [Job(case:, variant:, sample:) for sample in range(request.samples) for case in cases for variant in request.variants]
  tempdir scratch {
    let waiting = model.new_backoff(fp"{scratch}/backoff.json", BACKOFF_BUDGET_S)?
    let shared = Shared(paths:, request:, caller:, backoff: waiting, judge: trial.judge_for(paths))
    let rows = jobs |> par-map(jobs: request.jobs) { |job|
      let row = replay(shared, job)?
      print line_of(row)
      io.flush_stdout()
      row
    }
    fp"{request.out}/rows.json".write(pyjson.indented(json.encode(rows)?)? + "\n")
    for line in summary(rows, request.variants) {
      print $line
    }
  }?
}
