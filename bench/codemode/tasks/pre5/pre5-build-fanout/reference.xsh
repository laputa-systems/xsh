use svc

type LiveBuild = {target: Str, job: Str}
type Row = {target: Str, status: Str, polls: Int}

let limit = args[0] as Int
let budget = args[1] as Int
let stop_mode = args[2] == "stop"
let targets = args[3..]

var seen: Map[Bool] = {}
for target in targets {
  if seen.get(target) ?? false {
    eprint f"duplicate target: {target}"
    exit 2
  }
  seen[target] = true
}

var outcomes: Map[Str] = {}
var polls: Map[Int] = {}
var live: List[LiveBuild] = []
var cursor = 0
var stopped = false

while cursor < targets.len() or !live.is_empty() {
  while cursor < targets.len() and live.len() < limit {
    let target = targets[cursor]
    let started = svc.builds_start(target)?
    live += [LiveBuild(target: target, job: started.job)]
    cursor += 1
  }

  var survivors: List[LiveBuild] = []
  for build in live {
    let target = build.target
    let attempts = (polls.get(target) ?? 0) + 1
    polls[target] = attempts

    let reply = svc.builds_poll(build.job)
    let state = match reply {
      Ok(value) => value.state
      Err(svc.ServiceError.Failed {..}) => "failed"
      Err(_) => {
        let value = reply?
        value.state
      }
    }

    if state == "passed" {
      outcomes[target] = "passed"
      continue
    }
    if state == "running" and attempts < budget {
      survivors += [build]
      continue
    }

    if state == "running" {
      let _canceled = svc.builds_cancel(build.job)?
      outcomes[target] = "exhausted"
    } else {
      outcomes[target] = "failed"
    }
    if stop_mode {
      stopped = true
      break
    }
  }

  if stopped {
    for build in live {
      if (outcomes.get(build.target) ?? "") == "" {
        let _canceled = svc.builds_cancel(build.job)?
        outcomes[build.target] = "canceled"
      }
    }
    break
  }

  live = survivors
}

var rows: List[Row] = []
var all_passed = true
let sorted_targets = targets |> sort()
for target in sorted_targets {
  let outcome = outcomes.get(target) ?? "skipped"
  rows += [Row(target: target, status: outcome, polls: polls.get(target) ?? 0)]
  if outcome != "passed" {
    all_passed = false
  }
}

print (json.encode({results: rows})?)
exit 5 unless all_passed
