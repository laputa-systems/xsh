# host-trace {"section": "11.2", "model": {"check": "outcome", "form": "run", "position": "statement"}}
run sh -c "exit 2" | run sh -c "cat; exit 3"
