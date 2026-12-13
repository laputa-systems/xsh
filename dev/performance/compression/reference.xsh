##! Independent single-frame validation and header observations for the codec
##! workload.
##!
##! Neither product validates its own output: GNU `gzip` decodes and supplies
##! the gzip reference stream, and the fleet's ruzstd CLI decodes and supplies
##! the zstd one. Each validation compares every decoded byte with the input
##! and reads the frame header fields that the shootout records.

## The independent codec programs.
export type Oracles = {gzip: Path, ruzstd: Path}

const HEX_DIGITS = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f"]

# `data` as lowercase hex.
pure hex(data: Bytes) -> Str {
  let digits = collect {
    for index in range(data.len()) {
      let value = data.byte_at(index) ?? 0
      yield HEX_DIGITS[value / 16]
      yield HEX_DIGITS[value % 16]
    }
  }
  digits.join("")
}

# The little-endian integer of `width` bytes at `offset`.
pure little(data: Bytes, offset: Int, width: Int) -> Result[Int, Error] {
  bytes.unpack_le(data.slice(offset, width), width)
}

## The header fields of one gzip member or zstd frame: flags, mtime, OS,
## filename flag, CRC-32 and length modulo 2^32 for gzip; checksum flag,
## content size, dictionary and window for zstd.
export pure headers(algorithm: Str, data: Bytes) -> Result[Map[Any], Error] {
  let first = data.byte_at(3) ?? 0
  if algorithm == "gzip" {
    guard data.len() >= 18 and data.starts_with(b"\x1f\x8b\x08") else { fail "invalid gzip header" }
    return Ok({
      flags: first,
      mtime: little(data, 4, 4)?,
      os: data.byte_at(9) ?? 0,
      has_filename: first % 16 >= 8,
      crc32: hex(data.slice(data.len() - 8, 4)),
      size_mod_2_32: little(data, data.len() - 4, 4)?,
    })
  }

  guard data.len() >= 6 and data.starts_with(b"(\xb5/\xfd") else { fail "invalid zstd frame" }
  let descriptor = data.byte_at(4) ?? 0
  let window_byte = data.byte_at(5) ?? 0
  let single = descriptor / 32 % 2 == 1
  var offset = if single { 5 } else { 6 }
  var window = null
  if ! single {
    var base = 1024
    for _ in range(window_byte / 8) {
      base *= 2
    }

    window = base + base / 8 * (window_byte % 8)
  }

  let dictionary_bytes = [0, 1, 2, 4][descriptor % 4]
  let dictionary = if dictionary_bytes == 0 { 0 } else { little(data, offset, dictionary_bytes)? }
  offset += dictionary_bytes
  let size_bytes = [if single { 1 } else { 0 }, 2, 4, 8][descriptor / 64]
  var size = null
  if size_bytes > 0 {
    size = little(data, offset, size_bytes)? + (if size_bytes == 2 { 256 } else { 0 })
  }

  Ok({
    checksum: descriptor / 4 % 2 == 1,
    content_size: size,
    dict_id: dictionary,
    window_bytes: if single { size } else { window },
  })
}

## The standard output of `argv`, which must exit 0 within three minutes.
export proc checked(argv: List[Str]) -> Result[Bytes, Error] {
  guard ! argv.is_empty() else { fail "checked needs a program" }
  let program = argv[0]
  let arguments = argv[1..]
  let result = run.capture --bytes --timeout=180s $program @arguments
  let code = result.status.shell_code()?
  guard code == 0 else {
    let message = result.stderr[..400].utf8() ?? "a message that is not UTF-8"
    fail f"{fp"{program}".name()} exited {code}: {message}"
  }

  Ok(result.stdout)
}

## The independent stream of the file `plain`: GNU gzip at level 6 without a
## name or time, or ruzstd at its level 1. `directory` holds scratch files.
export proc reference_stream(algorithm: Str, plain: Path, oracles: Oracles, directory: Path) -> Result[Bytes, Error] {
  return checked([f"{oracles.gzip}", "-6", "-n", "-c", f"{plain}"]) when algorithm == "gzip"
  tempdir scratch at fp"{directory}/reference" {
    let target = fp"{scratch}/reference.zst"
    let _ = checked([f"{oracles.ruzstd}", "compress", "--level", "1", f"{plain}", f"{target}"])?
    target.read_bytes()?
  }
}

## Decodes `compressed` with the independent decoder, checks that it gives
## exactly `expected`, and returns its header fields.
export proc validate(
  algorithm: Str,
  compressed: Bytes,
  expected: Bytes,
  oracles: Oracles,
  directory: Path,
) -> Result[Map[Any], Error] {
  let decoded = tempdir scratch at fp"{directory}/validate" {
    let encoded = fp"{scratch}/encoded"
    encoded.write(compressed)
    if algorithm == "gzip" {
      checked([f"{oracles.gzip}", "-d", "-c", f"{encoded}"])?
    } else {
      let target = fp"{scratch}/decoded"
      let _ = checked([f"{oracles.ruzstd}", "decompress", f"{encoded}", f"{target}"])?
      target.read_bytes()?
    }
  }?
  guard decoded == expected else {
    fail f"{algorithm} independent decode differs: {decoded.len()} vs {expected.len()} bytes"
  }

  headers(algorithm, compressed)
}
