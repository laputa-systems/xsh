# host-trace {"section": "11.1", "model": {"check": "outcome", "form": "text", "position": "value", "caught": true}}
proc head_commit() [process, error] -> Result[Str] {
  let text = run.text sh -c "exit 2"
  Ok(text)
}
let result = try { head_commit()? }
print "caught"
