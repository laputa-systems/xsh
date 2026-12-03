pure repeated(value: Int) -> Int {
  value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value
}
var total = 0
for i in range(200000) {
  total += repeated(i)
}
print $total
