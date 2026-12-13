use svc

let pipeline = args[0]
let graph = svc.jobs_graph(pipeline)?

var ids: List[Str] = []
for job in graph.jobs {
  ids += [job.id]
}

for job in graph.jobs {
  for need in job.needs {
    if need not in ids {
      eprint f"invalid graph: missing job {need}"
      exit 2
    }
  }
}

var placed: List[Str] = []
for pass in range(graph.jobs.len()) {
  var best: Str? = null
  for job in graph.jobs {
    if job.id not in placed {
      var ready = true
      for need in job.needs {
        if need not in placed {
          ready = false
        }
      }
      if ready {
        if best == null {
          best = job.id
        } else if job.id < best {
          best = job.id
        }
      }
    }
  }
  if best == null {
    eprint "invalid graph: dependency cycle"
    exit 2
  }
  placed += [best]
}

var statuses: Map[Str] = {}
var all_ok = true

for id in placed {
  var status = "skipped"
  var ready = true
  for job in graph.jobs {
    if job.id == id {
      for need in job.needs {
        let need_status = statuses.get(need)?
        if need_status != "succeeded" {
          ready = false
        }
      }
    }
  }

  if ready {
    status = "failed"
    let started = svc.jobs_trigger(id)
    match started {
      Ok(run) => {
        let finished = svc.jobs_wait(run.run_id)
        match finished {
          Ok(result) => {
            if result.state == "succeeded" {
              status = "succeeded"
            }
          }
          Err(_) => {}
        }
      }
      Err(_) => {}
    }
  }

  statuses[id] = status
  print f"{id} {status}"
  if status != "succeeded" {
    all_ok = false
  }
}

exit 4 unless all_ok
