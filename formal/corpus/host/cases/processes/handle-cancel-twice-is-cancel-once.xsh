# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"b": {"exit": 0}}, "ops": [["cancel", "b"], ["cancel", "b"], ["wait", "b"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let b = spawn run sleep 5 ?
let alias = b
print ${show(b.cancel())}
print ${show(b.cancel())}
print ${show(wait alias)}
