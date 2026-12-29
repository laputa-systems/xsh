pure sum(data: Bytes) -> Result[Int] {
  var total = 0
  for i in range(200000) {
    total += data.byte_at(i % 4) ?? 0
  }
  Ok(total)
}
let total = sum(b"\x01\x02\x03\x04")?
print $total
