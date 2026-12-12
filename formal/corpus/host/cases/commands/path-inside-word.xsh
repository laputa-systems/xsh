# host-trace {"section": "10.2", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"word": [{"text": "--dir="}, {"interp": {"path": "612062"}}]}, {"word": [{"interp": {"path": "612062"}}]}]}}
let dir = p"a b"
run true --dir=$dir $dir
