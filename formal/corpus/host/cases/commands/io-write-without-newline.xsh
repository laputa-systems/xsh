# host-trace {"section": "10.3", "model": {"writes": [{"write": "stdout", "text": "a"}, {"write": "stdout", "textHex": "ff00"}, {"write": "stderr", "text": "b"}, {"write": "stderr", "textHex": "fe"}, {"print": [{"str": "c"}]}, {"eprint": [{"str": "d"}]}]}}
io.write_stdout("a")?
io.write_stdout_bytes(b"\xff\x00")?
io.write_stderr("b")?
io.write_stderr_bytes(b"\xfe")?
print c
eprint d
