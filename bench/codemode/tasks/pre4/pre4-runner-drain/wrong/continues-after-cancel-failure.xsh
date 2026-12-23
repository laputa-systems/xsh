use svc

type Stop = {stage: Str, job: Str?, kind: Str}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    else => "Failed"
  }
}

if args.len() != 1 {
  eprint "usage: runner-drain RUNNER"
  exit 2
}

let runner = args[0]
var polls = 0
var cancelled: List[Str] = []
var removed = false
var stopped: Stop? = null

match svc.runner_pause(runner) {
  Ok(_) => {}
  Err(error) => stopped = Stop(stage: "pause", job: null, kind: kind_of(error))
}

if stopped == null {
  var last: List[svc.Job] = []
  while polls < 4 {
    polls += 1
    match svc.jobs_list(runner) {
      Ok(page) => {
        last = page
        let running = [job for job in last if job.state == "running"]
        if running.is_empty() {
          break
        }
      }
      Err(error) => {
        stopped = Stop(stage: "list", job: null, kind: kind_of(error))
        break
      }
    }
  }

  if stopped == null {
    let targets = [job.id for job in last if job.state == "running" or job.state == "queued"]
    for job_id in targets |> unique-by . |> sort() {
      match svc.jobs_cancel(job_id) {
        Ok(_) => cancelled += [job_id]
        Err(error) => {
          if stopped == null {
            stopped = Stop(stage: "cancel", job: job_id, kind: kind_of(error))
          }
        }
      }
    }
  }

  if stopped == null {
    match svc.runner_remove(runner) {
      Ok(_) => removed = true
      Err(error) => stopped = Stop(stage: "remove", job: null, kind: kind_of(error))
    }
  }
}

print (json.encode({polls: polls, cancelled: cancelled, removed: removed, stopped: stopped})?)
if stopped != null {
  exit 5
}
