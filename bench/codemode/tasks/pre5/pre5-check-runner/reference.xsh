type Check = {id: Str, command: Str, timeout_ms: Int, needs: List[Str]}
type Plan = {parallel: Int, checks: List[Check]}
type Report = {id: Str, status: Str}

if args.len() != 1 {
  eprint "usage: main.xsh PLAN"
  exit 2
}

let input = fp"{args[0]}"
let decoded = json.decode(input.read_text()?)
if decoded is Err(_) {
  eprint "invalid JSON in plan"
  exit 2
}
let plan = decoded?.require(Plan)?

var states: Map[Str] = {}
for check in plan.checks {
  states[check.id] = "pending"
}
for check in plan.checks {
  for dependency in check.needs {
    if (states.get(dependency) ?? "") == "" {
      eprint f"unknown dependency for {check.id}: {dependency}"
      exit 2
    }
  }
}

let launch = r"""
cd /work || exit 1
(
  report=$3
  delay=$(printf '%d.%03d' "$(($1 / 1000))" "$(($1 % 1000))")

  /bin/sh -c "$2" 2>/dev/null &
  child=$!

  (
    sleeper=
    trap '
      if [ -n "$sleeper" ]; then
        kill -TERM "$sleeper" 2>/dev/null
        wait "$sleeper" 2>/dev/null
      fi
      exit 0
    ' TERM

    sleep "$delay" &
    sleeper=$!
    wait "$sleeper" || exit 0
    trap - TERM

    # Only the first side to claim this directory acts on the child.
    if mkdir "$report.claim" 2>/dev/null; then
      if kill -KILL "$child" 2>/dev/null; then
        : >"$report.killed"
      fi
    fi
  ) &
  watchdog=$!

  wait "$child"
  code=$?
  if mkdir "$report.claim" 2>/dev/null; then
    kill -TERM "$watchdog" 2>/dev/null
  fi
  wait "$watchdog" 2>/dev/null

  if [ "$code" -eq 0 ]; then
    state=passed
  elif [ "$code" -eq 137 ] && [ -f "$report.killed" ]; then
    state=timed_out
  else
    state=failed
  fi
  printf '%s' "$state" >"$report.tmp" && mv "$report.tmp" "$report"
) </dev/null >/dev/null 2>&1 &
"""

var exit_code = 0
tempdir scratch {
  var active: List[Int] = []
  var unfinished = plan.checks.len()

  while unfinished > 0 {
    var still_running: List[Int] = []
    for i in active {
      let report = scratch / f"{i}"
      if report.exists()? {
        let check = plan.checks[i]
        states[check.id] = report.read_text()?
        unfinished -= 1
      } else {
        still_running += [i]
      }
    }
    active = still_running

    for i in range(plan.checks.len()) {
      let check = plan.checks[i]
      continue if states.get(check.id)? != "pending"

      var ready = true
      var blocked = false
      for dependency in check.needs {
        let state = states.get(dependency)?
        if state != "passed" {
          ready = false
          if state != "pending" and state != "running" {
            blocked = true
          }
        }
      }

      if blocked {
        states[check.id] = "skipped"
        unfinished -= 1
      } else if ready and active.len() < plan.parallel {
        let report = scratch / f"{i}"
        let milliseconds = f"{check.timeout_ms}"
        let command = check.command
        run /bin/sh -c $launch check-launcher $milliseconds $command $report
        states[check.id] = "running"
        active += [i]
      }
    }

    if unfinished > 0 and !active.is_empty() {
      time.sleep(1ms)?
    }
  }

  var reports: List[Report] = []
  for check in plan.checks {
    let status = states.get(check.id)?
    reports += [Report(id: check.id, status: status)]
    if status != "passed" {
      exit_code = 4
    }
  }
  print (json.encode(reports)?)
}
exit exit_code
