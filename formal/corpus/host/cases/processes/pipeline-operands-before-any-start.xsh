# host-trace {"section": "11.3", "model": {"check": "order", "segments": [{"options": [], "env": [], "rest": ["arg"]}, {"options": [], "env": [], "rest": ["arg"]}], "rejects": "1:arg:0"}}
proc tag(name: Str, value: Str) -> Str {
  print $name
  value
}
run ${tag("0:target", "echo")} ${tag("0:arg:0", "started")} | run ${tag("1:target", "cat")} ${tag("1:arg:0", "a\u{0}b")}
