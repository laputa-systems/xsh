# host-trace {"section": "13.3", "model": {"kind": "extrema", "pick": "min", "items": [{"float": "inf"}, {"float": "-inf"}, {"float": "2.5"}], "shows": ["Infinity", "-Infinity", "2.5"]}}
let zero = 0.0
let inf = 1.0 / zero
print f"{[inf, -inf, 2.5] |> min()?}"
