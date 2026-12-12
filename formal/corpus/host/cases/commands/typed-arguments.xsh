# host-trace {"section": "10.2", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"typed": {"int": 3}}, {"typed": {"path": "612062"}}, {"typed": {"str": "n=2"}}, {"typed": {"str": "first"}}, {"typed": {"str": "anonymous"}}]}}
let count = 2
let rows = ["first", "second"]
let name: Str? = null
run true (count + 1) p"a b" f"n={count}" rows[0] (name ?? "anonymous")
