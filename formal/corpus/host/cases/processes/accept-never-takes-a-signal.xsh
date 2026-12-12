# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "text", "position": "value", "accept": [[0, 15]], "caught": true}}
let text = try run.text --accept=[0, 15] sh -c "kill -TERM \$\$"
