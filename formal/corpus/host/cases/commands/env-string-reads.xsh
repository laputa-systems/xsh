# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "value": "set"}, {"name": "XSH_B", "value": ""}], "reads": [{"read": "str", "name": "XSH_A"}, {"read": "str", "name": "XSH_B"}, {"read": "str", "name": "XSH_UNSET"}, {"read": "str_or", "name": "XSH_A", "fallback": "fallback"}, {"read": "str_or", "name": "XSH_UNSET", "fallback": "fallback"}, {"read": "else", "name": "XSH_B", "fallback": "fallback"}, {"read": "else", "name": "XSH_UNSET", "fallback": "fallback"}]}}
proc show(result: Result[Str]) {
  match result {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}

env ({XSH_A: "set", XSH_B: ""}) {
  show(e"XSH_A")
  show(env.get("XSH_B"))
  show(env.Str.XSH_UNSET)
  show(env.get_or("XSH_A", "fallback"))
  show(env.get_or("XSH_UNSET", "fallback"))
  print f"ok:{e"XSH_B" ?? "fallback"}"
  print f"ok:{e"XSH_UNSET" ?? "fallback"}"
}
