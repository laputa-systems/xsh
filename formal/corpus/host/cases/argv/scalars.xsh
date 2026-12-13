# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"standalone": {"int": -42}}, {"standalone": {"uint": 7}}, {"standalone": {"bool": true}}, {"standalone": {"bool": false}}, {"standalone": {"path": "612f622063"}}]}}
let count = -42
let size: UInt = 7
let yes = true
let no = false
let where = p"a/b c"
run true $count $size $yes $no $where
