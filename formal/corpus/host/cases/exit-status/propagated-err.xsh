# host-trace {"section": "12.3", "model": {"ending": "runtime-failure"}}
pure port(value: Int) -> Result[Int] {
  if value > 65535 {
    fail f"port {value} is out of range"
  }
  Ok(value)
}

let chosen = port(70000)?
print $chosen
