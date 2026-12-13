let r = try { p"/nonexistent/x".read_text()? }
match r {
  Ok(t) => print (t)
  Err(e) => print f"{e.kind}"
}
