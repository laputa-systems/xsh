# host-trace {"section": "12.2", "model": {"inputs": ["arm HUP", "arrive HUP", "checkpoint", "hook-end exit 0"], "ending": "success", "stdout": "hook\n"}}
on HUP [process] {
  print "hook"
  exit 0
}

run sh -c r"kill -HUP $PPID; sleep 1"
print "after"
