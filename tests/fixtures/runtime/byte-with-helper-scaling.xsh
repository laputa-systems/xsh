## Byte writes through a helper proc must hand the receiver over instead of
## copying it each call. Mode 0 writes in a proc loop, mode 1 calls a helper
## proc that returns the written bytes, and any other mode runs the empty loop.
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
  }
  print f"{size} {data.byte_at(0) ?? -1} {data.byte_at(1) ?? -1} {data.byte_at(2) ?? -1} {data.byte_at(3) ?? -1} {data.len()}"
}
