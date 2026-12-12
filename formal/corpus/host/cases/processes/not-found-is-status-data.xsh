# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "run", "position": "value", "setup": "not-found", "prints": "success"}}
let status = run xsh-host-trace-no-such-program
print ${status.success}
