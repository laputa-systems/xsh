# host-trace {"section": "11.5", "model": {"check": "decode", "form": "bytes", "emits": "ff61"}}
let captured = run.bytes printf "\\377a"
io.write_stdout_bytes(captured)
