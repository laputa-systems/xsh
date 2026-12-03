pure step(value: Int) -> Int {
  let doubled = value * 2
  return doubled + 1
}
var total = 0
for i in range(200000) {
  total += step(i)
}
print $total
