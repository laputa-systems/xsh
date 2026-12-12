# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "text", "position": "value", "accept": [[2]]}}
let text = run.text --accept=[2] sh -c "echo kept; exit 2"
assert text == "kept\n"
