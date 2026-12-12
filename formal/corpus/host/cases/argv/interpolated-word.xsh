# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"word": {"str": "-j4"}}, {"word": {"str": "--out=build dir"}}]}}
let jobs = 4
let dir = "build dir"
run true -j${jobs} "--out=$dir"
