# host-trace {"section": "10.4", "model": {"pathList": ["/opt/a", "", "/opt/b c"]}}
const observer = r"""printf "XSH_A=%s\n" "$XSH_A" """

let outcome = env ({XSH_A: [p"/opt/a", p"", p"/opt/b c"]}) {
  run sh -c $observer
}
match outcome {
  Ok(_) => {}
  Err(failure) => print f"err:{failure.message}"
}
