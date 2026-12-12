# host-trace {"section": "12.1", "model": {"inputs": ["arm USR1", "arrive TERM", "checkpoint"], "ending": "success", "stdout": ""}}
on USR1 [] {
  print "hook"
}

run sh -c r"kill -TERM $PPID; sleep 1"
print "after"
