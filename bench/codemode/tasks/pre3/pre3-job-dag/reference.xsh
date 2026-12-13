use svc

type Job = {id: Str, needs: List[Str]}

proc run_job(id: Str) -> Str {
  let started = match svc.jobs_trigger(id) {
    Ok(found) => found
    Err(_) => {
      return "failed"
    }
  }

  match svc.jobs_wait(started.run_id) {
    Ok(finished) => if finished.state == "succeeded" { "succeeded" } else { "failed" }
    Err(_) => "failed"
  }
}

let pipeline = args[0]
let graph = svc.jobs_graph(pipeline)?
let ids = [job.id for job in graph.jobs]
let unknown = graph.jobs |> any { |job| job.needs |> any { |need| need not in ids } }
if unknown {
  eprint "a job needs an id that no job has"
  exit 2
}

var remaining = graph.jobs
var taken: List[Str] = []
var order: List[Job] = []
while ! remaining.is_empty() {
  let ready = remaining
    |> where { |job| job.needs |> all { |need| need in taken } }
    |> sort-by .id
  if ready.is_empty() {
    eprint "the jobs depend on each other in a cycle"
    exit 2
  }

  let next = ready[0]
  order += [next]
  taken += [next.id]
  remaining = remaining |> where { |job| job.id != next.id }
}

var status: Map[Str] = {}
for job in order {
  let blocked = job.needs |> any { |need| (status.get(need) ?? "") != "succeeded" }
  status[job.id] = if blocked { "skipped" } else { run_job(job.id) }
  print f"{job.id} {status.get(job.id) ?? ""}"
}

exit 4 unless order |> all { |job| (status.get(job.id) ?? "") == "succeeded" }
