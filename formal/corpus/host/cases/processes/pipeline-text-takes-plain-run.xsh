# host-trace {"section": "11.6", "model": {"check": "pipeline-form", "forms": ["text", "run"]}}
let head = run.text printf "a\nb\n" | run head -n 1
