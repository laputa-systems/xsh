# host-trace {"section": "11.2", "model": {"check": "outcome", "form": "status", "position": "value", "prints": "success"}}
let status = run.status sh -c "kill -PIPE \$\$" | run true
print ${status.success}
