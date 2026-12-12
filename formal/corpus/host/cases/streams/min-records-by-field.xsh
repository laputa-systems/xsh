# host-trace {"section": "13.3", "model": {"kind": "extrema", "pick": "min", "items": [{"record": {"a": {"int": 2}, "b": {"str": "x"}}}, {"record": {"a": {"int": 1}, "b": {"str": "z"}}}, {"record": {"a": {"int": 1}, "b": {"str": "y"}}}], "shows": ["{\"a\":2,\"b\":\"x\"}", "{\"a\":1,\"b\":\"z\"}", "{\"a\":1,\"b\":\"y\"}"]}}
let rows = [{a: 2, b: "x"}, {a: 1, b: "z"}, {a: 1, b: "y"}]
print f"{json.encode(rows |> min()?)?}"
