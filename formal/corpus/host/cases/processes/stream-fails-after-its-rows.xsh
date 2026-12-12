# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "stream-text", "position": "value"}}
for line in run.stream --text sh -c "echo a; exit 2" {
  print $line
}
