#!/usr/bin/env -S xsh --
##! The codemode commands: qualification, guide, pilot trials and sessions, reports and Luna.
##! Usage: xsh codemode.xsh -- references [--split SPLIT] [--task ID]... [--arm ARM]...
##!        xsh codemode.xsh -- judges [--split SPLIT] [--task ID]...
##!        xsh codemode.xsh -- isolation [--task ID]
##!        xsh codemode.xsh -- verify-guide GUIDE
##!        xsh codemode.xsh -- prompt --task ID --condition NAME [--split SPLIT]
##!        xsh codemode.xsh -- failures OUT [--condition NAME]...
##!        xsh codemode.xsh -- luna-plan --out DIR [--split SPLIT] [--task ID]... [--samples N] [--jobs N] [--xsh NAME] [--route ROUTE]
##!        xsh codemode.xsh -- luna-smoke --out DIR [--split SPLIT] [--task ID]...
##!        xsh codemode.xsh -- luna-trials --out DIR [--split SPLIT] [--task ID]... [--samples N] [--jobs N] [--xsh NAME]
##!                            [--route ROUTE] [--limit N] [--resume] [--retry-infra]
##!        xsh codemode.xsh -- feedback-replay --cases DIR --variant NAME... --out DIR [--samples N] [--jobs N]
##! --route muse-ember asks muse-ember-1.1 through muse exec instead of Luna through pi; only --split explore takes it.
##! luna-report is luna_report.xsh.

use boundary
use config
use contexts
use evaluate
use feedback_replay
use guidecheck
use luna
use manifest
use model
use pilot
use plan
use prompts
use pyjson
use pytext
use qualify
use report
use session
use smoke
use tasks
use trial

const MAX_JOBS = 8
const PILOT_MAX_JOBS = 2
const MAX_EXCLUDED_IN_A_ROW = 3
const BACKOFF_BUDGET_S = 7200
const VAULT_TIMEOUT = 120s
const KEY_NAME = "CODEX_API_KEY"
const VAULT_UNLOCK_S = 20
const SPLITS = "'dev', 'held', 'session', 'pre', 'pre2', 'pre3'"

type TrialOptions = {
  out: Str?,
  split: Str,
  task: List[Str],
  samples: Int,
  jobs: Int,
  xsh: Str,
  route: Str,
  limit: Int?,
  resume: Bool,
  retry_infra: Bool,
}

type Pin = {file: Str, sha256: Str}

type StoredPlan = {split: plan.Split, tasks: Map[Str], samples: Int, jobs: Int, contexts: Map[Pin], schedule: List[plan.Cell], budget: Budget}

type Budget = {programs: Int, output_tokens_per_call: Int, author_seconds_per_call: Int}

## What every cell of a live run shares.
type Run = {out: Path, paths: config.Paths, plan: StoredPlan, ready: Map[trial.Ready], judge: evaluate.Judge, author: trial.LiveAuthor, rerun_unscored: Bool, state: Path}

## The outcome shared by the cells of a live run: the exit status and how many cells in a row stayed unscored.
type RunState = {code: Int, excluded_in_a_row: Int}

type Job = {live: Run, item: plan.Cell}

type TaskOptions = {split: Str, task: List[Str]}

type ReferenceOptions = {split: Str, task: List[Str], arm: List[Str]}

type PromptOptions = {split: Str, task: List[Str], condition: Str?}

type IsolationOptions = {task: Str}

type GuideOptions = {context: Str}

type FailureOptions = {out: Str, condition: List[Str]}

type TrialsOptions = {
  out: Str?,
  split: Str,
  task: List[Str],
  phase: Str,
  condition: List[Str],
  samples: Int,
  seed: Int,
  jobs: Int,
  limit: Int?,
  resume: Bool,
  retry_infra: Bool,
  only_sample: Int?,
}

type SessionsOptions = {
  out: Str?,
  split: Str,
  task: List[Str],
  condition: List[Str],
  samples: Int,
  seed: Int,
  resume: Bool,
}

type ReportOptions = {runs: List[Str], taxonomy: List[Str], thresholds: Str?}

type DraftOptions = {out: Str}

type FeedbackOptions = {cases: Str?, variant: List[Str], samples: Int, jobs: Int, out: Str?}

type ContextOptions = {write: Bool}

type MeasureOptions = {context: List[Str]}

type PlanOptions = {out: Str?, split: Str, task: List[Str], samples: Int, jobs: Int, xsh: Str, route: Str}

## A Luna command's parsed options.
type Request = {out: Path, split: plan.Split, task: List[Str], samples: Int, jobs: Int, xsh: prompts.ConditionName, route: config.AuthorRoute}

proc usage_error(command: Str, message: Str) [io] {
  eprint f"codemode.xsh {command}: error: {message}"
  exit 2
}

proc request(command: Str, options: PlanOptions) [io, error] -> Result[Request, Error] {
  guard let out = options.out else {
    usage_error(command, "the following arguments are required: --out")
    exit 2
  }
  let split = options.split.require(plan.Split) ?? { |_|
    usage_error(command, f"argument --split: invalid choice: '{options.split}' (choose from dev, pre, pre2, pre3, explore)")
    exit 2
  }
  let xsh = options.xsh.require(prompts.ConditionName) ?? { |_|
    usage_error(command, f"argument --xsh: invalid choice: '{options.xsh}'")
    exit 2
  }
  if !prompts.explore_xsh(xsh) {
    usage_error(command, f"argument --xsh: invalid choice: '{options.xsh}'")
  }
  if split != .Explore and (options.samples != 1 or xsh != .XshLuna) {
    usage_error(command, "--samples and --xsh apply only to --split explore; the other splits fix theirs in the plan")
  }
  if options.jobs < 1 or options.jobs > MAX_JOBS or options.samples < 1 {
    usage_error(command, f"--jobs must be 1 to {MAX_JOBS} and --samples at least 1")
  }
  let route = options.route.require(config.AuthorRoute) ?? { |_|
    usage_error(command, f"argument --route: invalid choice: '{options.route}' (choose from luna, muse-ember)")
    exit 2
  }
  if let Err(refused) = plan.plan_route(split, route) {
    usage_error(command, refused.message)
  }
  Ok(Request(out: fp"{out}", split:, task: options.task, samples: options.samples, jobs: options.jobs, xsh:, route:))
}

proc trials_request(options: TrialsOptions) [fs, io, error] -> Result[pilot.Request, Error] {
  guard let out = options.out else {
    usage_error("trials", "the following arguments are required: --out")
    exit 2
  }
  let split = task_split("trials", options.split)
  let conditions: List[prompts.ConditionName] = collect {
    for name in options.condition {
      yield name.require(prompts.ConditionName) ?? { |_|
        usage_error("trials", f"argument --condition: invalid choice: '{name}'")
        exit 2
      }
    }
  }
  if conditions.is_empty() and !options.resume {
    usage_error("trials", "trials needs --condition unless it resumes")
  }
  if options.jobs > PILOT_MAX_JOBS {
    usage_error("trials", f"keep model concurrency at {PILOT_MAX_JOBS} or below on the shared host")
  }
  Ok(pilot.Request(
    out: path.absolute(fp"{out}")?, split:, task: options.task, phase: options.phase, conditions:, samples: options.samples,
    seed: options.seed, jobs: options.jobs, limit: options.limit, resume: options.resume, retry_infra: options.retry_infra,
    only_sample: options.only_sample,
  ))
}

proc sessions_request(options: SessionsOptions) [fs, io, error] -> Result[session.Request, Error] {
  guard let out = options.out else {
    usage_error("sessions", "the following arguments are required: --out")
    exit 2
  }
  let split = task_split("sessions", options.split)
  let conditions: List[prompts.ConditionName] = collect {
    for name in options.condition {
      let chosen = name.require(prompts.ConditionName) ?? { |_|
        usage_error("sessions", f"argument --condition: invalid choice: '{name}'")
        exit 2
      }
      if chosen == .Ts {
        usage_error("sessions", f"argument --condition: invalid choice: '{name}'")
      }
      yield chosen
    }
  }
  if conditions.is_empty() and !options.resume {
    usage_error("sessions", "sessions needs --condition unless it resumes")
  }
  Ok(session.Request(out: path.absolute(fp"{out}")?, split:, task: options.task, conditions:, samples: options.samples, seed: options.seed, resume: options.resume))
}

proc context_command(paths: config.Paths, write: Bool) [env, fs, io, process, time, error] {
  let root = paths.bench.parent().parent()
  let built = contexts.build_baseline(root, trial.judge_for(paths).toolchain)?
  let files = contexts.Files(
    baseline: fp"{paths.bench}/contexts/baseline.md", published: fp"{root}/docs/agent-context.md",
    held_manifest: fp"{paths.bench}/results/held-manifest.json",
  )
  let verdict = contexts.check(built, files, write)?
  for line in verdict.lines {
    print $line
  }
  exit verdict.status unless verdict.status == 0
}

proc fresh_out(out: Path) [fs, io, error] {
  out.mkdir()
  let entries = fs.children(out)? |> count()
  if entries > 0 {
    eprint f"{out} is not empty; use a fresh Luna output directory"
    exit 2
  }
}

proc plan_luna(paths: config.Paths, wanted: Request) [env, fs, io, error] {
  let inputs = plan.read_inputs(paths, wanted.split, wanted.task, wanted.samples, wanted.jobs, wanted.xsh, wanted.route)?
  let text = plan.luna_plan(inputs, plan.xsh_of(inputs, wanted.xsh)?)?
  fresh_out(wanted.out)
  let file = fp"{wanted.out}/luna-plan.json"
  file.write(text)
  let cells = json.get(json.decode(text)?, ["schedule"])?.require(List[Any])?.len()
  print f"{cells} planned cells at {file}; provider availability unverified"
}

pure status_list(record: luna.TrialRecord) -> Str {
  "[" + [f"'{attempt.status}'" for attempt in record.attempts].join(", ") + "]"
}

proc smoke_luna(paths: config.Paths, wanted: Request) [env, fs, io, process, time, error] {
  if wanted.route != .Luna {
    usage_error("luna-smoke", "the smoke replays fixed programs as the Luna author; it takes no --route")
  }
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  fresh_out(wanted.out)
  let inputs = plan.read_inputs(paths, wanted.split, [], 1, 1, .XshLuna, .Luna)?
  let xsh = plan.xsh_of(inputs, .XshLuna)?
  let text = plan.luna_plan(inputs, xsh)?
  let stored = json.decode(text)?.require(StoredPlan)?
  let selected = plan.luna_tasks(fp"{paths.bench}/tasks", wanted.split, wanted.task)?
  fp"{wanted.out}/smoke-plan.json".write(text)
  let judge = trial.judge_for(paths)
  var rows: List[smoke.Row] = []
  for found in smoke.cases(selected, xsh)? {
    let condition = prompts.luna_condition(found.condition)
    let ready = trial.ready_task(found.task)?
    let cell = trial.Cell(
      task: found.task, judged: ready.judged, digest: ready.digest, condition:, sample: found.sample, out: wanted.out,
      contexts: fp"{paths.bench}/contexts", expected_context: stored.contexts.get(f"{found.condition}")?.sha256, judge:,
    )
    let record = trial.run_trial(cell, .Replay(found.replies), true)?
    let row = smoke.row(found, record)
    rows += [row]
    fp"{wanted.out}/smoke.json".write(smoke.rows_json(rows)?)
    let mark = if row.passed { "ok  " } else { "FAIL" }
    let observed = if row.observed.is_empty() { "-" } else { row.observed.join("/") }
    let detail = if row.passed { "" } else if row.detail.count_chars() > 200 { row.detail[..200] } else { row.detail }
    print f"{mark} {row.task:<20} {row.condition:<12} {row.case:<28} {observed:<18} {detail}"
    io.flush_stdout()
  }
  let failed = [row for row in rows if !row.passed].len()
  print f"{rows.len() - failed} of {rows.len()} smoke controls hold; records: {wanted.out} (synthetic, never scored)"
  exit 1 unless failed == 0
}

proc read_state(live: Run) [fs, error] -> Result[RunState, Error] {
  json.read(live.state)?.require()
}

proc set_aside(out: Path, item: plan.Cell, directory: Path, reason: Str) [fs, time, error] {
  let kept = fp"{out}/discarded/{item.task}/{directory.name()}-{reason}-{time.now() / 1000}"
  kept.parent().mkdir()
  directory.rename(to: kept)
}

proc rerun_spent(out: Path, item: plan.Cell, directory: Path) [fs, error] -> Result[Bool, Error] {
  let discarded = fp"{out}/discarded/{item.task}"
  guard discarded.exists() else {
    return Ok(false)
  }
  let prefix = f"{directory.name()}-unscored-"
  Ok(fs.children(discarded)? |> any { |entry| entry.name.starts_with(prefix) })
}

proc run_cell(live: Run, item: plan.Cell) [fs, io, process, time, error] -> Result[luna.TrialRecord, Error] {
  let ready = live.ready.get(item.task)?
  let cell = trial.Cell(
    ...ready, condition: prompts.luna_condition(item.condition),
    sample: item.sample, out: live.out, contexts: fp"{live.paths.bench}/contexts",
    expected_context: live.plan.contexts.get(f"{item.condition}")?.sha256, judge: live.judge,
  )
  trial.run_trial(cell, .Live(live.author), false)
}

pure last_status(record: luna.TrialRecord) -> Str? {
  if record.attempts.is_empty() { null } else { record.attempts[-1].status }
}

proc stop(live: Run, code: Int, event: List[pyjson.Member], message: Str) [fs, io, time, error] {
  let state = read_state(live)?
  live.state.write_atomic(json.encode(RunState(code:, excluded_in_a_row: state.excluded_in_a_row))?)
  manifest.log_event(live.out, event)
  print $message
  io.flush_stdout()
}

proc work(job: Job) [fs, io, process, time, error] {
  let {live, item, ..} = job
  return when read_state(live)?.code != 0
  let directory = trial.trial_directory(live.out, item.task, item.condition, item.sample)
  let first = match run_cell(live, item) {
    Ok(record) => record
    Err(failure is model.AuthorError) => {
      let lock = fs.lock(fp"{live.state}.lock")?
      stop(live, 3, [manifest.event_name("luna-stop")?, pyjson.Member(key: "provider_stop", value: json.encode(failure.message)?), pyjson.Member(key: "backoff", value: model.backoff_log(live.author.backoff)?)], f"provider unavailable: {failure.message}")
      fs.unlock(lock)
      return
    }
    Err(failure) => {
      return Err(failure)
    }
  }
  var record = first
  if live.rerun_unscored and record.state == .Unscored and !rerun_spent(live.out, item, directory) {
    let lock = fs.lock(fp"{live.state}.lock")?
    print f"{item.order:>3} {item.cell:<44} unscored    rerun once: {last_status(record) ?? "-"}"
    io.flush_stdout()
    fs.unlock(lock)
    set_aside(live.out, item, directory, "unscored")
    record = match run_cell(live, item) {
      Ok(again) => again
      Err(failure is model.AuthorError) => {
        let held = fs.lock(fp"{live.state}.lock")?
        stop(live, 3, [manifest.event_name("luna-stop")?, pyjson.Member(key: "provider_stop", value: json.encode(failure.message)?), pyjson.Member(key: "backoff", value: model.backoff_log(live.author.backoff)?)], f"provider unavailable: {failure.message}")
        fs.unlock(held)
        return
      }
      Err(failure) => {
        return Err(failure)
      }
    }
  }
  let lock = fs.lock(fp"{live.state}.lock")?
  print f"{item.order:>3} {item.cell:<44} {f"{record.state}":<11} {status_list(record)}"
  io.flush_stdout()
  let state = read_state(live)?
  if live.rerun_unscored and record.state == .Unscored {
    let excluded = state.excluded_in_a_row + 1
    live.state.write_atomic(json.encode(RunState(code: state.code, excluded_in_a_row: excluded))?)
    let status = if let found = last_status(record) { json.encode(found)? } else { "null" }
    manifest.log_event(live.out, [manifest.event_name("luna-exclude")?, pyjson.Member(key: "cell", value: json.encode(item.cell)?), pyjson.Member(key: "status", value: status)])
    if excluded >= MAX_EXCLUDED_IN_A_ROW {
      stop(live, 3, [manifest.event_name("luna-stop")?, pyjson.Member(key: "cell", value: json.encode(item.cell)?), pyjson.Member(key: "state", value: json.encode("excluded-in-a-row")?)], f"stopping: {excluded} cells in a row stayed unscored after their rerun; fix the cause before resuming")
    }
    fs.unlock(lock)
    return
  }
  live.state.write_atomic(json.encode(RunState(code: state.code, excluded_in_a_row: 0))?)
  if record.state != .Done {
    stop(live, 3, [manifest.event_name("luna-stop")?, pyjson.Member(key: "cell", value: json.encode(item.cell)?), pyjson.Member(key: "state", value: json.encode(f"{record.state}")?), pyjson.Member(key: "backoff", value: model.backoff_log(live.author.backoff)?)], f"stopping: {item.cell} ended {record.state}; fix the cause, remove its trial directory to retry the cell, then resume")
  }
  fs.unlock(lock)
}

proc luna_key(who: Str) [process, time, error] -> Result[Str, Error] {
  guard vault_has_key() else {
    eprint f"{who} blocked: the vault holds no {KEY_NAME} entry; run vault set {KEY_NAME} first"
    exit 2
  }
  guard let found = model.vault_key("vault", KEY_NAME, time.seconds(VAULT_UNLOCK_S))? else {
    eprint f"{who} blocked: vault get {KEY_NAME} returned no key within {VAULT_UNLOCK_S} s; a locked identity waits for its owner, so unlock it (vault get {KEY_NAME}) and rerun"
    exit 2
  }
  Ok(found)
}

proc vault_has_key() [process, time, error] -> Result[Bool, Error] {
  let listed = run.capture --text --timeout=VAULT_TIMEOUT vault ls
  Ok(listed.status.ok and KEY_NAME in listed.stdout.fields())
}

proc rebuilt_plan(paths: config.Paths, stored: StoredPlan, found: Str) [env, fs, error] -> Result[Str, Error] {
  let names = stored.contexts.keys()
  let xsh_names = [name for name in names if name != "ts"]
  guard xsh_names.len() == 1 else {
    fail "a Luna plan compares one XSH condition with ts"
  }
  let xsh = xsh_names[0].require(prompts.ConditionName)?
  let inputs = plan.read_inputs(paths, stored.split, stored.tasks.keys(), stored.samples, stored.jobs, xsh, plan.stored_route(found)?)?
  plan.luna_plan(inputs, plan.xsh_of(inputs, xsh)?)
}

proc run_luna(paths: config.Paths, wanted: Request, limit: Int?, resume: Bool, retry_infra: Bool) [env, fs, io, process, time, error] {
  let out = wanted.out
  let plan_file = fp"{out}/luna-plan.json"
  let text = if resume {
    let found = plan_file.read_text() ?? { |failure|
      eprint f"Luna trials blocked: {failure.message}"
      exit 2
    }
    let stored = json.decode(found)?.require(StoredPlan) ?? { |failure|
      eprint f"Luna trials blocked: {failure.message}"
      exit 2
    }
    let expected = rebuilt_plan(paths, stored, found) ?? { |failure|
      eprint f"Luna trials blocked: {failure.message}"
      exit 2
    }
    if expected != found {
      eprint "Luna trials blocked: the plan differs from the registered route, task, context, or budget"
      exit 2
    }
    found
  } else {
    if out.exists() {
      let entries = fs.children(out)? |> count()
      if entries > 0 {
        eprint f"{out} is not empty; use a fresh Luna output directory"
        exit 2
      }
    }
    let only = if plan.preregistered(wanted.split) { [] } else { wanted.task }
    let inputs = plan.read_inputs(paths, wanted.split, only, wanted.samples, wanted.jobs, wanted.xsh, wanted.route)?
    let built = plan.luna_plan(inputs, plan.xsh_of(inputs, wanted.xsh)?)?
    out.mkdir()
    plan_file.write(built)
    built
  }
  let stored = json.decode(text)?.require(StoredPlan)?
  let route = plan.stored_route(text)?
  let key = if route == .Luna { luna_key("Luna trials")? } else { "" }
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  let home = env.get("HOME")?
  let caller: model.Caller = match route {
    config.Luna => .Pi(model.PiCaller(pi: fp"{home}/.local/bin/pi", agent_dir: model.luna_agent_dir(fp"{out}/luna-agent")?, key:))
    config.MuseEmber => .Muse
  }
  let selected = plan.luna_tasks(fp"{paths.bench}/tasks", stored.split, stored.tasks.keys())?
  var ready: Map[trial.Ready] = {}
  for task in selected {
    let found = trial.ready_task(task)?
    guard found.digest == stored.tasks.get(task.id)? else {
      fail f"{task.id} changed since the plan was written"
    }
    ready[task.id] = found
  }
  let rerun_unscored = stored.split != .Dev
  var pending: List[plan.Cell] = []
  for item in stored.schedule {
    continue when ! wanted.task.is_empty() and item.task not in wanted.task
    let directory = trial.trial_directory(out, item.task, item.condition, item.sample)
    var record = trial.load(fp"{directory}/trial.json")?
    if let found = record {
      if retry_infra and found.state == .InfraError {
        set_aside(out, item, directory, "infra")
        record = null
      }
    }
    if let found = record {
      continue when found.state == .Done
      if rerun_unscored and found.state == .Unscored {
        continue when rerun_spent(out, item, directory)
        set_aside(out, item, directory, "unscored")
      }
    }
    pending += [item]
    if let most = limit {
      break when pending.len() >= most
    }
  }
  let budget = stored.budget
  let wanted_route = model.requested(route)
  let banner = match route {
    config.Luna => "Luna Medium live run"
    config.MuseEmber => "muse-ember exploratory live run (muse exec)"
  }
  print f"{banner} in {out}: requested {wanted_route.provider ?? ""}/{wanted_route.model ?? ""} at {wanted_route.reasoning ?? ""}; at most {budget.programs} programs, {budget.output_tokens_per_call} output tokens and {budget.author_seconds_per_call} s per author call. Every author call is billable; only complete attested pairs score in luna-report."
  io.flush_stdout()
  tempdir scratch {
    let shared = model.new_backoff(fp"{scratch}/backoff.json", BACKOFF_BUDGET_S)?
    let state = fp"{scratch}/run.json"
    state.write(json.encode(RunState(code: 0, excluded_in_a_row: 0))?)
    let author = trial.LiveAuthor(caller:, backoff: shared)
    let live = Run(out:, paths:, plan: stored, ready:, judge: trial.judge_for(paths), author:, rerun_unscored:, state:)
    let task_names = stored.tasks.keys() |> sort()
    manifest.log_event(out, [manifest.event_name("luna-start")?, pyjson.Member(key: "tasks", value: pyjson.array([json.encode(name)? for name in task_names])), pyjson.Member(key: "pending", value: f"{pending.len()}")])
    let jobs = [Job(live:, item:) for item in pending]
    let _ = jobs |> par-map(jobs: stored.jobs) { |job|
      work(job)
      job.item.order
    }
    let code = read_state(live)?.code
    exit code unless code == 0
    manifest.log_event(out, [manifest.event_name("luna-finish")?, pyjson.Member(key: "ran", value: f"{pending.len()}")])
  }?
  if pending.is_empty() {
    print f"no Luna cells pending: every scheduled cell already has a record; score them with luna-report --out {out}"
  } else {
    print f"all {pending.len()} Luna cells done; score them with luna-report --out {out}"
  }
}

proc task_split(command: Str, split: Str) [io, error] -> tasks.Split {
  split.require(tasks.Split) ?? { |_|
    usage_error(command, f"argument --split: invalid choice: '{split}' (choose from {SPLITS})")
    exit 2
  }
}

proc show_prompt(paths: config.Paths, options: PromptOptions) [env, fs, io, process, time, error] {
  let split = task_split("prompt", options.split)
  guard let task_id = options.task.get(0) else {
    usage_error("prompt", "the following arguments are required: --task")
    exit 2
  }
  guard let condition = options.condition else {
    usage_error("prompt", "the following arguments are required: --condition")
    exit 2
  }
  let name = condition.require(prompts.ConditionName) ?? { |_|
    usage_error("prompt", f"argument --condition: invalid choice: '{condition}'")
    exit 2
  }
  let task = tasks.load(fp"{paths.bench}/tasks", split, [task_id])?[0]
  let text = prompts.prompt_for(task, prompts.condition(name), fp"{paths.bench}/contexts", trial.judge_for(paths).toolchain)?
  io.write_stdout(text)
}

proc verify_guide(paths: config.Paths, context: Str) [env, fs, io, process, time, error] {
  if context not in prompts.authored_guides() {
    let choices = [f"'{guide}'" for guide in prompts.authored_guides()].join(", ")
    usage_error("verify-guide", f"argument context: invalid choice: '{context}' (choose from {choices})")
  }
  let ready = try {
    plan.verify_toolchain(paths.toolchain, config.native_arch()?)
    plan.image_id(config.XSH_IMAGE)?
  }
  if let Err(unavailable) = ready {
    eprint f"guide verification blocked: {unavailable.message}"
    exit 2
  }
  let results = guidecheck.verify(fp"{paths.bench}/contexts", paths.runs, trial.judge_for(paths).toolchain, context)?
  for result in results {
    let mark = if result.ok { "ok  " } else { "FAIL" }
    print f"{mark} {result.name:<40} {result.detail}"
  }
  let failed = [result for result in results if !result.ok].len()
  print f"{results.len() - failed} of {results.len()} guide checks hold"
  exit 1 unless failed == 0
}

pure sorted_names(entries: List[FsEntry]) -> List[Str] {
  entries |> map .name |> sort()
}

proc failures(options: FailureOptions) [fs, io, error] {
  let out = fp"{options.out}".resolve()?
  let trials = fp"{out}/trials"
  return when !trials.exists() or !trials.is_dir()
  for task in sorted_names(fs.children(trials)?.collect()) {
    let task_dir = fp"{trials}/{task}"
    continue unless task_dir.is_dir()
    for cell in sorted_names(fs.children(task_dir)?.collect()) {
      let file = fp"{task_dir}/{cell}/trial.json"
      guard let record = trial.load(file)? else {
        continue
      }
      for attempt in record.attempts {
        continue when attempt.status == "correct"
        continue when !options.condition.is_empty() and record.condition not in options.condition
        print f"## {record.task}/{record.condition}/{record.sample}/{attempt.index} {attempt.status}"
        print f"detail: {attempt.detail}"
        if let feedback = attempt.feedback {
          if !feedback.is_empty() {
            print "feedback:"
            print $feedback
          }
        }
        if let code_file = attempt.code_file {
          if !code_file.is_empty() {
            print f"\x60\x60\x60\n{fp"{task_dir}/{cell}/{code_file}".read_text()?}\x60\x60\x60"
          }
        }
        print ""
      }
    }
  }
}

proc main(...argv: List[Str]) [env, fs, io, process, time, error] {
  guard let command = argv.get(0) else {
    eprint "usage: codemode.xsh -- {references,judges,isolation,verify-guide,prompt,failures,report,taxonomy-draft,feedback-replay,context,measure-contexts,trials,sessions,luna-plan,luna-smoke,luna-trials} ..."
    exit 2
  }
  let paths = config.paths(process.script_path()?.resolve()?.parent())?
  match command {
    "references" => {
      let options: ReferenceOptions = cli.parse(argv[1..], {
        split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        arm: {form: "--arm ARM", repeated: true},
      })?
      let arms: List[luna.Arm] = collect {
        for arm in options.arm {
          yield arm.require(luna.Arm) ?? { |_|
            usage_error(command, f"argument --arm: invalid choice: '{arm}' (choose from 'xsh', 'ts')")
            exit 2
          }
        }
      }
      let wanted: List[luna.Arm] = if arms.is_empty() { [.Xsh, .Ts] } else { arms }
      exit 1 unless qualify.references(paths, trial.judge_for(paths), task_split(command, options.split), options.task, wanted)
    }
    "judges" => {
      let options: TaskOptions = cli.parse(argv[1..], {
        split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
      })?
      exit 1 unless qualify.judges(paths, trial.judge_for(paths), task_split(command, options.split), options.task)
    }
    "isolation" => {
      let options: IsolationOptions = cli.parse(argv[1..], {task: {form: "--task ID", default: "dev-audit-errors"}})?
      qualify.isolation(paths, trial.judge_for(paths), options.task)
    }
    "verify-guide" => {
      let options: GuideOptions = cli.parse(argv[1..], {context: {form: "CONTEXT"}})?
      verify_guide(paths, options.context)
    }
    "prompt" => {
      let options: PromptOptions = cli.parse(argv[1..], {
        split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        condition: {form: "--condition NAME"},
      })?
      show_prompt(paths, options)
    }
    "failures" => {
      let options: FailureOptions = cli.parse(argv[1..], {out: {form: "OUT"}, condition: {form: "--condition NAME", repeated: true}})?
      failures(options)
    }
    "trials" => {
      let options: TrialsOptions = cli.parse(argv[1..], {
        out: {form: "--out DIR"}, split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        phase: {form: "--phase NAME", default: "dev"}, condition: {form: "--condition NAME", repeated: true},
        samples: {form: "--samples N", kind: "Int", default: 2}, seed: {form: "--seed N", kind: "Int", default: 20261121},
        jobs: {form: "--jobs N", kind: "Int", default: 2}, limit: {form: "--limit N", kind: "Int"},
        resume: {form: "--resume", default: false}, retry_infra: {form: "--retry-infra", default: false},
        only_sample: {form: "--only-sample N", kind: "Int"},
      })?
      let stopped = pilot.run_cells(paths, trials_request(options)?)?
      exit stopped unless stopped == 0
    }
    "sessions" => {
      let options: SessionsOptions = cli.parse(argv[1..], {
        out: {form: "--out DIR"}, split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        condition: {form: "--condition NAME", repeated: true}, samples: {form: "--samples N", kind: "Int", default: 1},
        seed: {form: "--seed N", kind: "Int", default: 20261121}, resume: {form: "--resume", default: false},
      })?
      let stopped = session.run_sessions(paths, sessions_request(options)?)?
      exit stopped unless stopped == 0
    }
    "report" => {
      let options: ReportOptions = cli.parse(argv[1..], {
        runs: {form: "...RUN"}, taxonomy: {form: "--taxonomy FILE", repeated: true}, thresholds: {form: "--thresholds FILE"},
      })?
      if options.runs.is_empty() {
        usage_error(command, "the following arguments are required: runs")
      }
      let runs: List[Path] = collect {
        for name in options.runs {
          yield fp"{name}".resolve()?
        }
      }
      let thresholds: Path? = if let file = options.thresholds { fp"{file}" } else { null }
      io.write_stdout(report.render(runs, [fp"{file}" for file in options.taxonomy], thresholds)?)
    }
    "feedback-replay" => {
      let options: FeedbackOptions = cli.parse(argv[1..], {
        cases: {form: "--cases DIR"}, variant: {form: "--variant NAME", repeated: true},
        samples: {form: "--samples N", kind: "Int", default: 2}, jobs: {form: "--jobs N", kind: "Int", default: 6},
        out: {form: "--out DIR"},
      })?
      if options.variant.is_empty() {
        usage_error(command, "the following arguments are required: --variant")
      }
      guard let cases = options.cases else {
        usage_error(command, "the following arguments are required: --cases")
        exit 2
      }
      guard let target = options.out else {
        usage_error(command, "the following arguments are required: --out")
        exit 2
      }
      let out = fp"{target}"
      let caller: model.Caller = .Pi(model.PiCaller(
        pi: fp"{env.get("HOME")?}/.local/bin/pi", agent_dir: model.luna_agent_dir(fp"{out}/luna-agent")?, key: luna_key("feedback replay")?,
      ))
      feedback_replay.replay_all(paths, feedback_replay.Request(cases: fp"{cases}", variants: options.variant, samples: options.samples, jobs: options.jobs, out:), caller)?
    }
    "taxonomy-draft" => {
      let options: DraftOptions = cli.parse(argv[1..], {out: {form: "OUT"}})?
      io.write_stdout(report.taxonomy_draft(fp"{options.out}".resolve()?)?)
    }
    "context" => {
      let options: ContextOptions = cli.parse(argv[1..], {write: {form: "--write", default: false}})?
      context_command(paths, options.write)
    }
    "measure-contexts" => {
      let options: MeasureOptions = cli.parse(argv[1..], {context: {form: "...CONTEXT"}})?
      if options.context.is_empty() {
        usage_error(command, "the following arguments are required: context")
      }
      pilot.measure_contexts(paths, options.context)
    }
    "luna-plan" => {
      let options: PlanOptions = cli.parse(argv[1..], {
        out: {form: "--out DIR"}, split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        samples: {form: "--samples N", kind: "Int", default: 1}, jobs: {form: "--jobs N", kind: "Int", default: 1},
        xsh: {form: "--xsh NAME", default: "xsh-luna"}, route: {form: "--route ROUTE", default: "luna"},
      })?
      plan_luna(paths, request(command, options)?)
    }
    "luna-smoke" => {
      let options: PlanOptions = cli.parse(argv[1..], {
        out: {form: "--out DIR"}, split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        samples: {form: "--samples N", kind: "Int", default: 1}, jobs: {form: "--jobs N", kind: "Int", default: 1},
        xsh: {form: "--xsh NAME", default: "xsh-luna"}, route: {form: "--route ROUTE", default: "luna"},
      })?
      smoke_luna(paths, request(command, options)?)
    }
    "luna-trials" => {
      let options: TrialOptions = cli.parse(argv[1..], {
        out: {form: "--out DIR"}, split: {form: "--split SPLIT", default: "dev"}, task: {form: "--task ID", repeated: true},
        samples: {form: "--samples N", kind: "Int", default: 1}, jobs: {form: "--jobs N", kind: "Int", default: 1},
        xsh: {form: "--xsh NAME", default: "xsh-luna"}, route: {form: "--route ROUTE", default: "luna"}, limit: {form: "--limit N", kind: "Int"},
        resume: {form: "--resume", default: false}, retry_infra: {form: "--retry-infra", default: false},
      })?
      let wanted = request(command, PlanOptions(
        out: options.out, split: options.split, task: options.task, samples: options.samples, jobs: options.jobs, xsh: options.xsh,
        route: options.route,
      ))?
      run_luna(paths, wanted, options.limit, options.resume, options.retry_infra)
    }
    else => {
      eprint f"codemode.xsh: unknown command {command}"
      exit 2
    }
  }
}
