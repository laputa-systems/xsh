# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "run", "position": "value", "never": "timeout"}}
let status = run --timeout=100ms sleep 5
print "unreachable"
