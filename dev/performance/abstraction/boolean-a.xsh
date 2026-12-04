var total = 0
for i in range(200000) {
  if i % 2 == 0 { total += 1 }
}
print $total
