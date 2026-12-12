# host-trace {"section": "12.2", "model": {"inputs": ["arm USR1", "arrive USR1", "checkpoint", "hook-end failed"], "ending": "success", "stdout": ""}}
error HookFailed = Failed(message: Str)

on USR1 [error] {
  Err(HookFailed.Failed(message: "boom"))?
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
