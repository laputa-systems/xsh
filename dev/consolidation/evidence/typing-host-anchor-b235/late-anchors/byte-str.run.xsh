pure first_byte(raw: Str) -> Int {
  raw.byte_at(0) ?? 0
}
let byte: Int = first_byte("A")
assert byte == 65
