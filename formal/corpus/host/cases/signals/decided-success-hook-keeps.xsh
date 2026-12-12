# host-trace {"section": "12.1", "model": {"inputs": ["arm USR1", "decide success", "arrive USR1", "checkpoint", "hook-end finished"], "ending": "success", "stdout": "last\nhook\ndefer done\n"}}
on USR1 [] {
  print "hook"
}

defer {
  run sh -c r"kill -USR1 $PPID; sleep 1"
  print "defer done"
}

print "last"
