# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_B", "value": "2"}, {"name": "XSH_A", "value": "1"}, {"name": "XSH_AB", "value": "x y"}, {"name": "XSH_a", "value": "lower"}], "reads": [{"read": "entries"}]}}

env ({XSH_B: "2", XSH_A: "1", XSH_AB: "x y", XSH_a: "lower"}) {
  let shown = env.list()? |> where { |entry| entry.name.starts_with("XSH_") } |> map { |entry| f"{entry.name}={entry.value}" } |> collect()
  print f"ok:{shown.join(",")}"
}
