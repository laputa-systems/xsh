pure field_size(row: Bytes, column: Int) -> Int {
  let field = row[column..column + 2]
  return field.trim().len() + (field.byte_at(0) ?? 0)
}
for at in range(3) {
  print field_size(b"cab", at)
}
