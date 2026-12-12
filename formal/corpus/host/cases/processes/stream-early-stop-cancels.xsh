# host-trace {"section": "11.5", "model": {"check": "stream", "rows": ["a", "b", "c"], "completion": "nonzero-exit", "take": 2}}
var taken = 0
for line in run.stream --text sh -c "echo a; echo b; echo c; sleep 5; exit 4" {
  print $line
  taken += 1
  break when taken == 2
}
print "done"
