##! The trials and measure-contexts commands: a matrix of scored trials on the pilot route, which asks
##! the HY4 model through pi, and one unscored call per context to measure its input tokens.

use config
use evaluate
use luna
use manifest
use model
use plan
use prompts
use pyjson
use pytext
use tasks
use trial

const BACKOFF_BUDGET_S = 7200
const INSTRUCTION = "Reply with only the word OK."
const NO_CONTEXT = "none"

## What a trials command asks for, its options parsed.
export type Request = {
  out: Path,
  split: tasks.Split,
  task: List[Str],
  phase: Str,
  conditions: List[prompts.ConditionName],
  samples: Int,
  seed: Int,
  jobs: Int,
  limit: Int?,
  resume: Bool,
  retry_infra: Bool,
  only_sample: Int?,
}

type RunState = {stopped: Str?}

type Run = {
  out: Path,
  paths: config.Paths,
  loaded: manifest.Manifest,
  ready: Map[trial.Ready],
  judge: evaluate.Judge,
  author: trial.PilotAuthor,
  state: Path,
}

type Job = {live: Run, item: plan.Cell}

type Measure = {context: Str, bytes: Int, input: Int?, cache_read: Int?, error: Str?, context_tokens: Int?}

pure status_list(record: luna.TrialRecord) -> Str {
  "[" + [f"'{attempt.status}'" for attempt in record.attempts].join(", ") + "]"
}

proc read_state(live: Run) [fs, error] -> Result[RunState, Error] {
  json.read(live.state)?.require()
}

proc set_aside(out: Path, item: plan.Cell, directory: Path) [fs, time, error] {
  let kept = fp"{out}/discarded/{item.task}/{directory.name()}-infra-{time.now() / 1000}"
  kept.parent().mkdir()
  directory.rename(to: kept)
}

proc pending_cells(request: Request, loaded: manifest.Manifest) [fs, time, error] -> Result[List[plan.Cell], Error] {
  var pending: List[plan.Cell] = []
  for item in loaded.schedule {
    if let most = request.limit {
      break when pending.len() >= most
    }
    continue when request.resume and !request.task.is_empty() and item.task not in request.task
    if let sample = request.only_sample {
      continue when request.resume and item.sample != sample
    }
    let directory = trial.trial_directory(request.out, item.task, item.condition, item.sample)
    if let found = trial.load(fp"{directory}/trial.json")? {
      continue when found.state == .Done
      if found.state == .InfraError {
        continue unless request.retry_infra
        set_aside(request.out, item, directory)
      }
    }
    pending += [item]
  }
  Ok(pending)
}

proc work(job: Job) [fs, io, process, time, error] {
  let {live, item, ..} = job
  return when read_state(live)?.stopped != null
  let ready = live.ready.get(item.task)?
  let pin = live.loaded.contexts.get(f"{item.condition}")?
  let cell = trial.Cell(
    ...ready, condition: prompts.condition(item.condition), sample: item.sample, out: live.out,
    contexts: fp"{live.paths.bench}/contexts", expected_context: if let found = pin { found.sha256 } else { null }, judge: live.judge,
  )
  match trial.run_trial(cell, .Pilot(live.author), false) {
    Ok(record) => {
      print f"{item.order:>3} {item.cell:<44} {f"{record.state}":<11} {status_list(record)}"
      io.flush_stdout()
    }
    Err(failure is model.AuthorError) => {
      let lock = fs.lock(fp"{live.state}.lock")?
      live.state.write_atomic(json.encode(RunState(failure.message))?)
      print f"provider unavailable: {failure.message}"
      io.flush_stdout()
      fs.unlock(lock)
    }
    Err(failure) => {
      return Err(failure)
    }
  }
}

## codemode.run_cells: runs or resumes the matrix. Exit status 3 means the provider stayed unavailable past the backoff.
export proc run_cells(paths: config.Paths, request: Request) [env, fs, io, process, time, error] -> Result[Int, Error] {
  let out = request.out
  let home = env.get("HOME")?
  let pi = fp"{home}/.local/bin/pi"
  let selected = if request.resume { [] } else { tasks.load(fp"{paths.bench}/tasks", request.split, request.task)? }
  let loaded = if request.resume {
    manifest.load(out)?
  } else {
    manifest.create(paths, out, manifest.Matrix(
      phase: request.phase, split: request.split, tasks: selected, conditions: request.conditions, samples: request.samples,
      seed: request.seed, jobs: request.jobs,
    ), pi)?
  }
  let arch = config.native_arch()?
  plan.verify_toolchain(paths.toolchain, arch)
  plan.verify_images(arch)
  let wanted = tasks.load(fp"{paths.bench}/tasks", loaded.split, loaded.tasks.keys() |> sort())?
  var ready: Map[trial.Ready] = {}
  for task in wanted {
    let found = trial.ready_task(task)?
    guard found.digest == loaded.tasks.get(task.id)? else {
      fail f"{task.id} changed since the manifest was written"
    }
    ready[task.id] = found
  }
  let pending = pending_cells(request, loaded)?
  let root = paths.bench.parent().parent()
  manifest.log_event(out, [
    manifest.event_name("start")?,
    pyjson.Member(key: "pending", value: f"{pending.len()}"),
    pyjson.Member(key: "jobs", value: f"{request.jobs}"),
    pyjson.Member(key: "resume", value: json.encode(request.resume)?),
    pyjson.Member(key: "retry_infra", value: json.encode(request.retry_infra)?),
    pyjson.Member(key: "harness", value: pyjson.object(manifest.harness_revision(root)?)?),
  ])
  let stopped = tempdir scratch {
    let shared = model.new_backoff(fp"{scratch}/backoff.json", BACKOFF_BUDGET_S)?
    let state = fp"{scratch}/run.json"
    state.write(json.encode(RunState(null))?)
    let live = Run(out:, paths:, loaded:, ready:, judge: trial.judge_for(paths), author: trial.PilotAuthor(pi:, backoff: shared), state:)
    let jobs = [Job(live:, item:) for item in pending]
    let _ = jobs |> par-map(jobs: request.jobs) { |job|
      work(job)
      job.item.order
    }
    let provider_stop = read_state(live)?.stopped
    manifest.log_event(out, [
      manifest.event_name("stop")?,
      pyjson.Member(key: "provider_stop", value: if let reason = provider_stop { json.encode(reason)? } else { "null" }),
      pyjson.Member(key: "backoff", value: model.backoff_log(shared)?),
    ])
    provider_stop
  }?
  Ok(if stopped == null { 0 } else { 3 })
}

pure number_json(value: Int?) -> Result[Str, Error] {
  if let found = value { json.encode(found) } else { Ok("null") }
}

pure measure_json(row: Measure) -> Result[Str, Error] {
  pyjson.object([
    pyjson.Member(key: "context", value: json.encode(row.context)?),
    pyjson.Member(key: "bytes", value: json.encode(row.bytes)?),
    pyjson.Member(key: "input", value: number_json(row.input)?),
    pyjson.Member(key: "cache_read", value: number_json(row.cache_read)?),
    pyjson.Member(key: "error", value: if let reason = row.error { json.encode(reason)? } else { "null" }),
    pyjson.Member(key: "context_tokens", value: number_json(row.context_tokens)?),
  ])
}

pure shown(value: Int?) -> Str {
  if let found = value { f"{found}" } else { "None" }
}

## codemode.measure_contexts: one unscored call per context, and one with none, to measure each context's input tokens.
export proc measure_contexts(paths: config.Paths, names: List[Str]) [env, fs, io, process, time, error] {
  let home = env.get("HOME")?
  let pi = fp"{home}/.local/bin/pi"
  let stamp = time.format(time.now() * 1000000, "%Y%m%dT%H%M%S")?
  let out = fp"{paths.runs}/measure/{stamp}"
  out.mkdir()
  var texts: Map[Str] = {}
  texts[NO_CONTEXT] = ""
  var order = [NO_CONTEXT]
  for name in names {
    texts[name] = fp"{paths.bench}/contexts/{name}".read_text()?
    order += [name] when name not in order
  }
  var asked: Map[model.Reply] = {}
  for name in order {
    let text = texts.get(name)?
    let prompt = if text.is_empty() { INSTRUCTION + "\n" } else { f"{pytext.rstrip(text)}\n\n{INSTRUCTION}\n" }
    asked[name] = model.ask_pilot(pi, prompt, out, fp"{out}/{name}.events.jsonl")?
  }
  let base = asked.get(NO_CONTEXT)?.usage.input
  let rows: List[Measure] = collect {
    for name in order {
      let reply = asked.get(name)?
      let input = reply.usage.input
      let tokens = if input == null or base == null { null } else { input - base }
      let row = Measure(
        context: name,
        bytes: texts.get(name)?.byte_len(),
        input:,
        cache_read: reply.usage.cache_read,
        error: reply.error,
        context_tokens: tokens,
      )
      yield row
      print f"{row.context:<14} {row.bytes:>7} bytes  input {shown(row.input)}  context tokens {shown(row.context_tokens)}"
    }
  }
  let encoded = pyjson.array([measure_json(row)? for row in rows])
  fp"{out}/measure.json".write(pyjson.indented(encoded)?)
  print f"records: {out}"
}
