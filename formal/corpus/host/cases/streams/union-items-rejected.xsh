# host-trace {"section": "13.3", "model": {"kind": "extrema", "type": {"other": "Union"}}}
pure item(flag: Bool) -> Union[Int, Str] {
  if flag { 1 } else { "a" }
}
print f"{[item(true), item(false)] |> min()?}"
