# host-trace {"section": "13.5", "model": {"kind": "work-list", "jobs": 3, "items": [5, 1, 4, 2, 3]}}
let q = [5, 1, 4, 2, 3].to_queue()
for r in q |> par-map(jobs: 3) { |x| x } {
  print f"done {r}"
}
