pure anchor(value: Path) -> Bool { value == p"x" }
pure invalid(text) -> Str {
let changed = text.read_text() ?? ""
let anchored = anchor(text)
changed
}
