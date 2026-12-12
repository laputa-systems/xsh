# host-trace {"section": "13.3", "model": {"kind": "extrema", "pick": "max", "items": [{"float": "1.0"}, {"float": "nan"}, {"float": "2.0"}], "shows": ["1", "NaN", "2"]}}
let zero = 0.0
print f"{[1.0, zero / zero, 2.0] |> max()?}"
