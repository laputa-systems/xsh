type Job = {name: Str, command: List[Str], timeout_ms: Int, after: List[Str]}

type Row = {name: Str, status: Str, exit: Int?}

pure problem(jobs: List[Job]) -> Str? {
  var names: List[Str] = []
  for job in jobs {
    if job.name.is_empty() or job.name in names {
      return f"job name {job.name} is empty or repeated"
    }

    if job.command.is_empty() or job.timeout_ms <= 0 {
      return f"job {job.name} has an empty command or a timeout that is not positive"
    }

    if job.after |> any { |dep| dep not in names } {
      return f"job {job.name} waits for a job that does not come earlier"
    }

    names += [job.name]
  }

  null
}

proc execute(job: Job) -> Row {
  let command = ["sh", "-c", job.command.join(" ")]
  let limit = job.timeout_ms * 1ms
  match try run.capture --text --timeout=limit @command {
    Ok(out) => {
      match out.status.exit_code() {
        Ok(0) => Row(name: job.name, status: "ok", exit: 0)
        Ok(code) => Row(name: job.name, status: "failed", exit: code)
        Err(_) => Row(name: job.name, status: "failed", exit: null)
      }
    }
    Err(ProcessError.Timeout {..}) => Row(name: job.name, status: "timeout", exit: null)
    Err(_) => Row(name: job.name, status: "failed", exit: null)
  }
}

let loaded = try { json.read(p"/work/jobs.json")?.require(List[Job])? }
let jobs = match loaded {
  Ok(list) => list
  Err(error) => {
    eprint f"jobs.json: {error.message}"
    exit 2
  }
}

let invalid = problem(jobs)
if invalid != null {
  eprint f"jobs.json: {invalid}"
  exit 2
}

var status: Map[Str] = {}
var rows: List[Row] = []
for job in jobs {
  let blocked = job.after |> any { |dep| (status.get(dep) ?? "") != "ok" }
  let row = if blocked {
    Row(name: job.name, status: "skipped", exit: null)
  } else {
    execute(job)
  }

  status[job.name] = row.status
  rows += [row]
  print (json.encode(row)?)
}

exit 4 unless rows |> all { .status == "ok" }
