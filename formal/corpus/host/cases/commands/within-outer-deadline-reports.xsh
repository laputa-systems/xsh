# host-trace {"section": "10.4", "model": {"within": [50, 30000], "now": 2000}}
let outer = within 50ms {
  let inner = within 30s {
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
