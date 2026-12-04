pure even(value: Int) -> Bool { value % 2 == 0 }
var total = 0
for i in range(200000) {
  if even(i) { total += 1 }
}
print $total
