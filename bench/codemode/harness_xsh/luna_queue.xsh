##! Luna's resumable cell queue, shared stop state, and single unscored rerun.

use config
use evaluate
use luna
use manifest
use model
use plan
use prompts
use pyjson
use trial

const MAX_EXCLUDED_IN_A_ROW = 3

## A condition's pinned aid and its expected digest.
export type Pin = {file: Str, sha256: Str}

## What every cell of a live run shares.
export type Run = {out: Path, paths: config.Paths, contexts: Map[Pin], ready: Map[trial.Ready], judge: evaluate.Judge, author: trial.LiveAuthor, rerun_unscored: Bool, state: Path}

# The outcome shared by the cells of a live run: the exit status and how many cells in a row stayed unscored.
type RunState = {code: Int, excluded_in_a_row: Int}

type Job = {live: Run, item: plan.Cell}

pure status_list(record: luna.TrialRecord) -> Str {
  "[" + [f"'{attempt.status}'" for attempt in record.attempts].join(", ") + "]"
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
    expected_context: live.contexts.get(f"{item.condition}")?.sha256, judge: live.judge,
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

## Apply the task filter and limit to pending cells, reserving at most one unscored rerun across resumes.
export proc pending_cells(
  out: Path, schedule: List[plan.Cell], only: List[Str], limit: Int?, retry_infra: Bool, rerun_unscored: Bool,
) [fs, time, error] -> Result[List[plan.Cell], Error] {
  var pending: List[plan.Cell] = []
  for item in schedule {
    continue when ! only.is_empty() and item.task not in only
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
  Ok(pending)
}

## Run a prepared queue with one shared stop state. A stopped worker prevents later jobs from starting cells.
export proc run_pending(live: Run, pending: List[plan.Cell], workers: Int) [fs, io, process, time, error] -> Result[Int, Error] {
  live.state.write(json.encode(RunState(code: 0, excluded_in_a_row: 0))?)
  let jobs = [Job(live:, item:) for item in pending]
  let _ = jobs |> par-map(jobs: workers) { |job|
    work(job)
    job.item.order
  }
  Ok(read_state(live)?.code)
}
