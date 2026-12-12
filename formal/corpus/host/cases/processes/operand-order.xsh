# host-trace {"section": "11.3", "model": {"check": "order", "segments": [{"options": ["timeout", "accept"], "env": ["A", "B"], "rest": ["arg", "redirection", "arg"]}]}}
proc tag(name: Str, value: Str) -> Str {
  print $name
  value
}
proc timeout(name: Str) -> Duration {
  print $name
  5s
}
proc codes(name: Str) -> List[Int] {
  print $name
  [0]
}
proc out(name: Str) -> Path {
  print $name
  p"/dev/null"
}
run --timeout=timeout("0:option:timeout") --accept=codes("0:option:accept") A=tag("0:env:A", "1") B=tag("0:env:B", "2") ${tag("0:target", "true")} ${tag("0:arg:0", "x")} > out("0:redirection:0") ${tag("0:arg:1", "y")}
