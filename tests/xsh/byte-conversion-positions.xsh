##! Byte conversions give the same values and failures wherever a value is due.

type Row = {id: Int, raw: Bytes}

pure width(value: Int) -> Result[Int, Error] {
  return Err(error.failure("no width")) when value < 0
  Ok(value)
}

pure decode(data: Bytes, at: Int, size: Int) -> Result[Int, Error] {
  Ok(bytes.unpack_signed(data, at * 4, width(size)?, "little")? + 1)
}

test test_byte_conversions_read_alike_in_every_position {
  let data = bytes.concat(
    [
      bytes.pack_signed(-2, 4, "little")?,
      bytes.pack_signed(70000, 4, "little")?,
      bytes.from_text("end!"),
    ],
  )
  assert data.len() == 12
  var total = 0
  for at in range(2) { total += bytes.unpack_signed(data, at * 4, 4, "little")? }
  assert total == 69998
  assert [bytes.unpack_signed(data, at * 4, 4, "little")? for at in range(2)] == [-2, 70000]
  let row = Row(bytes.unpack_signed(data, 4, 4, "little")?, bytes.concat([data.slice(8, 4), bytes.from_text("?")]))
  assert row.id == 70000 and row.raw == b"end!?"
  if bytes.unpack_signed(data, 0, 4, "little")? < 0 { total = 1 }
  assert total == 1
  assert (bytes.unpack_signed(data, 10, 4, "little") ?? 5) == 5
  assert decode(data, 1, 4)? == 70001
}

test test_a_failed_byte_conversion_argument_stops_the_call {
  let data = b"\x01\x02\x03\x04"
  assert decode(data, 0, -1) is Err(_)
  assert decode(data, 1, 4) is Err(_)
  assert decode(data, 0, 3) is Err(_)
  assert decode(data, 0, 4)? == 67305986
}
