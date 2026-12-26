test test_optional_integer_reads_cover_widths_endian_and_signedness {
  for width in [1, 2, 4, 8] {
    let ones = bytes.from_ints([255 for _ in range(width)])?
    let expected = match width {
      1 => 255
      2 => 65535
      4 => 4294967295
      else => -1
    }
    assert (bytes.read_le(ones, width) ?? 999) == expected
    assert (bytes.read_be(ones, width) ?? 999) == expected
    assert (bytes.read_signed(ones, 0, width, "little") ?? 999) == -1
    assert (bytes.read_signed(ones, 0, width, "big") ?? 999) == -1
  }
  assert bytes.read_le(b"\xff", 1) == 255
  assert bytes.read_be(b"\xff", 1) == 255
  assert bytes.read_le(b"\xff\xff\xff\xff", 4) == 4294967295
  assert bytes.read_be(b"\xff\xff\xff\xff", 4) == 4294967295
  assert bytes.read_le(b"\xff\xff\xff\xff\xff\xff\xff\xff", 8) == -1
  assert bytes.read_be(b"\xff\xff\xff\xff\xff\xff\xff\xff", 8) == -1
  assert bytes.read_le(b"\x34\x12", 2) == 4660
  assert bytes.read_be(b"\x12\x34", 2) == 4660
  assert bytes.read_le(b"\x78\x56\x34\x12", 4) == 305419896
  assert bytes.read_be(b"\x12\x34\x56\x78", 4) == 305419896
  assert bytes.read_le(b"\x00\x00\x00\x00\x00\x00\x00\x80", 8) == -9223372036854775807 - 1
  assert bytes.read_be(b"\x80\x00\x00\x00\x00\x00\x00\x00", 8) == -9223372036854775807 - 1
  assert bytes.read_signed(b"\x80\x00", 0, 2, "big") == -32768
  assert bytes.read_signed(b"\x00\x80", 0, 2, "little") == -32768
  assert bytes.read_signed(b"\x7f\xff\xff\xff", 0, 4, "big") == 2147483647
  assert bytes.read_signed(b"\xff", 0, 1, "big") == -1
}

test test_optional_integer_reads_return_null_on_failures {
  let data = b"\x01\x02\x03\x04"
  assert bytes.read_le(data, 4) == 67305985
  assert bytes.read_be(data, 4) == 16909060
  for width in [0, 3, 16, -1] {
    assert bytes.read_le(data, width) == null
    assert bytes.read_be(data, width) == null
    assert bytes.read_signed(data, 0, width, "little") == null
    assert bytes.read_signed(data, 0, width, "big") == null
  }
  for offset in [-1, 4, 5, 100] {
    assert bytes.read_le(data, 1, offset:) == null
    assert bytes.read_be(data, 1, offset:) == null
    assert bytes.read_signed(data, offset, 1, "little") == null
  }
  assert bytes.read_le(data, 4, offset: 1) == null
  assert bytes.read_be(data, 4, offset: 1) == null
  assert bytes.read_le(data, 2, offset: 3) == null
  assert bytes.read_be(data, 2, offset: 3) == null
  assert bytes.read_le(b"", 1) == null
  assert bytes.read_be(b"", 1) == null
  assert bytes.read_signed(b"", 0, 1, "little") == null
  for endian in ["native", "Little", "", " little "] {
    assert bytes.read_signed(data, 0, 1, endian) == null
  }
}

test test_optional_integer_reads_default_offset_and_byte_views {
  let data = b"\xaa\x34\x12\xbb"
  assert bytes.read_le(data, 2) == 13482
  assert bytes.read_be(data, 2) == 43572
  assert bytes.read_le(data, 2, offset: 0) == 13482
  let view = data[1..3]
  assert bytes.read_le(view, 2) == 4660
  assert bytes.read_be(view, 2) == 13330
  let packed_le = bytes.pack_le(305419896, 4)?
  let packed_be = bytes.pack_be(305419896, 4)?
  let signed_big = bytes.pack_signed(-2, 4, "big")?
  let padded_le = bytes.concat([b"\xaa", packed_le, b"\xbb"])
  let padded_be = bytes.concat([b"\xaa", packed_be, b"\xbb"])
  let padded_signed = bytes.concat([b"\xaa", signed_big, b"\xbb"])
  assert bytes.read_le(padded_le[1..5], 4) == 305419896
  assert bytes.read_le(padded_le[1..5], 4, offset: 0) == 305419896
  assert bytes.read_be(padded_be[1..5], 4) == 305419896
  assert bytes.read_be(padded_le[1..5], 4) == 2018915346
  assert bytes.read_signed(padded_signed[1..5], 0, 4, "big") == -2
  assert (bytes.read_signed(padded_signed[1..5], 0, 4, "little") ?? 0) == -16777217
}

test test_optional_integer_reads_agree_with_unpack_over_byte_sweep {
  let samples = [
    [0],
    [1],
    [127],
    [128],
    [255],
    [18, 52],
    [255, 0],
    [128, 127],
    [0, 128, 127, 255, 1, 2, 3, 4],
    [255, 255, 255, 255, 255, 255, 255, 255],
    [0, 0, 0, 0, 0, 0, 0, 128],
  ]
  for sample in samples {
    let data = bytes.from_ints(sample)?
    for width in [0, 1, 2, 3, 4, 8, 16] {
      for offset in [-1, 0, 1, 2, 3, 4, 7, 8, 9] {
        let expected_le = if let Ok(value) = bytes.unpack_le(data, width, offset) { value } else { null }
        assert bytes.read_le(data, width, offset) == expected_le
        let expected_be = if let Ok(value) = bytes.unpack_be(data, width, offset) { value } else { null }
        assert bytes.read_be(data, width, offset) == expected_be
        for endian in ["little", "big", "native"] {
          let expected_signed = if let Ok(value) = bytes.unpack_signed(data, offset, width, endian) { value } else { null }
          assert bytes.read_signed(data, offset, width, endian) == expected_signed
        }
      }
    }
  }
}
