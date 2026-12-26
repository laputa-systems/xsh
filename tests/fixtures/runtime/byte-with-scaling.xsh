## In-place byte writes must allocate nothing, while rebuilding a section from
## slices and bytes.concat allocates every iteration. Mode 0 writes in place,
## mode 1 rebuilds with bytes.concat, and any other mode runs the empty loop.
proc main(...argv: List[Bytes]) [env, error, io] {
  let size = env.int("XSH_BYTE_WRITE_SIZE", 1000)?
  let mode = if !argv.is_empty() { argv[0] as Str as Int } else { env.int("XSH_BYTE_WRITE_MODE", 0)? }
  var data = bytes.zero(1024)?
  if mode == 0 {
    for index in range(size) {
      data = bytes.with_le(data, index, 4, index % 1021) ?? data
    }
  } else if mode == 1 {
    for index in range(size) {
      let at = index % 1021
      data = bytes.concat([data[0..at], bytes.pack_le(index, 4)?, data[(at + 4)..]])
    }
  }
  print f"{size} {data.byte_at(0) ?? -1} {data.byte_at(1) ?? -1} {data.byte_at(2) ?? -1} {data.byte_at(3) ?? -1} {data.len()}"
}
