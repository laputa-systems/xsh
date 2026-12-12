# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"g": {"exit": 0}}, "ops": [["wait-all", "g", "g"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let g = spawn run true ?
print ${show(wait [g, g])}
