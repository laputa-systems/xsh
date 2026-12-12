# host-trace {"section": "12.1", "model": {"inputs": ["arrive TERM", "checkpoint"], "ending": "success", "stdout": "errdefer\ndefer\n"}}
defer {
  print "defer"
}
errdefer {
  print "errdefer"
}

run sh -c r"kill -TERM $PPID; sleep 1"
print "after"
