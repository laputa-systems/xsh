# host-trace {"section": "11.2", "model": {"check": "outcome", "form": "text", "position": "value", "caught": true}}
let text = try run.text sh -c "echo a; exit 4" | run cat
