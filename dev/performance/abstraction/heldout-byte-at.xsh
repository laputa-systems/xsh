pure first(value) -> Int { value.byte_at(0) ?? 0 }
pure relay(value) -> Int { first(value) }
var total = 0
for i in range(200000) {
  total += first("abc") + relay(b"\xff")
}
print $total
