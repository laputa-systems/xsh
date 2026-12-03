pure double(value: Int) -> Int { value * 2 }
pure step(value: Int) -> Int { double(value) + 1 }
var total = 0
for i in range(200000) {
  total += step(i)
}
print $total
