# host-trace {"section": "11.5", "model": {"check": "stream", "rows": ["a", "b", "c"], "completion": "nonzero-exit"}}
for line in run.stream --text sh -c "echo a; echo b; echo c; exit 4" {
  print $line
}
