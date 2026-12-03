pure signed(value: Int) -> Int {
  if value % 2 == 0 { value } else { -value }
}
var total = 0
for i in range(200000) {
  total += signed(i)
}
print $total
