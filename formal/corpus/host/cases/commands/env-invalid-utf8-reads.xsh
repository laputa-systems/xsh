# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "valueHex": "ff78"}], "reads": [{"read": "str", "name": "XSH_A"}, {"read": "str_or", "name": "XSH_A", "fallback": "fallback"}, {"read": "else", "name": "XSH_A", "fallback": "fallback"}, {"read": "int", "name": "XSH_A", "fallback": 7}, {"read": "bool", "name": "XSH_A", "fallback": true}]}}
proc show(result: Result[Str]) {
  match result {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}

let bad = Path.parse_bytes(b"\xffx")?
env ({XSH_A: bad}) {
  show(e"XSH_A")
  show(env.get_or("XSH_A", "fallback"))
  print f"ok:{e"XSH_A" ?? "fallback"}"
  match env.int("XSH_A", 7) {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
  match env.bool("XSH_A", true) {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}
