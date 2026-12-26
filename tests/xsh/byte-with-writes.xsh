test test_in_place_integer_writes_cover_widths_endian_and_offsets {
  let base = b"\xaa\xbb\xcc\xdd\xee\xff\0\x11\x22\x33\x44\x55\x66\x77\x88\x99"
  for width in [1, 2, 4, 8] {
    let max = match width {
      1 => 255
      2 => 65535
      4 => 4294967295
      else => 9223372036854775807
    }
    for value in [0, 1, max / 2, max] {
      let packed_le = bytes.pack_le(value, width)?
      let packed_be = bytes.pack_be(value, width)?
      assert bytes.with_le(base, value, width) == bytes.concat([packed_le, base[width..]])
      assert bytes.with_be(base, value, width) == bytes.concat([packed_be, base[width..]])
      assert bytes.with_le(base, value, width, offset: 0) == bytes.concat([packed_le, base[width..]])
      assert bytes.with_be(base, value, width, offset: 0) == bytes.concat([packed_be, base[width..]])
      assert bytes.with_le(base, value, width, offset: 2) == bytes.concat([base[0..2], packed_le, base[2 + width..]])
      assert bytes.with_be(base, value, width, 2) == bytes.concat([base[0..2], packed_be, base[2 + width..]])
    }
  }
  assert bytes.with_le(b"\0\0\0\0", 305419896, 4) == b"\x78\x56\x34\x12"
  assert bytes.with_be(b"\0\0\0\0", 305419896, 4) == b"\x12\x34\x56\x78"
  assert bytes.with_le(b"\xaa\x00\x00\xbb", 255, 1, offset: 1) == b"\xaa\xff\x00\xbb"
  assert bytes.with_be(b"\xaa\x00\xbb", 65535, 2, 1) == b"\xaa\xff\xff"
}

test test_in_place_integer_writes_return_null_on_failures {
  let data = b"\x01\x02\x03\x04"
  for width in [0, 3, 5, 16, -1] {
    assert bytes.with_le(data, 1, width) == null
    assert bytes.with_be(data, 1, width) == null
  }
  for value in [-1, -9223372036854775807 - 1] {
    for width in [1, 2, 4, 8] {
      assert bytes.with_le(data, value, width) == null
      assert bytes.with_be(data, value, width) == null
    }
  }
  for width in [1, 2, 4] {
    let too_large = match width {
      1 => 256
      2 => 65536
      else => 4294967296
    }
    assert bytes.with_le(data, too_large, width) == null
    assert bytes.with_be(data, too_large, width) == null
  }
  for offset in [-1, 4, 5, 100] {
    assert bytes.with_le(data, 1, 1, offset:) == null
    assert bytes.with_be(data, 1, 1, offset:) == null
  }
  assert bytes.with_le(data, 1, 4, offset: 1) == null
  assert bytes.with_be(data, 1, 4, offset: 1) == null
  assert bytes.with_le(data, 1, 2, offset: 3) == null
  assert bytes.with_be(data, 1, 2, offset: 3) == null
  assert bytes.with_le(data, 1, 8) == null
  assert bytes.with_be(data, 1, 8) == null
  assert bytes.with_le(b"", 0, 1) == null
  assert bytes.with_be(b"", 0, 1) == null
  assert bytes.with_le(b"\xff", 255, 1) == b"\xff"
  assert bytes.with_be(b"\xff", 255, 1) == b"\xff"
}

test test_in_place_byte_writes_splice_patches_and_empty_patches {
  let data = b"abcdefgh"
  assert bytes.with_bytes(data, 0, b"XY") == b"XYcdefgh"
  assert bytes.with_bytes(data, 2, b"1234") == b"ab1234gh"
  assert bytes.with_bytes(data, 6, b"ZZ") == b"abcdefZZ"
  assert bytes.with_bytes(data, 8, b"") == data
  assert bytes.with_bytes(data, 0, b"") == data
  assert bytes.with_bytes(data, 3, b"") == data
  assert bytes.with_bytes(data, 9, b"") == null
  assert bytes.with_bytes(data, 9, b"x") == null
  assert bytes.with_bytes(data, 6, b"xyz") == null
  assert bytes.with_bytes(data, -1, b"") == null
  assert bytes.with_bytes(data, -1, b"x") == null
  assert bytes.with_bytes(b"", 0, b"") == b""
  assert bytes.with_bytes(b"", 0, b"x") == null
  assert bytes.with_bytes(b"", 1, b"") == null
  let view = data[2..5]
  assert bytes.with_bytes(data, 0, view) == b"cdedefgh"
  assert bytes.with_bytes(data, 4, view) == b"abcdcdeh"
}

test test_in_place_writes_preserve_byte_views_and_alias_isolation {
  let backing = b"\xaa\xbb\xcc\xdd\xee"
  let view = backing[1..5]
  assert bytes.with_le(view, 305419896, 4) == b"\x78\x56\x34\x12"
  assert bytes.with_be(view, 305419896, 4) == b"\x12\x34\x56\x78"
  assert bytes.with_le(view, 4660, 2, offset: 1) == b"\xbb\x34\x12\xee"
  assert bytes.with_bytes(view, 1, b"XY") == b"\xbbXY\xee"
  assert backing == b"\xaa\xbb\xcc\xdd\xee"

  var a = b"\0\0\0\0"
  let b = a
  a = bytes.with_le(a, 305419896, 4) ?? a
  assert a == b"\x78\x56\x34\x12"
  assert b == b"\0\0\0\0"

  var c = b"abcd"
  let d = c
  c = bytes.with_bytes(c, 1, b"XY") ?? c
  assert c == b"aXYd"
  assert d == b"abcd"

  var base = b"abcdefgh"
  let slice = base[2..5]
  let patched = bytes.with_bytes(base, 0, slice) ?? b""
  assert patched == b"cdedefgh"
  assert base == b"abcdefgh"
  assert slice == b"cde"
  let rewritten = bytes.with_le(base, 255, 1, offset: 1) ?? b""
  assert rewritten == b"a\xffcdefgh"
  assert base == b"abcdefgh"

  var kept = b"\x01\x02"
  let _ = bytes.with_le(kept, 255, 1, offset: 0)
  assert kept == b"\x01\x02"
  let _ = bytes.with_bytes(kept, 0, b"zz")
  assert kept == b"\x01\x02"

  var small = b"ab"
  small = bytes.with_le(small, 1, 4, 0) ?? small
  assert small == b"ab"
  small = bytes.with_be(small, 65536, 2, 0) ?? small
  assert small == b"ab"
  small = bytes.with_bytes(small, 1, b"xyz") ?? small
  assert small == b"ab"
}

test test_in_place_writes_agree_with_pack_and_splice_over_byte_sweep {
  let samples = [
    [0],
    [255],
    [18, 52],
    [0, 128, 127, 255, 1, 2, 3, 4],
    [255, 255, 255, 255, 255, 255, 255, 255],
  ]
  for sample in samples {
    let data = bytes.from_ints(sample)?
    for value in [0, 1, 255, 256, 65535, 65536, 4294967295, 4294967296, 9223372036854775807, -1] {
      for width in [0, 1, 2, 3, 4, 8, 16] {
        for offset in [-1, 0, 1, 3, 4, 7, 8, 9] {
          let expected_le = if let Ok(encoded) = bytes.pack_le(value, width) {
            if offset < 0 or offset + width > data.len() {
              null
            } else {
              bytes.concat([data[0..offset], encoded, data[offset + width..]])
            }
          } else {
            null
          }
          let expected_be = if let Ok(encoded) = bytes.pack_be(value, width) {
            if offset < 0 or offset + width > data.len() {
              null
            } else {
              bytes.concat([data[0..offset], encoded, data[offset + width..]])
            }
          } else {
            null
          }
          assert bytes.with_le(data, value, width, offset) == expected_le
          assert bytes.with_be(data, value, width, offset) == expected_be
        }
      }
    }
    for patch in [b"", b"x", b"xy", b"\x01\x02\x03\x04"] {
      for offset in [-1, 0, 1, 3, 4, 7, 8, 9] {
        let expected = if offset < 0 or offset + patch.len() > data.len() {
          null
        } else {
          bytes.concat([data[0..offset], patch, data[offset + patch.len()..]])
        }
        assert bytes.with_bytes(data, offset, patch) == expected
      }
    }
  }
}

test test_failed_writes_restore_the_receiver_before_fallback { |ctx|
  let script = test.temp_file(ctx, name: "byte-write-fallback.xsh", contents: bytes.from_text(r"""proc write(count: Int, width: Int = 4, offset: UInt = 3) -> Bytes {
  var data = b"\x00\x00\x00\x00"
  for index in range(count) {
    data = bytes.with_le(data, index, width, offset) ?? data
  }
  data
}

proc splice_patch(count: Int, offset: UInt) -> Bytes {
  var data = b"\x11\x22\x33\x44"
  for index in range(count) {
    data = bytes.with_bytes(data, offset, bytes.pack_le(index, 2)?) ?? data
  }
  data
}

print f"{write(3).hex()} {splice_patch(3, 3).hex()} {splice_patch(3, 2).hex()}"
"""))?
  let xsh = ctx.xsh_bin
  let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  for output in [direct, frames] {
    assert output.status.ok, output.stderr
    assert output.stdout == "00000000 11223344 11220200\n", output.stdout + output.stderr
  }
}
