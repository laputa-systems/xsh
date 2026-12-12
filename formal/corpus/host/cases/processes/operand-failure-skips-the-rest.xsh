# host-trace {"section": "11.3", "model": {"check": "order", "segments": [{"options": [], "env": ["A"], "rest": ["arg", "arg"]}], "rejects": "0:arg:0"}}
proc tag(name: Str, value: Str) -> Str {
  print $name
  value
}
run A=tag("0:env:A", "1") ${tag("0:target", "true")} ${tag("0:arg:0", "a\u{0}b")} ${tag("0:arg:1", "y")}
