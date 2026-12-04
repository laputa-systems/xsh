type Input = {value: Int, offset: Int}
pure step(row: Input) -> Int { row.value.bit_or(0) * 2 + row.offset.bit_or(0) }
var total = 0
for i in range(200000) {
  total += step(Input(value: i, offset: 1))
}
print $total
