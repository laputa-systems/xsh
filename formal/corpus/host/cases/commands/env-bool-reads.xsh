# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "value": " YES "}, {"name": "XSH_B", "value": "On"}, {"name": "XSH_C", "value": "1"}, {"name": "XSH_D", "value": "no"}, {"name": "XSH_E", "value": "2"}, {"name": "XSH_F", "value": ""}], "reads": [{"read": "bool", "name": "XSH_A", "fallback": true}, {"read": "bool", "name": "XSH_B", "fallback": true}, {"read": "bool", "name": "XSH_C", "fallback": true}, {"read": "bool", "name": "XSH_D", "fallback": true}, {"read": "bool", "name": "XSH_E", "fallback": true}, {"read": "bool", "name": "XSH_F", "fallback": true}, {"read": "bool", "name": "XSH_UNSET", "fallback": true}]}}

proc read(name: Str) [env] {
  match env.bool(name, true) {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}

env ({XSH_A: " YES ", XSH_B: "On", XSH_C: "1", XSH_D: "no", XSH_E: "2", XSH_F: ""}) {
  for name in ["XSH_A", "XSH_B", "XSH_C", "XSH_D", "XSH_E", "XSH_F", "XSH_UNSET"] {
    read(name)
  }
}
