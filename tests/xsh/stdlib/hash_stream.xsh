error Producer = Stopped(message: Str)

stream header_then_body(root: FsRoot, rel: RelPath, header: Str) [fs, error] -> Stream[Bytes] {
  yield bytes.from_text(header)
  yield @root.read_chunks(rel)?
}

stream fails_after(prefix: Bytes, marker: Path) [fs, error] -> Stream[Bytes] {
  defer marker.write("closed")?
  yield prefix
  yield Err(Producer.Stopped("source went away"))?
}

stream never_pulled(marker: Path) [fs, error] -> Stream[Bytes] {
  marker.write("pulled")?
  yield b"x"
}

test test_digest_stream_over_confined_chunks_matches_the_path_hasher { |ctx|
  let dir = test.temp_dir(ctx, name: "digest-stream")?
  let root = fs.open_root(dir)?
  root.write(p"big", bytes.concat([bytes.zero(200000)?, b"tail"]))?
  root.write(p"empty", b"")?
  let big = fp"{dir}/big"
  assert hash.digest_stream(root.read_chunks(p"big")?, "sha256")?.hex() == hash.sha256(big)?.hex()
  assert hash.digest_stream(root.read_chunks(p"big")?, "sha3", length: 256)?.hex() == hash.digest_file(big, "sha3", length: 256)?.hex()
  assert hash.digest_stream(root.read_chunks(p"empty")?, "sha256")?.hex() == hash.sha256(b"").hex()
  let chunks = root.read_chunks(p"big")?.collect()
  assert chunks.len() == 4
  assert [chunk.len() for chunk in chunks] == [65536, 65536, 65536, 3396]
}

test test_digest_stream_hashes_headers_and_bodies_as_one_input { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "digest-stream-headers")?)?
  root.write(p"data", "abc")?
  let digest = hash.digest_stream(header_then_body(root, p"data", "F . 644 3\n"), "sha256")?
  assert digest.hex() == hash.sha256(b"F . 644 3\nabc").hex()
}

test test_digest_stream_returns_a_producer_failure_and_no_digest { |ctx|
  let marker = test.temp_path(ctx, name: "closed")
  let outcome = hash.digest_stream(fails_after(b"partial", marker), "sha256")
  match outcome {
    Ok(_) => assert false, "incomplete input produced a digest"
    Err(failure) => assert "source went away" in failure.message, failure.message
  }
  assert marker.read_text()? == "closed"
}

test test_digest_stream_rejects_an_algorithm_before_pulling { |ctx|
  let marker = test.temp_path(ctx, name: "pulled")
  test.error_kind(hash.digest_stream(never_pulled(marker), "crc"), "hash-algorithm")
  test.error_kind(hash.digest_stream(never_pulled(marker), "sha3"), "hash-length")
  assert !marker.exists()?
}

test test_digest_stream_returns_a_mid_stream_read_failure {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("reading /proc/self/mem at offset zero fails only on Linux")
    return
  }
  let self_dir = fs.open_root(p"/proc/self")?
  let failed = hash.digest_stream(self_dir.read_chunks(p"mem")?, "sha256")
  test.error_kind(failed, "fs-root-read")
  if let Err(failure) = failed { assert failure.errno == 5 }
}

test test_read_chunks_keeps_the_root_boundary_and_refuses_non_regular_entries { |ctx|
  test.timeout(ctx, 10s)
  let dir = test.temp_dir(ctx, name: "read-chunks-boundary")?
  let root = fs.open_root(dir)?
  root.mkdir(p"sub")?
  root.write(p"sub/file", "inside")?
  root.symlink(target: p"sub/file", path: p"inside")?
  root.symlink(target: p"/etc/hostname", path: p"outside")?
  root.symlink(target: p"../..", path: p"up")?
  fs.mkfifo(fp"{dir}/fifo", 0o600)
  assert hash.digest_stream(root.read_chunks(p"inside")?, "sha256")?.hex() == hash.sha256(b"inside").hex()
  test.error_kind(root.read_chunks(p"outside"), "fs-root-read")
  test.error_kind(root.read_chunks(p"up/etc/hostname"), "fs-root-read")
  test.error_kind(root.read_chunks(p"missing"), "fs-root-read")
  test.error_kind(root.read_chunks(p"sub"), "not-regular-file")
  test.error_kind(root.read_chunks(p"fifo"), "not-regular-file")
}
