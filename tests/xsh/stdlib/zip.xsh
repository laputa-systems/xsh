use stdlib.zip

pure fixture() -> Result[Bytes, Error] {
  "UEsDBAoAAAAAABwEn10gMDo2BgAAAAYAAAAFAAAAYS50eHRoZWxsbwpQSwMECgAAAAAAHASfXahhON0GAAAABgAAAAUAAABiLnR4dHdvcmxkClBLAQIeAwoAAAAAABwEn10gMDo2BgAAAAYAAAAFAAAAAAAAAAAAAACkgQAAAABhLnR4dFBLAQIeAwoAAAAAABwEn12oYTjdBgAAAAYAAAAFAAAAAAAAAAAAAACkgSkAAABiLnR4dFBLBQYAAAAAAgACAGYAAABSAAAAAAA=".base64_decode()
}

test test_stored_member_matches_rawzip_with_a_byte_budget { |ctx|
  let data = fixture()?
  let destination = test.temp_path(ctx, name: "reference")
  archive.extract(data, destination, .Zip)
  assert zip.stored_member(data, 0, 6)? == (destination / "a.txt").read_bytes()?
  assert zip.stored_member(bytes.concat([b"stub", data]), 1, 6)? == (destination / "b.txt").read_bytes()?
  assert zip.stored_member(data, 0, 5) is Err(zip.ZipError.Limit {..})
  assert zip.stored_member(data, -1, 6) is Err(zip.ZipError.Limit {..})
  assert zip.stored_member(data, 2, 6) is Err(zip.ZipError.Limit {..})
}

test test_stored_member_rejects_corrupt_and_unsupported_payloads {
  let data = fixture()?
  for offset in [0, 6, 8, 14, 18, 22, 26, 28, 30, 35, 40] {
    let changed = bytes.with_bytes(data, offset, b"\xff") ?? b""
    assert zip.stored_member(changed, 0, 6) is Err(zip.ZipError.Corrupt {..})
  }
  for offset in [90, 92] {
    let changed = bytes.with_bytes(data, offset, b"\x08") ?? b""
    assert zip.stored_member(changed, 0, 6) is Err(zip.ZipError.Unsupported {..})
  }
  let alias = bytes.with_le(data, 0, 4, offset: 133 + 42) ?? b""
  assert zip.stored_member(alias, 0, 6) is Err(zip.ZipError.Corrupt {..})
}

test test_classic_directory_matches_rawzip_listing {
  let data = fixture()?
  let directory = zip.directory(data)?
  assert directory.entries.len() == 2
  assert directory.offset == 82
  assert directory.size == 102
  assert directory.comment == b""
  let a = directory.entries[0]
  let b = directory.entries[1]
  assert a.name == b"a.txt"
  assert a.compressed_size == 6 and a.uncompressed_size == 6
  assert a.method == 0 and a.crc32 == 909783072
  assert a.local_header_offset == 0
  assert b.name == b"b.txt"
  assert b.local_header_offset == 41
  assert b.crc32 == 3711459752
  let reference = archive.list(data, .Zip)?.collect()
  assert [item.path.bytes() for item in reference] == [item.name for item in directory.entries]
  assert reference[0].size == 6 and reference[1].size == 6
}

test test_directory_preserves_raw_names_and_comments {
  let data = fixture()?
  let eocd = data.len() - 22
  let changed = bytes.with_bytes(data, 128, b"\xff.txt") ?? b""
  let commented = bytes.concat([bytes.with_le(changed, 4, 2, offset: eocd + 20) ?? b"", b"note"])
  let directory = zip.directory(commented)?
  assert directory.entries[0].name == b"\xff.txt"
  assert directory.comment == b"note"
}

test test_directory_finds_prepended_zip {
  let data = bytes.concat([b"stub", fixture()?])
  let directory = zip.directory(data)?
  assert directory.offset == 86
  assert directory.base_offset == 4
  assert directory.entries[0].local_header_offset == 4
  assert directory.entries[1].local_header_offset == 45
  assert archive.list(data, .Zip)?.collect().len() == directory.entries.len()
}

test test_empty_directory_and_corruption {
  let empty = b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"
  assert zip.directory(empty)?.entries.is_empty()
  let data = fixture()?
  assert zip.directory(data[..data.len() - 1]) is Err(zip.ZipError.Corrupt {..})
  assert zip.directory(b"not a zip") is Err(zip.ZipError.Corrupt {..})
  let count_mismatch = bytes.with_le(data, 3, 2, offset: data.len() - 22 + 10) ?? b""
  assert zip.directory(count_mismatch) is Err(zip.ZipError.Corrupt {..})
  let oversized_name = bytes.with_le(data, 65535, 2, offset: 82 + 28) ?? b""
  assert zip.directory(oversized_name) is Err(zip.ZipError.Corrupt {..})
}

test test_missing_zip64_metadata_and_multidisk {
  let data = fixture()?
  let eocd = data.len() - 22
  let zip64 = bytes.with_le(data, 65535, 2, offset: eocd + 10) ?? b""
  assert zip.directory(zip64) is Err(zip.ZipError.Corrupt {..})
  let multidisk = bytes.with_le(data, 1, 2, offset: eocd + 4) ?? b""
  assert zip.directory(multidisk) is Err(zip.ZipError.Unsupported {..})
  let zip64_entry = bytes.with_le(data, 4294967295, 4, offset: 82 + 20) ?? b""
  assert zip.directory(zip64_entry) is Err(zip.ZipError.Corrupt {..})
}

test test_entry_extra_and_comment_are_preserved {
  let data = fixture()?
  let extra = b"\x0a\x00\x02\x00ok"
  let comment = b"xy"
  let expanded = bytes.concat([data[..133], extra, comment, data[133..]])
  let extra_length = bytes.with_le(expanded, 6, 2, offset: 82 + 30) ?? b""
  let comment_length = bytes.with_le(extra_length, 2, 2, offset: 82 + 32) ?? b""
  let changed = bytes.with_le(comment_length, 110, 4, offset: expanded.len() - 22 + 12) ?? b""
  let directory = zip.directory(changed)?
  assert directory.entries[0].extra == extra
  assert directory.entries[0].comment == comment
  assert archive.list(changed, .Zip)?.collect().len() == 2
  let malformed = bytes.with_le(changed, 3, 2, offset: 133 + 2) ?? b""
  assert zip.directory(malformed) is Err(zip.ZipError.Corrupt {..})
  let zip64 = bytes.with_le(changed, 1, 2, offset: 133) ?? b""
  assert zip.directory(zip64)?.entries[0].extra == (bytes.with_le(extra, 1, 2) ?? b"")
}

test test_archive_comment_with_end_signature {
  let data = fixture()?
  let comment = b"prePK\x05\x06tail"
  let changed = bytes.with_le(data, comment.len(), 2, offset: data.len() - 2) ?? b""
  let directory = zip.directory(bytes.concat([changed, comment]))?
  assert directory.entries.len() == 2
  assert directory.comment == comment
}

test test_archive_comment_ending_in_an_empty_end_record {
  let data = fixture()?
  let comment = bytes.concat([b"PK\x05\x06", bytes.zero(18)?])
  let changed = bytes.with_le(data, comment.len(), 2, offset: data.len() - 2) ?? b""
  let directory = zip.directory(bytes.concat([changed, comment]))?
  assert directory.entries.len() == 2
  assert directory.comment == comment
}

test test_malformed_zip64_locator_is_corrupt {
  let data = fixture()?
  let end = data.len() - 22
  let record = bytes.concat([b"PK\x06\x06", bytes.zero(52)?])
  let locator = bytes.concat([b"PK\x06\x07", bytes.pack_le(0, 4)?, bytes.pack_le(end, 4)?, bytes.pack_le(0, 4)?, bytes.pack_le(1, 4)?])
  let changed = bytes.concat([data[..end], record, locator, data[end..]])
  assert zip.directory(changed) is Err(zip.ZipError.Corrupt {..})
}

pure fixture_zip64() -> Result[Bytes, Error] {
  let data = fixture()?
  let extra = bytes.concat([b"\x01\x00\x18\x00", bytes.pack_le(6, 8)?, bytes.pack_le(6, 8)?, bytes.pack_le(0, 8)?])
  let offset_extra = bytes.concat([b"\x01\x00\x08\x00", bytes.pack_le(41, 8)?])
  let expanded = bytes.concat([data[..133], extra, data[133..184], offset_extra, data[184..]])
  let a = bytes.with_le(expanded, 28, 2, offset: 82 + 30) ?? b""
  let b = bytes.with_le(a, 4294967295, 4, offset: 82 + 20) ?? b""
  let c = bytes.with_le(b, 4294967295, 4, offset: 82 + 24) ?? b""
  let first_offset = bytes.with_le(c, 4294967295, 4, offset: 82 + 42) ?? b""
  let second_length = bytes.with_le(first_offset, 12, 2, offset: 133 + 28 + 30) ?? b""
  let d = bytes.with_le(second_length, 4294967295, 4, offset: 133 + 28 + 42) ?? b""
  let end = d.len() - 22
  let record = bytes.concat([b"PK\x06\x06", bytes.pack_le(44, 8)?, bytes.pack_le(45, 2)?, bytes.pack_le(45, 2)?, bytes.zero(8)?, bytes.pack_le(2, 8)?, bytes.pack_le(2, 8)?, bytes.pack_le(142, 8)?, bytes.pack_le(82, 8)?])
  let locator = bytes.concat([b"PK\x06\x07", bytes.pack_le(0, 4)?, bytes.pack_le(end, 8)?, bytes.pack_le(1, 4)?])
  let tail = bytes.concat([d[end..end + 8], bytes.pack_le(65535, 2)?, bytes.pack_le(65535, 2)?, bytes.pack_le(4294967295, 4)?, bytes.pack_le(4294967295, 4)?, d[end + 20..]])
  bytes.concat([d[..end], record, locator, tail])
}

test test_zip64_directory_and_entry_match_rawzip {
  let data = fixture_zip64()?
  let directory = zip.directory(data)?
  let reference = archive.list(data, .Zip)?.collect()
  assert directory.offset == 82 and directory.size == 142
  assert [entry.name for entry in directory.entries] == [item.path.bytes() for item in reference]
  assert directory.entries[0].uncompressed_size == 6 and reference[0].size == 6
  assert directory.entries[1].uncompressed_size == 6 and reference[1].size == 6
  assert directory.entries[0].compressed_size == 6
  assert directory.entries[0].local_header_offset == 0
  assert directory.entries[1].local_header_offset == 41
}

test test_zip64_limits_and_truncation {
  let data = fixture_zip64()?
  let locator = data.len() - 42
  let record = locator - 56
  let bad_locator = bytes.with_le(data, record + 1, 8, offset: locator + 8) ?? b""
  assert zip.directory(bad_locator) is Err(zip.ZipError.Corrupt {..})
  let bad_size = bytes.with_le(data, 43, 8, offset: record + 4) ?? b""
  assert zip.directory(bad_size) is Err(zip.ZipError.Corrupt {..})
  let multi = bytes.with_le(data, 2, 4, offset: locator + 16) ?? b""
  assert zip.directory(multi) is Err(zip.ZipError.Unsupported {..})
  let too_large = bytes.with_le(data, 2147483648, 4, offset: record + 44) ?? b""
  assert zip.directory(too_large) is Err(zip.ZipError.Unsupported {..})
  let truncated_extra = bytes.with_le(data, 16, 2, offset: 82 + 30) ?? b""
  assert zip.directory(truncated_extra) is Err(zip.ZipError.Corrupt {..})
  let entry_disk = bytes.with_le(data, 1, 2, offset: 82 + 34) ?? b""
  assert zip.directory(entry_disk) is Err(zip.ZipError.Unsupported {..})
  let missing_disk = bytes.with_le(data, 65535, 2, offset: 82 + 34) ?? b""
  assert zip.directory(missing_disk) is Err(zip.ZipError.Corrupt {..})
}
