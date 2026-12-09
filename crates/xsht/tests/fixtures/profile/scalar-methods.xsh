type Input = {value: Int, offset: Int}
pure trimmed(s: Str) -> Str { s.trim() }
pure mask(x: Int) -> Int { x.bit_and(3) + x.bit_or(4) }
pure step(row: Input) -> Int { row.value.bit_or(0) * 2 + row.offset.bit_or(0) }
var n = 0
for i in range(50) {
  n += trimmed(" a ").byte_len()
  n += mask(i)
  n += step(Input(value: i, offset: 1))
}
print $n
