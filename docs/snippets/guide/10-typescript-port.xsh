proc drain(queue: List[proc() -> Result[Unit]], report: proc(e: Error) -> Result[Unit]) {
  for rebuild in queue {
    if let Err(e) = rebuild() {
      report(e)
    }
  }
}

var events: List[Str] = []

proc report_failure(e: Error) {
  events += [e.message]
}

proc compile() {
  fail "compile failed"
}

proc later() {
  events += ["later build"]
}

drain([compile, later], report_failure)
assert events == ["compile failed", "later build"]

for event in events {
  print $event
}
