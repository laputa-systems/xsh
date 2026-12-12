# host-trace {"section": "12.3", "model": {"ending": "signal", "status": 10}}
on USR1 [] {
  print "hook"
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
