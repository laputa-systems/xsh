# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"splice": {"list": [{"str": "--input"}, {"path": "6461746120312e637376"}, {"str": "--verbose"}]}}]}}
let input = p"data 1.csv"
let items: List[Union[Str, Path]] = ["--input", input, "--verbose"]
run true @items
