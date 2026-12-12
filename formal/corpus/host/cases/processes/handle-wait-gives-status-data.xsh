# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"a": {"exit": 4}}, "ops": [["wait", "a"], ["wait", "a"], ["cancel", "a"], ["cancel", "a"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let a = spawn run sh -c "exit 4" ?
let alias = a
print ${show(wait a)}
print ${show(wait alias)}
print ${show(alias.cancel())}
print ${show(alias.cancel())}
