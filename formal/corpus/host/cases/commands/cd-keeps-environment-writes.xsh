# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "cd", "path": "/usr", "body": [{"step": "defer", "body": [{"step": "observe"}]}, {"step": "assign", "name": "XSH_A", "value": "set in cd"}, {"step": "observe"}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
cd (p"/usr") {
  defer {
    observe()
  }
  e"XSH_A" = "set in cd"
  observe()
}
observe()
