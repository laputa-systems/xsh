# host-trace {"section": "11.5", "model": {"check": "decode", "form": "capture-text", "emits": "ff"}}
let captured = run.capture --text printf "\\377"
io.write_stdout(captured.stdout)
