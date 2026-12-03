type Pair = {left: Int, right: Int}
var total = 0
for i in range(200000) {
  let pair = Pair(left: i, right: i + 1)
  total += pair.left + pair.right
}
print $total
