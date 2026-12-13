let r = try { p"/nonexistent/x".read_text()? }
match r {
  Ok(t) => print (t)
  Err(error) => print f"failed: {error}"
}
