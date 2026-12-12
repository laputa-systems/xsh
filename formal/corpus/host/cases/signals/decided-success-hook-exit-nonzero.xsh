# host-trace {"section": "12.2", "model": {"inputs": ["arm USR1", "decide success", "arrive USR1", "checkpoint", "hook-end exit 4"], "ending": "success", "stdout": "hook\n"}}
on USR1 [process] {
  print "hook"
  exit 4
}

defer {
  run sh -c r"kill -USR1 $PPID; sleep 1"
  print "defer done"
}
