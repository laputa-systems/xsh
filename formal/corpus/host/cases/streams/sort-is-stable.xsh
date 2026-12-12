# host-trace {"section": "13.5", "model": {"kind": "sort", "keys": [2, 1, 2, 1, 3], "desc": false}}
let keys = [2, 1, 2, 1, 3]
let rows = [{k: keys[i], n: i} for i in range(keys.len())]
print f"{json.encode(rows |> sort-by(desc: false) .k |> map .n)?}"
