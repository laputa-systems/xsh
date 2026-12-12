# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "status", "position": "value", "never": "timeout"}}
let status = run.status --timeout=100ms sleep 5 | run cat
print "unreachable"
