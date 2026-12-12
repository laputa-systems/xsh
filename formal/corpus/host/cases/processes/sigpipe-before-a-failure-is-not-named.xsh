# host-trace {"section": "11.2", "model": {"check": "outcome", "form": "run", "position": "statement"}}
run sh -c "kill -PIPE \$\$" | run sh -c "exit 1"
