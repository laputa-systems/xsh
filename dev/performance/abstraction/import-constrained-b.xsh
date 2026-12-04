use projection
type Input = {value: Int, offset: Int}
var total = 0
for i in range(200000) {
  total += projection.step(Input(value: i, offset: 1))
}
print $total
