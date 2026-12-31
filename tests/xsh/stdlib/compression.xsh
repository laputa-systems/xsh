const PLAIN = b"hello hello hello compression sniff\n"

# Node zlib.deflateSync and deflateRawSync of Buffer.from("hello"), default level.
const ZLIB_HELLO = b"\x78\x9c\xcb\x48\xcd\xc9\xc9\x07\0\x06\x2c\x02\x15"
const RAW_HELLO = b"\xcb\x48\xcd\xc9\xc9\x07\0"

# Node gzipSync of Buffer.from("hello"), default level.
const GZIP_HELLO = b"\x1f\x8b\x08\0\0\0\0\0\0\x03\xcb\x48\xcd\xc9\xc9\x07\0\x86\xa6\x10\x36\x05\0\0\0"

# A child script that decodes standard input to standard output with the
# format named by its first argument, passing unrecognized input through when
# a second argument is present.
const DECODE_STDIN = r"""
let passing = args.len() > 1
compression.transform(null, null, args[0], decode: true, pass_through: passing)?
"""

type Ran = {status: Int, stdout: Bytes}

proc pack(ctx: TestContext, format: Str) [fs, error] -> Result[Bytes] {
  let root = test.temp_dir(ctx, name: f"pack-{format}")?
  let source = fp"{root}/plain"
  let packed = fp"{root}/packed"
  source.write(PLAIN)
  compression.transform(source, packed, format, metadata: false)
  packed.read_bytes()
}

proc decode_stdin(ctx: TestContext, format: Str, input: Bytes, force: Bool) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "decode-stdin")?
  let script = test.temp_file(ctx, name: "decode-stdin.xsh", contents: bytes.from_text(DECODE_STDIN))?
  let out = fp"{root}/out"
  let argv = [ctx.xsh_bin.display(), script.display(), "--", format].extend(if force { ["force"] } else { [] })
  let status = process.run(process.command_argv(ctx.xsh_bin, argv, root, {}, input, out, fp"{root}/err", timeout: 10s))?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?})
}

test test_compression_auto_detects_every_format_from_the_stream { |ctx|
  let root = test.temp_dir(ctx, name: "compression-auto")?
  for format in ["gzip", "bzip2", "xz", "lzma", "zstd"] {
    let packed = fp"{root}/plain.{format}"
    packed.write(pack(ctx, format)?)
    let decoded = fp"{root}/decoded.{format}"
    compression.transform(packed, decoded, "auto", decode: true)
    assert decoded.read_bytes()? == PLAIN, format
    let ran = decode_stdin(ctx, "auto", packed.read_bytes()?, false)?
    assert ran.status == 0, format
    assert ran.stdout == PLAIN, f"{format} from standard input"
  }
}

test test_compression_candidate_list_limits_detection { |ctx|
  let root = test.temp_dir(ctx, name: "compression-candidates")?
  for format in ["xz", "lzma"] {
    let ran = decode_stdin(ctx, "xz,lzma", pack(ctx, format)?, false)?
    assert ran.status == 0, format
    assert ran.stdout == PLAIN, format
  }
  # gzip is not a candidate, so its stream is unrecognized rather than decoded.
  let gzip = pack(ctx, "gzip")?
  let refused = decode_stdin(ctx, "xz,lzma", gzip, false)?
  assert refused.status != 0
  assert refused.stdout == b""
  # Forcing pass-through copies the unrecognized stream byte for byte.
  let forced = decode_stdin(ctx, "xz,lzma", gzip, true)?
  assert forced.status == 0
  assert forced.stdout == gzip
  let source = fp"{root}/plain.gz"
  source.write(gzip)
  test.error_kind(compression.transform(source, fp"{root}/out", "xz,lzma", decode: true), "compression-transform")
  assert ! fp"{root}/out".exists()?
}

test test_compression_detection_passes_unrecognized_input_through_only_when_asked { |ctx|
  let plain = b"not compressed\0\xff\n"
  for format in ["auto", "xz", "xz,lzma", "lzma", "gzip", "bzip2", "zstd"] {
    let forced = decode_stdin(ctx, format, plain, true)?
    assert forced.status == 0, format
    assert forced.stdout == plain, format
    let refused = decode_stdin(ctx, format, plain, false)?
    assert refused.status != 0, format
    assert refused.stdout == b"", format
  }
  # A named lzma stream is not recognized in a different container.
  let xz = pack(ctx, "xz")?
  let passed = decode_stdin(ctx, "lzma", xz, true)?
  assert passed.status == 0
  assert passed.stdout == xz
}

test test_compression_detected_lzma_header_is_strict_and_named_lzma_is_lenient { |ctx|
  # A plausible raw-lzma header whose dictionary size is neither 2^n nor
  # 2^n + 2^(n-1): detection will not claim it, but a caller that named lzma
  # still hands it to the lzma decoder, which rejects the junk body.
  let odd = bytes.concat([b"\x5d\x05\0\0\0", b"\xff\xff\xff\xff\xff\xff\xff\xff", b"junk junk"])
  let detected = decode_stdin(ctx, "xz,lzma", odd, true)?
  assert detected.status == 0
  assert detected.stdout == odd
  let named = decode_stdin(ctx, "lzma", odd, true)?
  assert named.status != 0
  assert named.stdout != odd
}

test test_compression_detection_contract_errors { |ctx|
  let root = test.temp_dir(ctx, name: "compression-auto-errors")?
  let source = fp"{root}/plain"
  source.write(PLAIN)
  # Encoding has no input to inspect, so it needs one explicit format.
  test.error_kind(compression.transform(source, fp"{root}/a", "auto"), "compression-transform")
  test.error_kind(compression.transform(source, fp"{root}/b", "xz,lzma"), "compression-transform")
  test.error_kind(compression.transform(source, null, "xz,auto", decode: true), "compression-transform")
  test.error_kind(compression.transform(source, null, "xz,", decode: true), "compression-transform")
  # Lzip streams are recognized but cannot be decoded here.
  let lzip = fp"{root}/plain.lz"
  lzip.write(b"LZIP\x01\x0c\0\0\0\0\0\0\0\0\0")
  test.error_kind(compression.transform(lzip, null, "auto", decode: true), "compression-transform")
}

test test_compression_deflate_node_vectors_in_both_directions { |ctx|
  let root = test.temp_dir(ctx, name: "deflate-vectors")?
  let source = fp"{root}/plain"
  source.write(b"hello")
  for format in ["zlib", "deflate-raw"] {
    let vector = if format == "zlib" { ZLIB_HELLO } else { RAW_HELLO }
    let packed = fp"{root}/plain.{format}"
    compression.transform(source, packed, format)
    assert packed.read_bytes()? == vector, format
    compression.transform(packed, null, format, decode: true, test: true)
    let ran = decode_stdin(ctx, format, vector, false)?
    assert ran.status == 0, format
    assert ran.stdout == b"hello", format
    let forced = decode_stdin(ctx, format, vector, true)?
    assert forced.status != 0, format
    test.error_kind(compression.transform(packed, null, "auto", decode: true, test: true), "compression-transform")
  }
}

test test_compression_deflate_binary_and_empty_streams { |ctx|
  let root = test.temp_dir(ctx, name: "deflate-binary")?
  let source = fp"{root}/plain"
  let packed = fp"{root}/packed"
  let decoded = fp"{root}/decoded"
  for data in [b"", b"\0\xff\x80\n".repeat(40000)?] {
    source.write(data)
    for format in ["zlib", "deflate-raw"] {
      for level in [0, 9] {
        compression.transform(source, packed, format, level:, overwrite: true)
        compression.transform(packed, decoded, format, decode: true, overwrite: true)
        assert decoded.read_bytes()? == data, format
      }
    }
  }
}

test test_compression_deflate_rejects_wrong_framing_truncation_and_trailing_data { |ctx|
  let root = test.temp_dir(ctx, name: "deflate-errors")?
  let packed = fp"{root}/packed"
  let destination = fp"{root}/existing"
  destination.write(b"keep")
  for format in ["zlib", "deflate-raw"] {
    let vector = if format == "zlib" { ZLIB_HELLO } else { RAW_HELLO }
    let other = if format == "zlib" { RAW_HELLO } else { ZLIB_HELLO }
    for bad in [b"", other, vector[0..vector.len() - 1], bytes.concat([vector, b"junk"])] {
      packed.write(bad)
      test.error_kind(compression.transform(packed, destination, format, decode: true, overwrite: true), "compression-transform")
      assert destination.read_bytes()? == b"keep", format
    }
    test.error_kind(compression.transform(packed, null, f"gzip,{format}", decode: true, test: true), "compression-transform")
    test.error_kind(compression.transform(packed, destination, format, level: 10, overwrite: true), "compression-transform")
  }
  # Last byte of the Adler-32 trailer changed.
  packed.write(b"\x78\x9c\xcb\x48\xcd\xc9\xc9\x07\0\x06\x2c\x02\x14")
  test.error_kind(compression.transform(packed, null, "zlib", decode: true, test: true), "compression-transform")
}

pure inflate(data: Bytes, max_bytes: UInt) -> Result[Bytes, ArchiveError] {
  compression.decompress(data, .Zlib, max_bytes:)
}

test test_compression_in_memory_decodes_node_vectors_and_round_trips {
  assert inflate(ZLIB_HELLO, 5)? == b"hello"
  assert compression.decompress(RAW_HELLO, .Deflate, max_bytes: 5)? == b"hello"
  assert compression.decompress(GZIP_HELLO, .Gzip, max_bytes: 5)? == b"hello"
  assert compression.decompress(bytes.concat([GZIP_HELLO, GZIP_HELLO]), .Gzip, max_bytes: 10)? == b"hellohello"
  let plain = bytes.from_text("0123456789abcdef".repeat(8192)?)
  for level in [0, 1, 6, 9] {
    let packed = compression.compress(plain, .Deflate, level:)?
    assert compression.decompress(packed, .Deflate, max_bytes: plain.len())? == plain
  }
  let packed = compression.compress(b"", .Gzip)?
  assert compression.decompress(packed, .Gzip, max_bytes: 0)? == b""
}

test test_compression_in_memory_matches_the_file_transform { |ctx|
  let root = test.temp_dir(ctx, name: "compression-memory")?
  let plain = fp"{root}/plain"
  let packed = fp"{root}/packed"
  plain.write(PLAIN)
  compression.transform(plain, packed, "zlib")
  assert compression.compress(PLAIN, .Zlib)? == packed.read_bytes()?
  compression.transform(plain, packed, "gzip", metadata: false, overwrite: true)
  assert compression.compress(PLAIN, .Gzip)? == packed.read_bytes()?
}

test test_compression_in_memory_failures_are_typed {
  let bomb = compression.compress(b"\0".repeat(4MiB)?, .Gzip)?
  assert bomb.len() < 8KiB
  assert compression.decompress(bomb, .Gzip, max_bytes: 4MiB - 1) is Err(.Limit {..})
  assert inflate(ZLIB_HELLO, 4) is Err(.Limit {..})
  assert inflate(ZLIB_HELLO[..8], 5) is Err(.Truncated {..})
  assert inflate(bytes.concat([ZLIB_HELLO, b"x"]), 5) is Err(.Corrupt {..})
  assert inflate(RAW_HELLO, 5) is Err(.Corrupt {..})
  assert compression.compress(b"x", .Zlib, level: 10) is Err(.Options {..})
}

test test_compression_in_memory_zstd_refers_back_into_a_prefix {
  let old = bytes.from_text([f"{n}" for n in range(40000)].join(" "))
  let new = bytes.concat([old[..100000], b"changed", old[100000..]])
  let alone = compression.compress(new, .Zstd, level: 19)?
  let packed = compression.compress(new, .Zstd, prefix: old)?
  assert alone.len() > 10KiB
  assert packed.len() < 1KiB
  assert compression.decompress(alone, .Zstd, max_bytes: new.len())? == new
  assert compression.decompress(packed, .Zstd, max_bytes: new.len(), prefix: old)? == new
  assert compression.decompress(packed, .Zstd, max_bytes: new.len()) is Err(.Corrupt {..})
  assert compression.decompress(packed, .Zstd, max_bytes: new.len() - 1, prefix: old) is Err(.Limit {..})
  assert compression.decompress(packed[..packed.len() - 1], .Zstd, max_bytes: new.len(), prefix: old) is Err(.Truncated {..})
  assert compression.compress(b"x", .Gzip, prefix: old) is Err(.Options {..})
  assert compression.compress(b"x", .Zstd, level: 23) is Err(.Options {..})
}
