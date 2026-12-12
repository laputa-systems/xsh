# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "status", "position": "value", "accept": [[0, 1]], "prints": "success"}}
let status = run.status --accept=[0, 1] sh -c "exit 1"
print ${status.success}
