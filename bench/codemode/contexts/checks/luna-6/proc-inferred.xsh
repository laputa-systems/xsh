proc load(p: Path) {
  p.read_text()?
}
proc one(x: Int) {
  x + 1
}
let y = one(1)?
match load(p"/nonexistent/file") {
  Ok(text) => print $text
  Err(e) => print f"failed {y}"
}
