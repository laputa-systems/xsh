test test_read_prefix_returns_at_most_count_bytes_of_a_file { |ctx|
  let root = test.temp_dir(ctx, name: "read-prefix")?
  let longer = fp"{root}/longer"
  let exact = fp"{root}/exact"
  let short = fp"{root}/short"
  let empty = fp"{root}/empty"
  longer.write("PK\x03\x04 and the rest of the archive")
  exact.write("abcd")
  short.write("ab")
  empty.write("")

  assert longer.read_prefix(4)? == b"PK\x03\x04"
  assert longer.read_prefix(0)? == b""
  assert exact.read_prefix(4)? == b"abcd"
  assert exact.read_prefix(1000)? == b"abcd"
  assert short.read_prefix(4)? == b"ab"
  assert empty.read_prefix(4)? == b""
  assert empty.read_prefix(0)? == b""
}

test test_read_prefix_follows_links_like_read_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "read-prefix-links")?
  let target = fp"{root}/target"
  let link = fp"{root}/link"
  let dangling = fp"{root}/dangling"
  target.write("abcdef")
  link.symlink(to: target)
  dangling.symlink(to: fp"{root}/absent")

  assert link.read_prefix(3)? == b"abc"
  test.error_kind(dangling.read_prefix(3), "fs-read")
  test.error_kind(fp"{root}/absent".read_prefix(3), "fs-read")
}

test test_read_prefix_rejects_a_negative_count { |ctx|
  let file = test.temp_file(ctx, contents: b"abcd")?
  test.error_kind(file.read_prefix(-1), "fs-read")
}

test test_read_prefix_fails_on_a_directory { |ctx|
  let root = test.temp_dir(ctx, name: "read-prefix-dir")?
  test.error_kind(root.read_prefix(4), "fs-read")
  test.error_kind(root.read_bytes(), "fs-read")
}

test test_read_prefix_never_reads_past_count {
  assert p"/dev/zero".read_prefix(4)? == b"\0\0\0\0"
}

test test_read_prefix_of_a_fifo_ends_at_the_writers_end_of_file { |ctx|
  let root = test.temp_dir(ctx, name: "read-prefix-fifo")?
  let fifo = fp"{root}/fifo"
  fs.mkfifo(fifo, 0o600)
  let writer = spawn run sh -c "printf abc > \"$1\"" sh $fifo ?
  assert fifo.read_prefix(10)? == b"abc"
  let status = wait writer?
  assert status.ok

  let longer = spawn run sh -c "printf abcdef > \"$1\"" sh $fifo ?
  assert fifo.read_prefix(4)? == b"abcd"
  let _ = wait longer?
}
