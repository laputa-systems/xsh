test test_signed_fields {
  for endian in ["little", "big"] {
    for width in [1, 2, 4, 8] {
      let raw = bytes.pack_signed(-1, width, endian)?
      assert raw.len() == width
      assert bytes.unpack_signed(raw, 0, width, endian)? == -1
      test.error_kind(bytes.unpack_signed(raw, 1, width, endian), "bytes-unpack")
    }
  }
  assert bytes.pack_signed(-128, 1, "big")? == b"\x80"
  assert bytes.pack_signed(-32768, 2, "little")? == b"\0\x80"
  assert bytes.pack_signed(2147483647, 4, "big")? == b"\x7f\xff\xff\xff"
  assert bytes.pack_signed(-9223372036854775807 - 1, 8, "big")? == b"\x80\0\0\0\0\0\0\0"
  assert bytes.unpack_signed(b"x\x80\0y", 1, 2, "big")? == -32768
  assert bytes.unpack_signed(b"\0\0\0\x80", 0, 4, "little")? == -2147483648
  assert bytes.unpack_le(b"\xff", 1)? == 255
  test.error_kind(bytes.pack_le(-1, 1), "bytes-pack")
  test.error_kind(bytes.pack_signed(-129, 1, "little"), "bytes-pack")
  test.error_kind(bytes.pack_signed(32768, 2, "big"), "bytes-pack")
  test.error_kind(bytes.pack_signed(2147483648, 4, "little"), "bytes-pack")
  test.error_kind(bytes.pack_signed(1, 3, "little"), "bytes-pack")
  test.error_kind(bytes.pack_signed(1, 2, "native"), "bytes-pack")
  test.error_kind(bytes.unpack_signed(b"x", -1, 1, "little"), "bytes-unpack")
  test.error_kind(bytes.unpack_signed(b"x", 0, 0, "big"), "bytes-unpack")
  test.error_kind(bytes.unpack_signed(b"x", 0, 1, "native"), "bytes-unpack")
}

pure samples(values: List[Int], width: Int, endian: Str) -> Result[Bytes, Error] {
  Ok(bytes.concat([bytes.pack_signed(value, width, endian)? for value in values]))
}

test test_mix_signed {
  for endian in ["little", "big"] {
    for width in [1, 2, 4] {
      let first = samples([100, -100, 3, 0], width, endian)?
      let second = samples([20, -20, -8, 1], width, endian)?
      assert bytes.mix_signed([first, second], 1.0, width, endian)? == samples([120, -120, -5, 1], width, endian)?
      assert bytes.mix_signed([first, second], 0.5, width, endian)? == samples([60, -60, -3, 1], width, endian)?
      assert bytes.mix_signed([first], 1.0, width, endian)? == first
      assert bytes.mix_signed([first], 0.0, width, endian)? == bytes.zero(4 * width)?
      let most = if width == 1 { 127 } else if width == 2 { 32767 } else { 2147483647 }
      let ends = samples([most, -most - 1], width, endian)?
      assert bytes.mix_signed([ends, ends, ends], 1.0, width, endian)? == ends
      assert bytes.mix_signed([ends], 4.0, width, endian)? == ends
    }
  }
  assert bytes.mix_signed([], 1.0, 2, "little")? == b""
  assert bytes.mix_signed([b"x\x01\0y"[1..3], b"\x02\0"], 1.0, 2, "little")? == b"\x03\0"
  test.error_kind(bytes.mix_signed([b"\0\0", b"\0"], 1.0, 1, "little"), "bytes-mix")
  test.error_kind(bytes.mix_signed([b"\0\0\0"], 1.0, 2, "little"), "bytes-mix")
  test.error_kind(bytes.mix_signed([b""], 1.0, 8, "little"), "bytes-mix")
  test.error_kind(bytes.mix_signed([b""], 1.0, 2, "native"), "bytes-mix")
  test.error_kind(bytes.mix_signed([b""], 1.0 / 0.0, 2, "little"), "bytes-mix")
}

test test_unpack_signed_respects_endian_view_bounds {
  let data = b"z\x80\0z"[1..3]
  let big = "  big ".trim()
  let little = " little  ".trim()
  assert bytes.unpack_signed(data, 0, 2, big)? == -32768
  assert bytes.unpack_signed(data, 0, 2, little)? == 128
  let invalid = bytes.unpack_signed(data, -1, 0, " native ".trim())
  test.error_kind(invalid, "bytes-unpack")
  if let Err(error) = invalid {
    assert error.message == "endian must be little or big"
  } else {
    assert false
  }
}

test test_module_arguments_resume_in_order_and_stop_at_control_flow { |ctx|
  let output = test.expect(
    ctx,
    r"""proc marked_data(label: Str) -> Bytes {
  print $label
  b"z\x80\0z"
}
proc marked_int(label: Str, value: Int) -> Int {
  print $label
  value
}
proc marked_text(label: Str, value: Str) -> Str {
  print $label
  value
}
proc fail_offset() -> Result[Int] {
  defer { print "offset cleanup" }
  print "failing offset"
  fail "offset unavailable"
}
proc rejected() -> Result[Int] {
  bytes.unpack_signed(marked_data("first"), fail_offset()?, marked_int("unexpected width", 2), marked_text("unexpected endian", "big"))
}
print (bytes.unpack_signed(marked_data("data")[1..3], marked_int("offset", 0), marked_int("width", 2), marked_text("endian", " big ").trim())?)
print (bytes.unpack_le(b"\xff", 1)?)
match try { rejected()? } {
  Ok(value) => { print $value }
  Err(_) => { print "caught" }
}
assert process.current_pid()? > 0
for i in [0] {
  let unused = bytes.unpack_signed(
    marked_data("before break"),
    if i == 0 { print "breaking"; break; 0 } else { 1 },
    marked_int("unexpected after break", 1),
    "big",
  )?
  print $unused
}
print "after break"
""",
    status: 0,
  )?
  assert output.stdout == """data
offset
width
endian
-32768
255
first
failing offset
offset cleanup
caught
before break
breaking
after break
"""
  assert output.stderr == ""
}

test test_pack_float {
  assert bytes.pack_float(1.5, "binary16", "big")? == b"\x3e\0"
  assert bytes.pack_float(1.5, "bfloat16", "little")? == b"\xc0\x3f"
  assert bytes.pack_float(-0.0, "binary32", "little")? == b"\0\0\0\x80"
  assert bytes.pack_float(1.5, "binary64", "big")? == b"\x3f\xf8\0\0\0\0\0\0"
  assert bytes.pack_float(65520.0, "binary16", "big")? == b"\x7c\0"
  assert bytes.pack_float(1.0004882812500002, "binary16", "big")? == b"\x3c\x01"
  assert bytes.pack_float(1.0039062500000002, "bfloat16", "big")? == b"\x3f\x81"
  let nan = bytes.unpack_float(b"\xff\xff", 0, "binary16", "big")?
  assert bytes.pack_float(nan, "binary32", "big")? == b"\x7f\xc0\0\0"
  assert bytes.pack_float(nan, "binary64", "big")? == b"\x7f\xf8\0\0\0\0\0\0"
  assert bytes.pack_float(-1.0 / 0.0, "binary32", "big")? == b"\xff\x80\0\0"
  test.error_kind(bytes.pack_float(1.0, "float", "big"), "bytes-pack-float")
  test.error_kind(bytes.pack_float(1.0, "binary16", "native"), "bytes-pack-float")
}

test test_bytes_from_text_preserves_utf8_and_trimmed_view_bounds {
  assert bytes.from_text("") == b""
  assert bytes.from_text("é\0🙂") == b"\xc3\xa9\0\xf0\x9f\x99\x82"
  let padded = "  é\0🙂  "
  assert bytes.from_text(padded.trim()) == b"\xc3\xa9\0\xf0\x9f\x99\x82"
  assert bytes.from_text("   ".trim()) == b""
}

test test_concat_preserves_shared_chunks_and_slice_boundaries {
  assert bytes.concat([]) == b""
  let input = b"a\0\xffz"
  let view = input[1..3]
  assert bytes.concat([b"", view, input, view, b""]) == b"\0\xffa\0\xffz\0\xff"
  let parts = collect {
    var i = 0
    while i < 64 {
      yield view
      i += 1
    }
  }
  let joined = bytes.concat(parts)
  assert joined == b"\0\xff".repeat(64)?
  assert bytes.concat(parts) == joined
  assert input == b"a\0\xffz"
}

test test_bytes_from_ints_preserves_order_ranges_and_input_aliases {
  var input: List[Int] = [0, 127, 128, 255]
  let alias = input
  let packed = bytes.from_ints(input)?
  input[0] = 42
  assert packed == b"\0\x7f\x80\xff"
  assert bytes.from_ints(alias)? == packed
  assert bytes.from_ints(input)? == b"*\x7f\x80\xff"
  let empty = []
  assert bytes.from_ints(empty)? == b""
  assert bytes.from_ints([65])? == b"A"
  for width in [0, 1, 16, 17, 128, 4096] {
    let values = [index % 256 for index in range(width)]
    let retained = values
    let output = bytes.from_ints(values)?
    assert output.len() == width
    for index in range(width) { assert output.byte_at(index) == index % 256 }
    assert bytes.from_ints(retained)? == output
  }

  for invalid in [[-1], [256], [0, 256], [0, 255, -1]] {
    test.error_kind(bytes.from_ints(invalid), "bytes-from-ints")
    if let Err(error) = bytes.from_ints(invalid) {
      assert error.message == "byte values must be between 0 and 255"
    } else {
      assert false
    }
  }
}

test test_bytes_construction_encoding_and_copy { |ctx|
  let data = bytes.concat([bytes.from_text("A"), bytes.from_ints([66, 67])?, bytes.zero(2)?])
  assert data == b"ABC\0\0"
  assert bytes.human(-1) == "-"
  assert bytes.human(0) == "0"
  assert bytes.human(9) == "9"
  assert bytes.human(1023) == "1023"
  assert bytes.human(1024) == "1.0K"
  assert bytes.human(1536) == "1.5K"
  assert bytes.human(10KiB) == "10K"
  assert bytes.human(1MiB) == "1.0M"
  assert bytes.human(5GiB) == "5.0G"
  assert bytes.pack_le(4660, 2)? == b"4\x12"
  assert bytes.pack_be(16909060, 4)? == b"\x01\x02\x03\x04"
  assert bytes.unpack_le(b"4\x12", 2)? == 4660
  assert bytes.unpack_be(b"\x01\x02\x03\x04", 4)? == 16909060
  assert bytes.unpack_float(b"\x3e\x00", 0, "binary16", "big")? == 1.5
  assert bytes.unpack_float(b"\x3f\xc0", 0, "bfloat16", "big")? == 1.5
  assert bytes.unpack_float(b"\x00\x00\xc0\x3f", 0, "binary32", "little")? == 1.5
  assert bytes.unpack_float(b"\x3f\xf8\0\0\0\0\0\0", 0, "binary64", "big")? == 1.5
  assert bytes.unpack_float(b"\x01\0", 0, "binary16", "little")? > 0.0
  test.error_kind(bytes.unpack_float(b"\x00", 0, "binary16", "big"), "bytes-unpack-float")
  test.error_kind(bytes.unpack_float(b"\0\0", -1, "binary16", "big"), "bytes-unpack-float")
  test.error_kind(bytes.unpack_float(b"\0\0", 0, "float", "big"), "bytes-unpack-float")
  test.error_kind(bytes.unpack_float(b"\0\0", 0, "binary16", "native"), "bytes-unpack-float")
  test.error_kind(bytes.from_ints([256]), "bytes-from-ints")
  test.error_kind(bytes.pack_be(1, 9), "bytes-pack")
  let data_path = test.temp_path(ctx, name: "data.bin")
  assert bytes.write_at(data_path, 2, b"abcdef", create: true)? == 6
  assert bytes.zero_at(data_path, 4, 2)? == 2
  assert bytes.read_at(data_path, 2, 6)? == b"ab\0\0ef"
  let copy = test.temp_path(ctx, name: "copy.bin")
  let copied = bytes.copy(data_path, copy, 2, 2, 1, 0, false)?
  assert copied.bytes == 4
  assert copied.blocks == 2

  let copied_file = bytes.copy_file(
    data_path,
    copy,
    source_offset: 6,
    dest_offset: 1,
    length: 2,
    create: false,
    truncate: false,
  )?

  assert copied_file.bytes == 2
  assert copy.read_bytes()?.dump("hex-u8") == "0000000 61 65 66 00"
  test.error_kind(bytes.copy(data_path, copy), "bytes-copy")
}

test test_bytes_squeeze_collapses_only_the_selected_byte {
  assert bytes.squeeze(b"   a\t\t  ", 32)? == b" a\t\t "
  assert bytes.squeeze(b"\xff\xffx\xff", 255)? == b"\xffx\xff"
  assert bytes.squeeze(b"", 0)? == b""
  test.error_kind(bytes.squeeze(b"x", -1), "bytes-squeeze")
  test.error_kind(bytes.squeeze(b"x", 256), "bytes-squeeze")
}

test test_bytes_counts_complete_repeated_prefixes {
  assert bytes.repeat_prefix_count(b"ababax", b"ab")? == 2
  assert bytes.repeat_prefix_count(b"xyxy", b"xy")? == 2
  assert bytes.repeat_prefix_count(b"", b"x")? == 0
  assert bytes.repeat_prefix_count(b"yxx", b"x")? == 0
  test.error_kind(bytes.repeat_prefix_count(b"abc", b""), "bytes-repeat-prefix-count")
}

test test_bytes_methods_and_decode_errors {
  let encoded = b"\0hello\xff".base64()
  assert encoded == "AGhlbGxv/w=="
  assert encoded.base64_decode()? == b"\0hello\xff"

  assert """Y
WJj""".base64_decode()? == b"abc"

  assert "Zm9v".base64_decode()? == b"foo"
  let base32 = b"foobar".base32()
  assert base32 == "MZXW6YTBOI======"
  assert base32.base32_decode()? == b"foobar"
  assert "mzxw6ytboi======".base32_decode()? == b"foobar"
  assert "mzxw6ytboi".base32_decode()? == b"foobar"
  assert b"abcdef"[2..5] == b"cde"
  assert b"abc".len() == 3
  let report = b"  Header\r\nalpha\nTODO item\nomega  "
  assert report.trim() == b"Header\r\nalpha\nTODO item\nomega"
  assert b"TODO" in report
  assert report.trim().starts_with(b"Header")
  assert report.trim().ends_with(b"omega")
  assert report.lines().collect() == [b"  Header", b"alpha", b"TODO item", b"omega  "]
  assert report.count_lines() == 4
  assert b"AbC\xff".lower() == b"abc\xff"
  assert (report.byte_at(2) ?? -1) == 72
  assert (report.byte_at(999) ?? -1) == -1
  assert b"\0hello marker-one\0xx marker-two!!\xff".strings(min_len: 7)[0] == "hello marker-one"
  assert "68 65 6c 6c 6f" in b"hello".dump("hex-u8")
  assert b"hello".dump("octal-u8") == "0000000 150 145 154 154 157"
  assert b"hello" as Str == "hello"
  assert b"abcdef".chunks(2).len() == 3
  let comparison = b"abc\nxyz".compare(b"abc\nxqz")
  let eof = b"abc".compare(b"abcd")
  assert b"abc".compare(b"abc").equal == true
  assert comparison.equal == false
  assert comparison.byte == 6
  assert comparison.line == 2
  assert comparison.left == 121
  assert comparison.right == 113
  assert eof.byte == 4
  assert eof.left == -1
  assert eof.right == 100
  assert b"abc".md5().hex() == hash.md5(b"abc").hex()
  assert b"abc".sha1().hex() == hash.sha1(b"abc").hex()
  assert b"abc".sha256().hex() == hash.sha256(b"abc").hex()
  assert b"abc".sha512().hex() == hash.sha512(b"abc").hex()
  test.error_kind(b"\xff".utf8(), "invalid-utf8")
  test.error_kind("%%%".base64_decode(), "invalid-base64")
  test.error_kind("M!".base32_decode(), "invalid-base32")
}

pure bytes_byte_at(data: Bytes, index: Int) -> Int? {
  data.byte_at(index)
}

pure text_byte_at(text: Str, index: Int) -> Int? {
  text.byte_at(index)
}

# `byte_at` is one lowered operation for both receivers; it reads the bytes of
# a `Bytes` value, not its text, and is null outside the value on either.
test test_byte_at_reads_bytes_and_text_through_typed_receivers {
  let data = b"a\xffc"
  assert bytes_byte_at(data, 0) == 97
  assert bytes_byte_at(data, 1) == 255
  assert bytes_byte_at(data, 3) == null
  assert bytes_byte_at(data, -1) == null
  assert text_byte_at("abc", 2) == 99
  assert text_byte_at("abc", 3) == null
  let dynamic: Any = data
  assert dynamic.require(Bytes)?.byte_at(1) == 255
}

test test_byte_at_rejects_an_opaque_receiver { |ctx|
  test.expect(
    ctx,
    "let dynamic: Any = b\"a\\xffc\"\nassert dynamic.byte_at(1) == 255",
    status: 2,
    stderr: ["check.dynamic-boundary"],
  )?
}

test test_bytes_zero_allocation_failure_retains_errno {
  let failed = bytes.zero(9223372036854775807)
  assert failed is Err(is HostIo)
  if let Err(error) = failed {
    assert error.errno == 12
  } else {
    test.fail("unaddressable byte buffer succeeded")
  }

  assert bytes.zero(0)? == b""
  assert bytes.zero(2)? == b"\0\0"
}

test test_lossy_utf8_replaces_malformed_subsequences_and_preserves_valid_bytes {
  assert b"".decode_lossy() == ""
  assert b"a\0b".decode_lossy() == "a\0b"
  assert b"a\xffb".decode_lossy() == "a\u{fffd}b"
  assert b"x\xf0\x9fy".decode_lossy() == "x\u{fffd}y"
  assert b"\xe2\x82".decode_lossy() == "\u{fffd}"
  assert b"\xed\xa0\x80\xc0\xaf".decode_lossy() == "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"
  assert b"\0c\xc3\xa9\xf0\x9f\xa6\x80\xef\xbf\xbd\0"[1..11].decode_lossy() == "cé🦀\u{fffd}"
  test.error_kind(b"a\xffb".utf8(), "invalid-utf8")
}

test test_hex_encodes_raw_owned_and_sliced_bytes {
  assert b"".hex() == ""
  assert b"\0\x01\xab\xff".hex() == "0001abff"
  assert b"x\x02\xffy"[1..3].hex() == "02ff"
}

test test_repeat_preserves_bytes_and_unicode_and_rejects_impossible_sizes {
  assert b"x\0\xffy"[1..3].repeat(3)? == b"\0\xff\0\xff\0\xff"
  assert b"xy".repeat(-2)? == b""
  assert b"xy".repeat(0)? == b""
  assert b"".repeat(9223372036854775807)? == b""
  assert "uné🦀".repeat(2)? == "uné🦀uné🦀"
  assert "é".repeat(-1)? == ""
  assert "".repeat(9223372036854775807)? == ""
  test.error_kind(b"xy".repeat(9223372036854775807), "bytes-repeat")
  test.error_kind("é".repeat(9223372036854775807), "str-repeat")
}

test test_text_trim_end_ord_and_fixed_decimals {
  assert " \tcafé\u{2003}\n".trim_end() == " \tcafé"
  assert "\t\u{2003}".trim_end() == ""
  assert "A".ord() == 65
  assert "é".ord() == 233
  assert "🦀".ord() == 129408
  assert "".ord() == null
  assert "e\u{301}".ord() == null
  let x = 1.25
  assert f"v={x.format(precision: 4)}" == "v=1.2500"
}

test test_base_decoders_keep_normalization_and_error_positions {
  for text in ["YQ", "YQ==", " Y\tQ=\r=\n"] {
    assert text.base64_decode()? == b"a"
  }
  for text in ["MY", "MY======", "mY", " m\tY=\r=====\n"] {
    assert text.base32_decode()? == b"f"
  }
  for text in ["", " \t\r\n\u{000c}"] {
    assert text.base64_decode()? == b""
    assert text.base32_decode()? == b""
  }
  assert "+/8=".base64_decode()? == b"\xfb\xff"
  assert "Y\u{000c}WJj".base64_decode()? == b"abc"
  assert "M\u{000c}Y".base32_decode()? == b"f"

  for text in ["YW%j", "Y W%\n j"] {
    test.error_kind(text.base64_decode(), "invalid-base64", message: "invalid base64: invalid symbol at 2")
  }
  for text in ["YQ=", "YQ=\n"] {
    test.error_kind(text.base64_decode(), "invalid-base64", message: "invalid base64: invalid length at 0")
  }
  for text in ["M!", "m \t!"] {
    test.error_kind(text.base32_decode(), "invalid-base32", message: "invalid base32: invalid symbol at 1")
  }
  for text in ["MY=====", " mY===\n=="] {
    test.error_kind(text.base32_decode(), "invalid-base32", message: "invalid base32: invalid length at 0")
  }
  # Vertical tab and nonbreaking space are not ASCII whitespace here.
  test.error_kind("Y\u{000b}WJj".base64_decode(), "invalid-base64", message: "invalid base64: invalid length at 4")
  test.error_kind("YW\u{00a0}Jj".base64_decode(), "invalid-base64", message: "invalid base64: invalid symbol at 2")
  test.error_kind("M\u{000b}Y".base32_decode(), "invalid-base32", message: "invalid base32: invalid length at 2")
  test.error_kind("M\u{00a0}Y".base32_decode(), "invalid-base32", message: "invalid base32: invalid symbol at 1")
}

test test_base_decoders_decode_retained_large_text {
  let clean64 = "QUJD".repeat(32768)?
  let dirty64 = "QUJD\n".repeat(32768)?
  let wanted64 = b"ABC".repeat(32768)?
  assert clean64.base64_decode()? == wanted64
  assert dirty64.base64_decode()? == wanted64

  let clean32 = "MZXW6YTB".repeat(16384)?
  let dirty32 = "mzxw6ytb ".repeat(16384)?
  let wanted32 = b"fooba".repeat(16384)?
  assert clean32.base32_decode()? == wanted32
  assert dirty32.base32_decode()? == wanted32
}
