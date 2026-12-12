# host-trace {"section": "12.2", "model": {"inputs": ["arm TERM", "arrive TERM", "checkpoint", "hook-end finished"], "ending": "success", "stdout": "hook\n"}}
on SIGTERM [] {
  print "hook"
}

run sh -c r"kill -TERM $PPID; sleep 1"
print "after"
