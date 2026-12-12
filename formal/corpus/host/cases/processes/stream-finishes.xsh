# host-trace {"section": "11.5", "model": {"check": "stream", "rows": ["a", "b"]}}
for line in run.stream --text sh -c "echo a; echo b" {
  print $line
}
