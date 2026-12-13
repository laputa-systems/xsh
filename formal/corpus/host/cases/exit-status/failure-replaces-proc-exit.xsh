# host-trace {"section": "12.3", "model": {"ending": "runtime-failure"}}
proc finish() {
  defer {
    run false
  }
  exit 5
}

finish()
