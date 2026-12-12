# host-trace {"section": "11.6", "model": {"check": "stdin", "bytes": "one\ntwo"}}
let read = run.text cat < b"one\ntwo"
io.write_stdout(read)
