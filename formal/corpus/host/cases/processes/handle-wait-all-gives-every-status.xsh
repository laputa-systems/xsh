# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"e": {"exit": 0}, "f": {"exit": 3}}, "ops": [["wait-all", "e", "f"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let e = spawn run true ?
let f = spawn run sh -c "exit 3" ?
print ${show(wait [e, f])}
