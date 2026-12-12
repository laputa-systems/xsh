# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "capture-bytes", "position": "value"}}
let captured = run.capture --bytes sh -c "kill -TERM \$\$"
assert ! captured.status.success
