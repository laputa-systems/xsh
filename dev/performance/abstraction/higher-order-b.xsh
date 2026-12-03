pure step(value: Int) -> Int { value * 2 + 1 }
pure apply(f: pure(value: Int) -> Int, value: Int) -> Int { f(value) }
var total = 0
for i in range(200000) {
  total += apply(step, i)
}
print $total
