# host-trace {"section": "10.4", "model": {"within": [50], "now": 2000}}
let outcome = within 50ms {
  time.sleep(2s)
}
match outcome {
  Err(is Timeout) => print "timeout 0"
  else => print "finished"
}
