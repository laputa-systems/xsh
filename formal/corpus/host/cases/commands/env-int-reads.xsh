# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "value": " -00042 "}, {"name": "XSH_B", "value": "+7"}, {"name": "XSH_C", "value": "\u00a042\t"}, {"name": "XSH_D", "value": "4 2"}, {"name": "XSH_E", "value": "9223372036854775808"}, {"name": "XSH_F", "value": "-9223372036854775808"}, {"name": "XSH_G", "value": ""}], "reads": [{"read": "int", "name": "XSH_A", "fallback": 7}, {"read": "int", "name": "XSH_B", "fallback": 7}, {"read": "int", "name": "XSH_C", "fallback": 7}, {"read": "int", "name": "XSH_D", "fallback": 7}, {"read": "int", "name": "XSH_E", "fallback": 7}, {"read": "int", "name": "XSH_F", "fallback": 7}, {"read": "int", "name": "XSH_G", "fallback": 7}, {"read": "int", "name": "XSH_UNSET", "fallback": 7}]}}

proc read(name: Str) [env] {
  match env.int(name, 7) {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}

env ({XSH_A: " -00042 ", XSH_B: "+7", XSH_C: "\u{a0}42\t", XSH_D: "4 2", XSH_E: "9223372036854775808", XSH_F: "-9223372036854775808", XSH_G: ""}) {
  for name in ["XSH_A", "XSH_B", "XSH_C", "XSH_D", "XSH_E", "XSH_F", "XSH_G", "XSH_UNSET"] {
    read(name)
  }
}
