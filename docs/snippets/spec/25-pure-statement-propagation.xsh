pure parse(text: Str) -> Result[Unit] {
  assert text != ""
}

pure length(text: Str) -> Int {
  # A failed parse fails the call, as in a proc.
  parse(text)
  text.byte_len()
}
