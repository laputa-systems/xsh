# host-trace {"section": "12.2", "model": {"inputs": ["arm USR1", "arrive USR1", "checkpoint", "hook-end finished"], "ending": "success", "stdout": "hook\nhook defer\nscript defer\n"}}
defer {
  print "script defer"
}

on USR1 [] {
  defer {
    print "hook defer"
  }
  print "hook"
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
