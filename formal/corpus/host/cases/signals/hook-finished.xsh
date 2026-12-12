# host-trace {"section": "12.2", "model": {"inputs": ["arm USR1", "arrive USR1", "checkpoint", "hook-end finished"], "ending": "success", "stdout": "hook\n"}}
on USR1 [] {
  print "hook"
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
