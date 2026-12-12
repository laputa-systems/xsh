# host-trace {"section": "12.2", "model": {"capture": ["USR2", "USR1", "USR2"], "arrivals": ["USR1", "USR2", "USR1"], "takes": 2}}
unix.signal_setup(["USR2", "USR1", "USR2"])?
run sh -c r"kill -USR1 $PPID; kill -USR2 $PPID; kill -USR1 $PPID"
print unix.take_signals()?.join(",")
print unix.take_signals()?.join(",")
