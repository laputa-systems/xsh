# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "text", "position": "value"}}
let text = run.text sh -c "echo abc123"
assert text == "abc123\n"
