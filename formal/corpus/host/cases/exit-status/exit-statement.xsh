# host-trace {"section": "12.3", "model": {"ending": "script", "status": 77}}
proc require_root(uid: Int) {
  guard uid == 0 else {
    eprint "must run as root"
    exit 77
  }
}

require_root(1000)
print "unreachable"
