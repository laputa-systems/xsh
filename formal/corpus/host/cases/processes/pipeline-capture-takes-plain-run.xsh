# host-trace {"section": "11.6", "model": {"check": "pipeline-form", "forms": ["capture-text", "run"]}}
let report = run.capture --text printf "a" | run cat
