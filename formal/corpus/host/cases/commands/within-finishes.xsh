# host-trace {"section": "10.4", "model": {"within": [30000], "now": 0}}
let outcome = within 30s {
  "done"
}
match outcome {
  Err(is Timeout) => print "timeout 0"
  else => print "finished"
}
