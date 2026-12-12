# host-trace {"section": "12.1", "model": {"inputs": ["arm USR1", "decide script 5", "arrive USR1", "checkpoint", "hook-end exit 0"], "ending": "script", "status": 5, "stdout": "hook\n"}}
on USR1 [process] {
  print "hook"
  exit 0
}

defer {
  run sh -c r"kill -USR1 $PPID; sleep 1"
}

5
