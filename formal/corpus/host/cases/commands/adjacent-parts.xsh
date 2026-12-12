# host-trace {"section": "10.2", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"word": [{"text": "-j"}, {"interp": {"int": 4}}]}, {"word": [{"text": "--out=a b"}]}, {"word": [{"text": "pre"}, {"interp": {"int": 4}}, {"text": "post"}]}, {"word": [{"text": "x"}, {"interp": {"str": "y z"}}]}]}}
let jobs = 4
let name = "y z"
run true -j$jobs "--out=a b" pre${jobs}post x$name
