# host-trace {"section": "12.3", "model": {"ending": "hook-failed"}}
on TERM [error] {
  print "hook"
  let items = [1]
  let _ = items[5]
}

let child = spawn run sh -c r"sleep 0.2; kill -TERM $PPID; exec sleep 5" ?
let result = wait child
print "after"
