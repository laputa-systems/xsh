# Optional byte reads must allocate nothing, while Result-returning reads box
# their success value. Mode 0 uses unpack_le, mode 1 uses read_le, and any
# other mode runs the empty loop baseline at the same size.
proc main(...argv: List[Bytes]) [env, error, io] {
  let size = env.int("XSH_BYTE_READ_SIZE", 1000)?
  let mode = if !argv.is_empty() { argv[0] as Str as Int } else { env.int("XSH_BYTE_READ_MODE", 0)? }
  let data = b"\x01\x00\x00\x00\x02\x00\x00\x00\x03\x00\x00\x00\x04\x00\x00\x00"
  var total = 0
  if mode == 0 {
    for index in range(size) {
      total += bytes.unpack_le(data, width: 4, offset: index % 8) ?? 0
    }
  } else if mode == 1 {
    for index in range(size) {
      total += bytes.read_le(data, width: 4, offset: index % 8) ?? 0
    }
  }
  print f"{size} {total}"
}
