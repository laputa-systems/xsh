# host-trace {"section": "11.5", "model": {"check": "limit", "form": "capture-text", "sizes": [0, 16777217]}}
let captured = run.capture --text sh -c "head -c 16777217 /dev/zero >&2"
