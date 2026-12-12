# host-trace {"section": "11.6", "model": {"check": "pipeline-form", "forms": ["text", "status"]}}
let head = run.text printf "a" | run.status cat
