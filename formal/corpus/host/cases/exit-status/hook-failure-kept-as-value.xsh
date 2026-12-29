# host-trace {"section": "12.3", "model": {"ending": "hook-failed"}}
error CleanupError = Refused

on TERM [error] {
  print "hook"
  defer {
    Err(CleanupError.Refused("refused"))?
  }
}

let result = try {
  process.kill(process.current_pid()?, signal: "TERM")
  time.sleep(10s)
}
print "after"
