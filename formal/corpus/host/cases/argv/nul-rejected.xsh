# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"standalone": {"str": "a\u0000b"}}]}}
let value = "a\u{0}b"
run true $value
