# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "run", "position": "value", "prints": "success"}}
let status = run sh -c "exit 4"
print ${status.success}
