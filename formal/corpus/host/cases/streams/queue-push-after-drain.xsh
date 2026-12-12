# host-trace {"section": "13.5", "model": {"kind": "queue-push"}}
let q = [1].to_queue()
for r in q |> par-map(jobs: 1) { |x| x } {
  print f"got {r}"
}
q.push(5)
