# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "cd", "path": "/usr", "body": [{"step": "observe"}, {"step": "cd", "path": "bin", "body": [{"step": "observe"}]}, {"step": "observe"}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
cd (p"/usr") {
  observe()
  cd (p"bin") {
    observe()
  }
  observe()
}
observe()
