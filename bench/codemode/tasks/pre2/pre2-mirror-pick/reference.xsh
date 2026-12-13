use svc

type Candidate = {name: Str, latency: Int}

var names: List[Str] = []
for raw in p"/work/mirrors.txt".read_text()?.lines() {
  let name = raw.trim()
  if name != "" and name not in names {
    names += [name]
  }
}

var healthy: List[Candidate] = []
for name in names {
  match svc.mirror_probe(name, timeout: 300ms) {
    Ok(report) => {
      if report.status == "ok" {
        healthy += [Candidate(name:, latency: report.latency_ms)]
      }
    }
    Err(_) => {}
  }
}

if healthy.is_empty() {
  eprint "no healthy mirror"
  exit 4
}

let best = healthy |> sort-by .name |> sort-by .latency |> first()?
p"/work/chosen.txt".write_atomic(f"{best.name}\n")
