# host-trace {"section": "11.6", "model": {"check": "pipeline-form", "forms": ["stream-text", "run"]}}
let rows = run.stream --text printf "a" | run cat
