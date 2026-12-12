# host-trace {"section": "10.3", "model": {"writes": [{"print": [{"str": "building"}, {"str": "release"}, {"int": -3}, {"uint": 7}, {"bool": true}, {"path": "a/../b c"}]}, {"print": []}]}}
let target = "release"
let offset = -3
let size: UInt = 7
let ready = true
let where = p"a/../b c"
print building $target $offset $size $ready $where
print
