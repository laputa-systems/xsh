##! Distribution smoke: the unchanged named native loop plus a checked test declaration.
pure sum(n: Int) -> Int {
  var total = 0
  for i in range(n) { total += i * 3 + 1 }
  total
}
proc main() [io] {
  print sum(7)
}
test test_distribution_smoke {
  assert sum(7) == 70
}
