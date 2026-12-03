var total = 0
for i in range(200000) {
  total += if i % 2 == 0 { i } else { -i }
}
print $total
