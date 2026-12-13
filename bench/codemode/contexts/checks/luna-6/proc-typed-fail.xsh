proc load(p: Path) -> Str {
  p.read_text()?
}
let text = load(p"/nonexistent/file")
print $text
