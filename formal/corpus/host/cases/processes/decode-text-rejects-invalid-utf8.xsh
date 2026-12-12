# host-trace {"section": "11.5", "model": {"check": "decode", "form": "text", "emits": "ff61"}}
let captured = run.text printf "\\377a"
io.write_stdout(captured)
