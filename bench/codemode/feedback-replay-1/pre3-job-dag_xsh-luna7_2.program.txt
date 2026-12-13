use svc

cli main(pipeline: Str) {
  let graph = svc.jobs_graph(pipeline)?

  var ids: Map[Bool] = {}
  var deps: Map[List[Str]] = {}

  for job in graph.jobs {
    ids[job.id] = true
    deps[job.id] = job.needs
  }

  for job in graph.jobs {
    for need in job.needs {
      if need not in ids {
        eprint "invalid job graph: missing dependency"
        exit 2
      }
    }
  }

  let sorted_jobs = graph.jobs |> sort-by .id
  var placed: Map[Bool] = {}
  var order: List[Str] = []

  for i in range(graph.jobs.len()) {
    var candidate: Str? = null

    for job in sorted_jobs {
      if candidate == null and job.id not in placed {
        let ready = job.needs |> all { |need| need in placed }
        if ready {
          candidate = job.id
        }
      }
    }

    if candidate == null {
      eprint "invalid job graph: dependency cycle"
      exit 2
    }

    if candidate != null {
      let id = candidate
      placed[id] = true
      order += [id]
    }
  }

  var statuses: Map[Str] = {}
  var all_ok = true

  for id in order {
    let needs = deps.get(id)?
    var blocked = false

    for need in needs {
      if statuses.get(need)? != "succeeded" {
        blocked = true
      }
    }

    var status = "skipped"

    if !blocked {
      let started = svc.jobs_trigger(id)

      match started {
        Ok(run) => {
          let finished = svc.jobs_wait(run.run_id)
          match finished {
            Ok(done) => {
              if done.state == "succeeded" {
                status = "succeeded"
              } else {
                status = "failed"
              }
            }
            Err(_) => status = "failed"
          }
        }
        Err(_) => status = "failed"
      }
    }

    statuses[id] = status
    print f"{id} {status}"

    if status != "succeeded" {
      all_ok = false
    }
  }

  exit 4 unless all_ok
}
