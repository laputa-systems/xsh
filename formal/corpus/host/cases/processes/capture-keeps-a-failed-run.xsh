# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "capture-text", "position": "value"}}
let captured = run.capture --text sh -c "echo out; echo err >&2; exit 5"
assert ! captured.status.success
assert captured.stdout == "out\n" and captured.stderr == "err\n"
