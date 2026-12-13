#!/usr/bin/env -S xsh --
##! Re-judges every recorded program of a Luna run with the XSH judge and compares the result with the
##! trial records: statuses, details, verdicts, the feedback the author received, the repair prompts
##! built from it, whether the trial continued, and the tokens the cell counts.
##! Usage: xsh rejudge.xsh -- --run RUN --out OUT --toolchain DIR [--jobs N] [--task ID]
##!        xsh rejudge.xsh -- --run RUN --judged OUT [--task ID]   compare a finished re-judge, Python's included
##! Exits 1 when any compared field differs beyond the timings of xsht check's summary line.

use boundary
use evaluate
use luna
use parity

const PROGRAM_FILES = ["main.xsh", "svc.xsh", "main.mts", "svc.mts", "tsconfig.json"]

type Options = {records: Str?, out: Str?, judged: Str?, toolchain: Str?, jobs: Str?, task: Str?}

type Pins = {xsh: Str, xsht: Str}

type PlanFile = {split: Str, toolchain_expected: Pins, schedule: List[luna.Item]}

type JudgedAttempt = {index: Int, evaluation: Any}

type Judged = {cell: Str, attempts: List[JudgedAttempt]}

type Work = {item: luna.Item, judge: evaluate.Judge, records: Path, out: Path, tasks: Path}

type Comparison = {
  programs: Int,
  statuses: List[Str],
  verdicts: Int,
  feedback: Int,
  prompts: Int,
  sections: Int,
  recorded_tokens: Int,
  judged_tokens: Int,
  differences: List[Str],
  timing_only: List[Str],
}

pure cell_path(item: luna.Item) -> Str {
  f"trials/{item.task}/{item.condition}-{item.sample}"
}

proc task_directory(tasks: Path, id: Str) [fs, error] -> Result[Path, Error] {
  let found = [fp"{split.path}/{id}" for split in fs.children(tasks)? if split.kind == "dir" and fp"{split.path}/{id}/task.json".exists()?]
  guard found.len() == 1 else {
    fail f"no single task directory for {id} under {tasks}"
  }
  Ok(found[0])
}

proc judge_cell(work: Work) [fs, process, time, error] -> Result[Str, Error] {
  let cell = cell_path(work.item)
  let recorded = fp"{work.records}/{cell}"
  let target = fp"{work.out}/{cell}"
  let judged_file = fp"{target}/judged.json"
  return Ok(work.item.cell) when judged_file.exists()
  let record = json.read(fp"{recorded}/trial.json")?.require(luna.TrialRecord)?
  let task = evaluate.load_task(task_directory(work.tasks, record.task)?)?
  var attempts: List[JudgedAttempt] = []
  for attempt in record.attempts {
    let evaluation: Any = if let code_file = attempt.code_file {
      let code = parity.recorded_code(fp"{recorded}/{code_file}".read_text()?)
      let found: Any = evaluate.evaluate(work.judge, record.arm, task, code, fp"{target}/attempt-{attempt.index}")?
      found
    } else {
      null
    }
    attempts += [JudgedAttempt(index: attempt.index, evaluation:)]
  }
  judged_file.write(json.encode(Judged(cell: record.cell, attempts:), pretty: true)?)
  Ok(record.cell)
}

pure same(left: Any, right: Any) -> Result[Bool, Error] {
  Ok(json.encode(left)? == json.encode(right)?)
}

pure text_or_null(value: Any) -> Result[Str?, Error] {
  if value == null { Ok(null) } else { Ok(value.require(Str)?) }
}

pure variant_fields(variant: Any) -> Result[Any, Error] {
  let execution = json.get(variant, ["execution"])?
  json.decode(json.encode({
    variant: json.get(variant, ["variant"])?,
    setup: json.get(variant, ["setup"])?,
    completed: json.get(variant, ["completed"])?,
    verdict: json.get(variant, ["verdict"])?,
    exit: json.get(execution, ["exit"])?,
    timed_out: json.get(execution, ["timed_out"])?,
    effects: json.get(variant, ["effects"])?,
  })?)
}

pure verdict_fields(evaluation: Any) -> Result[Any, Error] {
  let variants = json.get(evaluation, ["variants"])?.require(List[Any])?
  json.decode(json.encode({
    status: json.get(evaluation, ["status"])?,
    detail: json.get(evaluation, ["detail"])?,
    diagnostic_codes: json.get(evaluation, ["diagnostic_codes"])?,
    commands: json.get(evaluation, ["commands"])?,
    variants: [variant_fields(variant)? for variant in variants],
  })?)
}

proc compare_cell(item: luna.Item, records: Path, judged_root: Path) [fs, error] -> Result[Comparison, Error] {
  let cell = cell_path(item)
  let recorded = fp"{records}/{cell}"
  let record = json.read(fp"{recorded}/trial.json")?.require(luna.TrialRecord)?
  let judged = json.read(fp"{judged_root}/{cell}/judged.json")?.require(Judged)?
  var differences = []
  var timing_only = []
  var programs = 0
  var statuses = []
  var verdicts = 0
  var feedback_matches = 0
  var prompts = 0
  var sections = 0
  guard judged.attempts.len() == record.attempts.len() else {
    fail f"{item.cell}: {judged.attempts.len()} judged attempts for {record.attempts.len()} recorded"
  }
  let original = fp"{recorded}/{record.attempts[0].prompt_file}".read_text()?
  var previous: List[parity.Previous] = []
  var used = record.attempts.len()
  var stopped = false
  for attempt in record.attempts {
    let index = attempt.index
    let label = f"{item.cell} attempt {index}"
    let prompt = fp"{recorded}/{attempt.prompt_file}".read_text()?
    if same(parity.prompt_sections(prompt), attempt.prompt_sections) and prompt.count_chars() == attempt.prompt_chars {
      sections += 1
    } else {
      differences += [f"{label}: prompt sections or size differ from the recorded prompt"]
    }
    if index > 0 {
      let rebuilt = parity.repair_prompt(original, previous, record.arm)
      if rebuilt == prompt {
        prompts += 1
      } else if parity.without_check_timing(rebuilt) == parity.without_check_timing(prompt) {
        prompts += 1
        timing_only += [f"{label}: repair prompt"]
      } else {
        differences += [f"{label}: repair prompt differs from {attempt.prompt_file}"]
      }
    }
    guard let code_file = attempt.code_file else {
      used = index + 1
      stopped = true
      break
    }
    let evaluation = judged.attempts[index].evaluation
    for name in PROGRAM_FILES {
      let mine = fp"{recorded}/attempt-{index}/program/{name}"
      let theirs = fp"{judged_root}/{cell}/attempt-{index}/program/{name}"
      if mine.exists() != theirs.exists() or (mine.exists() and mine.read_bytes()? != theirs.read_bytes()?) {
        differences += [f"{label}: program file {name} differs"]
      }
    }
    programs += 1
    let status = json.get(evaluation, ["status"])?.require(Str)?
    statuses += [status]
    if status != attempt.status {
      differences += [f"{label}: status {attempt.status} recorded, {status} re-judged"]
    }
    if same(verdict_fields(evaluation)?, verdict_fields(attempt.evaluation)?) {
      verdicts += 1
    } else {
      differences += [f"{label}: verdict fields differ: recorded {json.encode(verdict_fields(attempt.evaluation)?)?} re-judged {json.encode(verdict_fields(evaluation)?)?}"]
    }
    let feedback = text_or_null(json.get(evaluation, ["feedback"])?)?
    if feedback == attempt.feedback {
      feedback_matches += 1
    } else if feedback != null and attempt.feedback != null and parity.without_check_timing(feedback) == parity.without_check_timing(attempt.feedback) {
      feedback_matches += 1
      timing_only += [f"{label}: feedback"]
    } else {
      differences += [f"{label}: feedback differs: recorded {json.encode(attempt.feedback)?} re-judged {json.encode(feedback)?}"]
    }
    let code = parity.recorded_code(fp"{recorded}/{code_file}".read_text()?)
    previous += [parity.Previous(code:, feedback: feedback ?? "")]
    if !stopped and !parity.continues(index, status, feedback) {
      used = index + 1
      stopped = true
    }
  }
  if used != record.attempts.len() {
    differences += [f"{item.cell}: the re-judged trial asks for {used} programs, the record holds {record.attempts.len()}"]
  }
  let ended = !statuses.is_empty() and statuses[-1] == "infra-error"
  let state: luna.RecordState = if record.state == .Unscored { .Unscored } else if ended { .InfraError } else { .Done }
  if state != record.state {
    differences += [f"{item.cell}: the record's state differs from the re-judged state"]
  }
  let kept = luna.TrialRecord(
    schema: record.schema, cell: record.cell, task: record.task, task_digest: record.task_digest, track: record.track,
    condition: record.condition, arm: record.arm, context_digest: record.context_digest, sample: record.sample,
    model: record.model, thinking_requested: record.thinking_requested, state: record.state,
    attempts: record.attempts[..used], started: record.started, finished: record.finished,
  )
  Ok(Comparison(
    programs:, statuses:, verdicts:, feedback: feedback_matches, prompts:, sections:,
    recorded_tokens: luna.total(luna.tokens_of(record)?), judged_tokens: luna.total(luna.tokens_of(kept)?),
    differences:, timing_only:,
  ))
}

proc check_toolchain(toolchain: Path, pins: Pins) [fs, error] {
  let expected_digests: Map[Str] = {xsh: pins.xsh, xsht: pins.xsht}
  for {key: name, value: expected} in expected_digests {
    let digest = hash.sha256(fp"{toolchain}/{name}")?.hex()
    guard digest == expected else {
      fail f"{toolchain}/{name} has SHA-256 {digest}; the plan pins {expected}"
    }
  }
}

pure count_line(statuses: List[Str]) -> Str {
  let names = statuses |> unique-by . |> sort()
  [f"{name} {[status for status in statuses if status == name].len()}" for name in names].join(", ")
}

proc main(...argv: List[Str]) [env, fs, io, process, time, error] {
  let options: Options = cli.parse(argv, {
    records: {form: "--run RUN"}, out: {form: "--out OUT"}, judged: {form: "--judged OUT"},
    toolchain: {form: "--toolchain DIR"}, jobs: {form: "--jobs N"}, task: {form: "--task ID"},
  })?
  guard let records_text = options.records else {
    eprint "usage: rejudge.xsh -- --run RUN (--out OUT --toolchain DIR [--jobs N] | --judged OUT)"
    exit 2
  }
  let records = fp"{records_text}"
  let plan = json.read(fp"{records}/luna-plan.json")?.require(PlanFile)?
  let schedule = [item for item in plan.schedule if options.task == null or item.task == options.task]
  let here = process.script_path()?.resolve()?.parent()
  let bench = here.parent()
  let judged_root = if let out = options.out {
    guard let toolchain_text = options.toolchain else {
      eprint "rejudge.xsh: --out needs --toolchain, the toolchain the plan pins"
      exit 2
    }
    let toolchain = fp"{toolchain_text}"
    check_toolchain(toolchain, plan.toolchain_expected)
    let judge = evaluate.Judge(
      toolchain: boundary.Toolchain(xsh: fp"{toolchain}/xsh", xsht: fp"{toolchain}/xsht"),
      harness: fp"{bench}/harness", host: fp"{here}/fixture_host.py",
    )
    let target = fp"{out}"
    let jobs = (options.jobs ?? "4") as Int
    let work = [Work(item:, judge:, records:, out: target, tasks: fp"{bench}/tasks") for item in schedule]
    let _ = work |> par-map(jobs:) { |cell| judge_cell(cell)? }
    target
  } else if let judged = options.judged {
    fp"{judged}"
  } else {
    eprint "rejudge.xsh: give --out with --toolchain, or --judged"
    exit 2
  }
  let compared = [compare_cell(item, records, judged_root)? for item in schedule]
  var statuses = []
  var differences = []
  var timing_only = []
  for comparison in compared {
    statuses += comparison.statuses
    differences += comparison.differences
    timing_only += comparison.timing_only
  }
  let programs = compared |> map .programs |> sum()
  print f"{records.name()}: {schedule.len()} cells, {programs} recorded programs re-judged"
  print f"statuses: {count_line(statuses)}"
  print f"verdicts: {compared |> map .verdicts |> sum()} of {programs} match"
  print f"feedback: {compared |> map .feedback |> sum()} of {programs} match"
  print f"repair prompts: {compared |> map .prompts |> sum()} match"
  print f"prompt sections: {compared |> map .sections |> sum()} match"
  print f"tokens: {compared |> map .recorded_tokens |> sum()} recorded, {compared |> map .judged_tokens |> sum()} re-judged"
  print f"differences: {differences.len()}"
  for difference in differences {
    print f"  {difference}"
  }
  print f"differing only in the timings of xsht check's summary line: {timing_only.len()}"
  for entry in timing_only {
    print f"  {entry}"
  }
  exit 1 unless differences.is_empty()
}
