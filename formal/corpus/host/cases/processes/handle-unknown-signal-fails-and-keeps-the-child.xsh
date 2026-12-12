# host-trace {"section": "11.7", "model": {"check": "handles", "handles": {"h": {"exit": 0}}, "ops": [["cancel-signal", "h"], ["cancel", "h"], ["wait", "h"]]}}
proc show(result: Result[Any, ProcessError]) -> Str {
  match result {
    Ok(_) => "ok"
    Err(error) => error.kind
  }
}
let h = spawn run sleep 5 ?
let alias = h
print ${show(h.cancel(signal: "NOPE"))}
print ${show(h.cancel())}
print ${show(wait alias)}
