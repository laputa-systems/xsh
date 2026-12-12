# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "env", "overlay": [{"name": "XSH_A", "value": "outer"}], "body": [{"step": "assign", "name": "XSH_B", "value": "inside"}, {"step": "env", "overlay": [{"name": "XSH_A", "value": "inner"}], "body": [{"step": "observe"}, {"step": "assign", "name": "XSH_A", "value": "changed"}, {"step": "observe"}]}, {"step": "observe"}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
env ({XSH_A: "outer"}) {
  e"XSH_B" = "inside"
  env ({XSH_A: "inner"}) {
    observe()
    e"XSH_A" = "changed"
    observe()
  }
  observe()
}
observe()
