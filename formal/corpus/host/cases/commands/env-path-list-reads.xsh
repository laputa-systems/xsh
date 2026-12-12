# host-trace {"section": "10.5", "model": {"env": [{"name": "XSH_A", "value": "/opt/a:/opt/b c::/x"}, {"name": "XSH_B", "value": "/single"}], "reads": [{"read": "path_list", "name": "XSH_A"}, {"read": "path_list", "name": "XSH_B"}, {"read": "path_list", "name": "XSH_UNSET"}]}}

proc read(name: Str) [env] {
  match env.path_list(name) {
    Ok(entries) => {
      let shown = entries |> map { |entry| entry.display() } |> collect()
      print f"ok:{shown.join("|")}"
    }
    Err(failure) => print f"err:{failure.message}"
  }
}

env ({XSH_A: "/opt/a:/opt/b c::/x", XSH_B: "/single"}) {
  for name in ["XSH_A", "XSH_B", "XSH_UNSET"] {
    read(name)
  }
}
