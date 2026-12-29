# Optional byte reads inside a Result-returning proc must not copy the
# receiver. Mode 0 uses unpack_le, mode 1 uses read_le, through the same field
# reader shape.
error LinkError =
  Malformed(input: Str, message: Str)

pure outside(input: Str, at: Int) -> LinkError {
  LinkError.Malformed(input: input, message: f"{input}: field at {at} lies outside its data")
}

pure field_unpack_le(input: Str, data: Bytes, at: Int) -> Result[Int, LinkError] {
  if at < 0 or at >= data.len() or data.len() - at < 8 { Err(outside(input, at)) } else { Ok(bytes.unpack_le(data, width: 8, offset: at) ?? 0) }
}

pure field_read_le(input: Str, data: Bytes, at: Int) -> Result[Int, LinkError] {
  if at < 0 or at >= data.len() or data.len() - at < 8 { Err(outside(input, at)) } else { Ok(bytes.read_le(data, 8, at) ?? 0) }
}

proc main(...argv: List[Bytes]) [env, error, io] {
  let size = env.int("XSH_BYTE_READ_PROC_SIZE", 1000)?
  let mode = if !argv.is_empty() { argv[0] as Str as Int } else { env.int("XSH_BYTE_READ_PROC_MODE", 0)? }
  let data = bytes.from_ints([index % 251 for index in range(4096)])?
  var total = 0
  if mode == 0 {
    for index in range(size) {
      total += match field_unpack_le("x", data, index % 101) {
        Ok(value) => value % 1024,
        Err(_) => 0,
      }
    }
  } else {
    for index in range(size) {
      total += match field_read_le("x", data, index % 101) {
        Ok(value) => value % 1024,
        Err(_) => 0,
      }
    }
  }
  print f"{size} {total}"
}
