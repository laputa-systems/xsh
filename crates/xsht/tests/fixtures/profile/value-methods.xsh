pure field_size(row: Bytes, column: Int) -> Int {
  let field = row[column..column + 2]
  let digest = field.sha256()
  let hex = digest.hex()
  return hex.byte_len() - 64 + field.trim().len() + (field.byte_at(0) ?? 0)
}
for at in range(3) {
  print field_size(b"cab", at)
}
