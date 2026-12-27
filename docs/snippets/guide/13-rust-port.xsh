pure sequence_bytes(id: Str) -> Result[Bytes, Error] {
  fail "invalid sequence" unless rx"\A(?:0|[1-9][0-9]{0,19})\z".matches(id)
  let radix = 4294967296
  var hi = 0
  var lo = 0
  let digits = bytes.from_text(id)
  for i in range(digits.len()) {
    let next = lo * 10 + bytes.unpack_le(digits, 1, offset: i)? - 48
    hi = hi * 10 + next / radix
    fail "sequence too large" when hi >= radix
    lo = next % radix
  }
  var out: List[Int] = []
  loop {
    let digit = lo % 128
    lo = lo / 128 + (hi % 128) * (radix / 128)
    hi = hi / 128
    if hi == 0 and lo == 0 { return bytes.from_ints(out + [digit]) }
    out += [128 + digit]
  }
}

assert sequence_bytes("0")?.hex() == "00"
assert sequence_bytes("127")?.hex() == "7f"
assert sequence_bytes("128")?.hex() == "8001"
assert sequence_bytes("4294967296")?.hex() == "8080808010"
assert sequence_bytes("01") is Err(_)
assert sequence_bytes("18446744073709551616") is Err(_)
let last = sequence_bytes("18446744073709551615")?
assert last.hex() == "ffffffffffffffffff01"
print last.hex()
