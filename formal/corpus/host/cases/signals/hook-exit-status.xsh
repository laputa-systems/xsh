# host-trace {"section": "12.2", "model": {"inputs": ["arm USR2", "arrive USR2", "checkpoint", "hook-end exit 7"], "ending": "success", "stdout": "hook\n"}}
on usr2 [process] {
  print "hook"
  exit 7
}

run sh -c r"kill -USR2 $PPID; sleep 1"
print "after"
