# host-trace {"section": "11.4", "model": {"target": {"single": {"str": "true"}}, "typed": true, "args": [{"standalone": {"str": "quarterly report.pdf"}}, {"word": {"str": "*.log"}}]}}
let file = "quarterly report.pdf"
run true $file *.log
