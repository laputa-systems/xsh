# host-trace {"section": "10.4", "model": {"diagnostic": "check.env-value"}}
let words = ["a", "b"]
env ({XSH_A: words}) {
  run true
}
