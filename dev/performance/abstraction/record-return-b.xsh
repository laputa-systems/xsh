type Pair = {left: Int, right: Int}
pure neighbors(value: Int) -> Pair { Pair(left: value, right: value + 1) }
var total = 0
for i in range(200000) {
  let pair = neighbors(i)
  total += pair.left + pair.right
}
print $total
