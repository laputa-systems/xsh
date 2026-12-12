# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "run", "position": "statement", "accept": [null, [0]]}}
run sh -c "exit 3" | run --accept=[0] cat
