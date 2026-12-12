# host-trace {"section": "11.6", "model": {"check": "redirect", "mode": "append", "before": "old\n", "written": "err\n"}}
let file = p"out"
file.write("old\n")
run sh -c "printf 'err\n' >&2" 2>> $file
io.write_stdout(file.read_text()?)
