##! Compares XSH guides: one stateless muse-ember author writes the same tasks with each guide, and the ordinary trial
##! judges every program. A cell's record lives under OUT/GUIDE, so an interrupted run resumes with the same command.

use boundary
use config
use luna
use model
use plan
use prompts
use tasks
use trial

const MUSE = "muse"
const BACKOFF_BUDGET_S = 7200
const PROBE_TIMEOUT = 60s
const GUIDE_SUFFIX = ".md"

## What a guide comparison asks for. `guides` holds one NAME.md per guide.
export type Request = {split: tasks.Split, guides: Path, only: List[Str], samples: Int, jobs: Int, repair: Bool, out: Path}

## A guide and the digest of its text.
export type Guide = {name: Str, sha256: Str}

type Inputs = {
  model: Str, reasoning: Str, muse: Str, isolation: List[Str], split: tasks.Split, tasks: Map[Str], samples: Int,
  guides: List[Guide], toolchain: config.ToolchainPins, images: plan.Images, repairs: List[Str], harness: Map[Str],
}

type Rule = {code: Str}
type GuideText = {guide: Guide, text: Bytes}

## What one guide's trials came to.
export type Score = {guide: Str, trials: Int, first: Int, final: Int, programs: Int, repaired: Int, tokens: Int}

type Finished = {guide: Str, record: luna.TrialRecord}

## The exact repairs that `xsht lint --list --format jsonl` output does not name.
export pure missing_repairs(listing: Str) -> Result[List[Str], Error] {
  let known = [json.decode(line)?.require(Rule)?.code for line in listing.lines()]
  Ok([code for code in config.EXACT_REPAIRS if code not in known])
}

## The guides in the order one task's sample runs them: every other task and every other sample reverses it.
export pure guide_order(guides: List[Guide], task: Int, sample: Int) -> List[Guide] {
  if (task + sample) % 2 == 0 { guides } else { guides |> sort-by(desc: true) .name }
}

## One guide's score over its finished trials.
export pure score(guide: Str, records: List[luna.TrialRecord]) -> Result[Score, Error] {
  let cells = [luna.cell_of(record)? for record in records]
  let attempts = [attempt for record in records for attempt in record.attempts]
  Ok(Score(
    guide:, trials: cells.len(), first: cells |> where .first |> count(), final: cells |> where .final |> count(),
    programs: attempts.len(), repaired: attempts |> where { |attempt| trial.REPAIRED in (attempt.code_file ?? "") } |> count(),
    tokens: cells |> map { |cell| luna.total(cell.tokens) } |> sum(),
  ))
}

## A score as the line the run prints last.
export pure score_line(found: Score) -> Str {
  f"{found.guide}: {found.first}/{found.trials} correct first, {found.final}/{found.trials} within {config.MAX_PROGRAMS}, "
    + f"{found.programs} programs, {found.repaired} repaired, {found.tokens} tokens"
}

proc read_guides(source: Path) [fs, error] -> Result[List[GuideText], Error] {
  let files = fs.children(source)? |> where .name.ends_with(GUIDE_SUFFIX) |> map .path |> sort()
  guard !files.is_empty() else {
    fail f"{source} holds no NAME{GUIDE_SUFFIX} guide"
  }
  Ok(collect {
    for file in files {
      let text = file.read_bytes()?
      yield GuideText(guide: Guide(name: file.name()[..-GUIDE_SUFFIX.count_chars()], sha256: hash.sha256(text).hex()), text:)
    }
  })
}

proc require_repairs(toolchain: boundary.Toolchain) [fs, process, time, error] {
  let listed = boundary.run_xsht(["lint", "--list", "--format", "jsonl"], toolchain, PROBE_TIMEOUT)?
  guard listed.exit == 0 else {
    fail f"xsht lint --list exited {listed.exit ?? -1}: {listed.stderr.trim()}"
  }
  let missing = missing_repairs(listed.stdout)?
  guard missing.is_empty() else {
    fail f"the toolchain cannot repair {missing.join(", ")}; use a newer one or drop --repair"
  }
}

## Record a run's inputs in an empty `out`, or fail unless `out` already holds the same ones.
export proc pin_inputs(out: Path, inputs: Str) [fs, error] {
  let file = fp"{out}/inputs.json"
  if file.exists() {
    guard file.read_text()? == inputs else {
      fail f"{file} records other inputs; choose a fresh --out"
    }
    return
  }
  out.mkdir()
  guard (fs.children(out)? |> count()) == 0 else {
    fail f"{out} is not empty and has no inputs.json; choose a fresh --out"
  }
  file.write_atomic(inputs)
}

## Run every task and sample with every guide, print a line per trial and a score per guide.
## `muse_config` is the user's muse directory; only its login is linked into the run.
## The toolchain may be any revision: the run records its digests instead of requiring the frozen ones.
export proc run_guides(paths: config.Paths, request: Request, muse_config: Path) [env, fs, io, process, time, error] {
  let judge = trial.judge_for(paths)
  if request.repair {
    require_repairs(judge.toolchain)
  }
  let selected = tasks.load(fp"{paths.bench}/tasks", request.split, request.only)?
  guard !selected.is_empty() else {
    fail f"the {request.split} split has no such task"
  }
  let texts = read_guides(request.guides)?
  let guides = texts |> map .guide
  let version = (run.capture --text env MUSE_NO_AUTO_UPDATE=1 $MUSE --version)?.stdout.trim()
  let ready = [trial.ready_task(task)? for task in selected]
  let inputs = Inputs(
    model: config.MUSE_MODEL, reasoning: config.MUSE_REASONING, muse: version, isolation: config.MUSE_ISOLATION,
    split: request.split, tasks: {[found.task.id]: found.digest for found in ready}, samples: request.samples, guides:,
    toolchain: config.ToolchainPins(xsh: hash.sha256(judge.toolchain.xsh)?.hex(), xsht: hash.sha256(judge.toolchain.xsht)?.hex()),
    images: plan.image_pins(config.native_arch()?)?, repairs: if request.repair { config.EXACT_REPAIRS } else { [] },
    harness: {[name]: hash.sha256(fp"{paths.bench}/{name}")?.hex() for name in plan.HARNESS_FILES},
  )
  pin_inputs(request.out, json.encode(inputs, pretty: true)? + "\n")
  let contexts = fp"{request.out}/guides"
  contexts.mkdir()
  for found in texts {
    fp"{contexts}/{found.guide.name}{GUIDE_SUFFIX}".write(found.text)
  }
  let caller = model.MuseCaller(muse: MUSE, config_home: model.muse_config_home(muse_config, fp"{request.out}/muse-config")?)
  let waiting = model.new_backoff(fp"{request.out}/backoff.json", BACKOFF_BUDGET_S)?
  let author: trial.Author = .Live(trial.LiveAuthor(caller: .Muse(caller), backoff: waiting))
  let cells = [
    trial.Cell(
      ...ready[index], condition: prompts.Condition(name: .XshSelected, arm: .Xsh, context: f"{guide.name}{GUIDE_SUFFIX}"), sample:,
      out: fp"{request.out}/{guide.name}", contexts:, expected_context: guide.sha256, judge:,
    )
    for sample in range(request.samples) for index in range(ready.len()) for guide in guide_order(guides, index, sample)
  ]
  let finished = cells |> par-map(jobs: request.jobs) { |cell|
    let record = trial.run_trial(cell, author, false, repair: request.repair)?
    let guide = cell.out.name()
    print f"{cell.task.id} {guide} {cell.sample} {record.state} {(record.attempts |> map .status).join(", ")}"
    io.flush_stdout()
    guard record.state == luna.Done else {
      fail f"{cell.task.id} {guide} {cell.sample} ended {record.state}; fix the cause, remove its trial directory and run the command again"
    }
    Finished(guide:, record:)
  }
  for guide in guides {
    print score_line(score(guide.name, [entry.record for entry in finished if entry.guide == guide.name])?)
  }
}
