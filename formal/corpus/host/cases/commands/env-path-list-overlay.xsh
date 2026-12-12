# host-trace {"section": "10.4", "model": {"names": ["XSH_A", "XSH_B"], "program": [{"step": "env", "overlay": [{"name": "XSH_A", "value": "/opt/a:/opt/b c"}, {"name": "XSH_B", "value": ""}], "body": [{"step": "observe"}]}]}}
const observer = r"""for n in XSH_A XSH_B; do if v=$(printenv "$n"); then printf "%s=%s\n" "$n" "$v"; else printf "%s-\n" "$n"; fi; done"""

proc observe() [process, error] {
  run sh -c $observer
}

let empty: List[Path] = []
env ({XSH_A: [p"/opt/a", p"/opt/b c"], XSH_B: empty}) {
  observe()
}
