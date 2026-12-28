pure sum(n: Int) -> Int {
  var total = 0
  for i in range(n) { total += i * 3 + 1 }
  total
}
proc main() [io] {
  print sum(7)
}
