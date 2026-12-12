# host-trace {"section": "11.6", "model": {"check": "redirect", "mode": "append", "before": "old\n", "written": "new\n"}}
let file = p"out"
file.write("old\n")
run printf "new\n" >> $file
io.write_stdout(file.read_text()?)
