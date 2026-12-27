pure write_at(data: Bytes, patch: Bytes, at: Int) -> Bytes {
  bytes.with_bytes(data, at, patch) ?? data
}

proc main(...argv: List[Bytes]) [env, error, io] {
  let size = env.int("XSH_BYTE_WRITE_HELPER_SIZE", 1000)?
  let mode = if !argv.is_empty() { argv[0] as Str as Int } else { env.int("XSH_BYTE_WRITE_HELPER_MODE", 0)? }
  var data = bytes.zero(1024)?
  let patch = b"\x01\x02\x03\x04"
  if mode == 0 {
    for index in range(size) {
      data = bytes.with_bytes(data, index % 1021, patch) ?? data
    }
  } else if mode == 1 {
    for index in range(size) {
      data = write_at(data, patch, index % 1021)
    }
  } else if mode == 3 {
    for index in range(size) {
      let next = bytes.with_bytes(data, index % 1021, patch)
      data = next ?? data
    }
  } else if mode == 4 {
    for index in range(size) {
      match index % 2 {
        0 => { data = bytes.with_bytes(data, index % 1021, patch) ?? data }
        else => { data = write_at(data, patch, index % 1021) }
      }
    }
  } else if mode == 5 {
    for index in range(size) {
      let before = data
      let old = before.byte_at(index % 1021)
      data = write_at(data, patch, index % 1021)
      assert before.byte_at(index % 1021) == old
    }
  } else if mode == 6 {
    for index in range(size) {
      let next = bytes.with_bytes(data, index % 1021, patch)
      data = next ?? data
      let before = data
      let failed = bytes.with_bytes(data, 1024, patch)
      data = failed ?? data
      assert data == before
    }
  } else if mode == 7 {
    for index in range(size) {
      let before = data
      let old = before.byte_at(index % 1021)
      let next = bytes.with_bytes(data, index % 1021, patch)
      data = next ?? data
      assert before.byte_at(index % 1021) == old
    }
  } else if mode == 8 {
    for index in range(size) {
      let next = bytes.with_bytes(data, index % 1021, patch)
      data = next ?? data
      assert next == data
    }
  } else if mode == 9 {
    for index in range(size) {
      let next = bytes.with_bytes(data, if index == 2 { break } else { index }, patch)
      data = next ?? data
    }
  }
  print f"{size} {data.byte_at(0) ?? -1} {data.byte_at(1) ?? -1} {data.byte_at(2) ?? -1} {data.byte_at(3) ?? -1} {data.len()}"
}
