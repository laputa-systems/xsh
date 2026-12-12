# host-trace {"section": "13.5", "model": {"kind": "work-list", "jobs": 1, "items": [2, 1], "countdown": true}}
let q = [2, 1].to_queue()
for r in q |> par-map(jobs: 1) { |x| x } {
  print f"done {r}"
  if r > 0 {
    q.push(r - 1)
  }
}
