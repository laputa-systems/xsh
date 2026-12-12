# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "observe"}, {"step": "env", "overlay": [{"name": "XSH_A", "value": "1"}, {"name": "XSH_B", "value": "a b"}], "body": [{"step": "observe"}]}, {"step": "observe"}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

observe()
env ({XSH_A: 1, XSH_B: "a b"}) {
  observe()
}
observe()
