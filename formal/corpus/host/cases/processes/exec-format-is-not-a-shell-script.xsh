# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "run", "position": "statement", "setup": "exec-format"}}
fp"program".write(b"\x00\x01\x02")
run chmod +x program
run ./program
