# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"word": {"str": "-v"}}, {"splice": {"list": [{"str": "one two"}, {"str": "three"}]}}, {"standalone": {"list": [{"int": 1}, {"int": 2}]}}, {"splice": {"list": []}}, {"word": {"str": "end"}}]}}
let names = ["one two", "three"]
let numbers = [1, 2]
let none: List[Str] = []
run true -v @names $numbers @none end
