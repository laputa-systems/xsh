# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "value": "8080"}, {"name": "XSH_B", "value": "/opt/bin:/usr/bin"}], "reads": [{"read": "str", "name": "XSH_A"}, {"read": "int", "name": "XSH_A", "fallback": 0}, {"read": "path_list", "name": "XSH_B"}]}}
proc show(result: Result[Str]) {
  match result {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
}

env ({XSH_A: "old"}) {
  e"XSH_A" = 8080
  e"XSH_B" = [p"/opt/bin", p"/usr/bin"]
  show(e"XSH_A")
  match env.int("XSH_A", 0) {
    Ok(value) => print f"ok:{value}"
    Err(failure) => print f"err:{failure.message}"
  }
  match env.path_list("XSH_B") {
    Ok(entries) => {
      let shown = entries |> map { |entry| entry.display() } |> collect()
      print f"ok:{shown.join("|")}"
    }
    Err(failure) => print f"err:{failure.message}"
  }
}
