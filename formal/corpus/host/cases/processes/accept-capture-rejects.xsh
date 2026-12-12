# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "capture-text", "position": "value", "accept": [[0]], "caught": true}}
let captured = try run.capture --text --accept=[0] sh -c "exit 2"
