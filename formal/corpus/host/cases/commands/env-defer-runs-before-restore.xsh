# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "try", "body": [{"step": "env", "overlay": [{"name": "XSH_A", "value": "scoped"}], "body": [{"step": "defer", "body": [{"step": "observe"}]}, {"step": "assign", "name": "XSH_B", "value": "late"}, {"step": "leave"}]}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
let caught = try {
  env ({XSH_A: "scoped"}) {
    defer {
      observe()
    }
    e"XSH_B" = "late"
    error.fail("stop")
    print never
  }
}
observe()
