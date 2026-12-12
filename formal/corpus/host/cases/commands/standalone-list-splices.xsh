# host-trace {"section": "10.2", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"word": [{"interp": {"list": [{"str": "a"}, {"str": "b c"}]}}]}, {"word": [{"interp": {"list": [{"str": "a"}, {"str": "b c"}]}}]}, {"splice": {"list": [{"str": "a"}, {"str": "b c"}]}}]}}
let names = ["a", "b c"]
run true $names ${names} @names
