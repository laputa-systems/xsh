# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"c": {"error": "timeout"}, "d": {"exit": 0}}, "ops": [["wait-all", "c", "d", "c"], ["wait", "d"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let c = spawn run --timeout=20ms sleep 1 ?
let d = spawn run sh -c "exit 0" ?
let later = d
print ${show(wait [c, d, c])}
print ${show(wait later)}
