pure sq(x: Int) -> Int { x * x }
pure late(value: Int) -> Int {
  let a = value + 1
  let b = a / (value - value)
  let c = b + 1
  c
}
proc work(n: Int, word: Str) -> Int {
  var x = 0
  for i in range(n) {
    if i % 3 == 0 { x += 1 } else { x += 2 }
    match word { "a" => x += 1, else => x += 4 }
    x += sq(i)
    let y = if i > 2 { i } else { 0 }
    x += y
  }
  var k = 0
  while k < n { k += 1 }
  x + k
}
test fast_routes {
  assert work(6, "a") == 89
  let piped = range(10) |> where { |v| v > 3 } |> map { |v| v * 2 } |> reduce(0) { |sum, v| sum + v }
  assert piped == 78
}
test failing_plan {
  let _ = late(7)
}
