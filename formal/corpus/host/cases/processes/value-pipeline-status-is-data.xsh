# host-trace {"section": "11.2", "model": {"check": "outcome", "form": "run", "position": "value", "prints": "success"}}
let status = run sh -c "exit 1" | run cat
print ${status.success}
