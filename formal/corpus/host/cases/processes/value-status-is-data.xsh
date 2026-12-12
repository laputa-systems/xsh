# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "status", "position": "value", "prints": "success"}}
let status = run.status sh -c "exit 0"
print ${status.success}
