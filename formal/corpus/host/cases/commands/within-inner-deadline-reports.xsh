# host-trace {"section": "10.4", "model": {"within": [30000, 50], "now": 2000}}
let outer = within 30s {
  let inner = within 50ms {
    time.sleep(2s)
  }
  match inner {
    Err(is Timeout) => print "timeout 1"
    else => {}
  }
}
match outer {
  Err(is Timeout) => print "timeout 0"
  else => {}
}
