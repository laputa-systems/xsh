pure sq(x: Int) -> Int { x * x }
pure inc(x: Int) -> Int { x + 1 }
pure both(x: Int) -> Int { sq(x) + inc(x) }
pure apply(f: pure(x: Int) -> Int, x: Int) -> Int { f(x) }
pure bump(x: Int) -> Int { sq(x) + 1 }
var total = 0
for i in range(100) {
  total += both(i)
  total += apply(inc, i)
}
let piped = range(50) |> map { |i| bump(i) } |> reduce(0) { |sum, value| sum + value }
print $total
print $piped
