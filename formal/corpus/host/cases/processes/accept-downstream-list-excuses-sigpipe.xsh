# host-trace {"section": "11.3", "model": {"check": "outcome", "form": "run", "position": "statement", "accept": [null, [1]]}}
run sh -c "kill -PIPE \$\$" | run --accept=[1] sh -c "exit 1"
