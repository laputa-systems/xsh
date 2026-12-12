# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "try", "body": [{"step": "cd", "path": "/usr", "body": [{"step": "observe"}, {"step": "leave"}, {"step": "observe"}]}, {"step": "observe"}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
let caught = try {
  cd (p"/usr") {
    observe()
    error.fail("stop")
    observe()
  }
  observe()
}
observe()
