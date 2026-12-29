test test_failed_host_operations_carry_errno { |ctx|
  let root = test.temp_dir(ctx, name: "fs-errno")?
  let missing = fp"{root}/missing"
  let source = fp"{root}/source"
  source.write("x")

  let read = missing.read_text()
  assert read is Err(is NotFound)
  if let Err(failure) = read {
    assert failure.errno == 2
  }

  let linked = fs.link(source, source)
  assert linked is Err(_)
  if let Err(failure) = linked {
    assert failure.errno == 17
  }

  let fifo = fs.mkfifo(fp"{root}/no-such-dir/fifo", 0o600)
  assert fifo is Err(_)
  if let Err(failure) = fifo {
    assert failure.errno == 2
  }

  let refused = source.copy(to: source)
  assert refused is Err(_)
  if let Err(failure) = refused {
    assert failure.errno == null
  }
}

test test_stat_reports_every_lstat_field { |ctx|
  let root = test.temp_dir(ctx, name: "fs-stat")?
  let file = fp"{root}/file"
  file.write("hello")
  let st = fs.stat(file)?
  assert st.kind == "file"
  assert st.size == 5
  assert st.nlink == 1
  assert st.mode.bit_and(0o170000) == 0o100000
  assert st.mode.bit_and(0o7777) == 0o666.clear_bits(fs.umask()?)
  assert st.uid == applet.current_euid()
  assert st.blksize > 0
  assert st.ino > 0
  assert st.rdev == 0
  assert st.mtime_ns > 1600000000000000000
  assert st.ctime_ns >= st.mtime_ns
  assert (st.birth_ns ?? st.mtime_ns) > 0

  assert fs.stat(root)?.kind == "dir"
  assert fs.stat(p"/dev/null")?.kind == "char"
}

test test_stat_resolves_relative_paths_against_the_evaluator_directory { |ctx|
  let root = test.temp_dir(ctx, name: "fs-stat-relative")?
  fp"{root}/inner".mkdir()
  fp"{root}/inner/file".write("abc")
  fp"{root}/file".write("a")
  cd (root) {
    assert fs.stat(p"file")?.size == 1
    assert fs.stat(p"inner/file")?.size == 3
    cd (fp"{root}/inner") {
      assert fs.stat(p"file")?.size == 3
      assert fs.stat(p"../file")?.size == 1
    }
    assert fs.stat(p"file")?.size == 1
  }
  assert fs.stat(p"missing-relative-operand") is Err(_)
}

test test_stat_follows_symlinks_only_when_asked { |ctx|
  let root = test.temp_dir(ctx, name: "fs-stat-link")?
  let file = fp"{root}/file"
  let link = fp"{root}/link"
  let dangling = fp"{root}/dangling"
  file.write("hello")
  link.symlink(to: p"file")
  dangling.symlink(to: p"nowhere")

  let lstat = fs.stat(link)?
  assert lstat.kind == "symlink"
  assert lstat.size == 4
  assert lstat.ino != fs.stat(file)?.ino

  let followed = fs.stat(link, follow_symlinks: true)?
  assert followed.kind == "file"
  assert followed.ino == fs.stat(file)?.ino

  assert fs.stat(dangling)?.kind == "symlink"
  let broken = fs.stat(dangling, follow_symlinks: true)
  assert broken is Err(is NotFound)
  if let Err(failure) = broken {
    assert failure.errno == 2
  }
}

test test_stat_names_fifo_socket_and_hard_link_identity { |ctx|
  let root = test.temp_dir(ctx, name: "fs-stat-kinds")?
  let file = fp"{root}/file"
  let hard = fp"{root}/hard"
  file.write("x")
  fs.link(file, hard)
  let first = fs.stat(file)?
  let second = fs.stat(hard)?
  assert first.dev == second.dev
  assert first.ino == second.ino
  assert first.nlink == 2
  assert second.nlink == 2

  fs.mkfifo(fp"{root}/fifo", 0o600)
  assert fs.stat(fp"{root}/fifo")?.kind == "fifo"
  if system.uname()?.sysname == "Linux" {
    fs.mknod(fp"{root}/socket", "socket", 0o600)
    assert fs.stat(fp"{root}/socket")?.kind == "socket"
  }
}

test test_set_times_sets_nanosecond_values_and_omits_the_rest { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-times")?
  let file = fp"{root}/file"
  file.write("x")

  fs.set_times(file, atime_ns: 1700000000123456789, mtime_ns: 1600000000987654321)
  let both = fs.stat(file)?
  assert both.atime_ns == 1700000000123456789
  assert both.mtime_ns == 1600000000987654321

  fs.set_times(file, mtime_ns: 1500000000000000001)
  let mtime_only = fs.stat(file)?
  assert mtime_only.atime_ns == 1700000000123456789
  assert mtime_only.mtime_ns == 1500000000000000001

  fs.set_times(file)
  assert fs.stat(file)?.mtime_ns == 1500000000000000001

  fs.set_times(file, mtime_ns: -1500000000)
  assert fs.stat(file)?.mtime_ns == -1500000000
}

test test_set_times_sec_and_nsec_set_instants_the_nanosecond_count_cannot_hold { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-times-sec")?
  let file = fp"{root}/file"
  file.write("x")

  fs.set_times(file, atime_sec: 1700000000, atime_nsec: 123456789, mtime_sec: 1600000000)
  let both = fs.stat(file)?
  assert both.atime_ns == 1700000000123456789
  assert both.mtime_ns == 1600000000000000000

  fs.set_times(file, mtime_sec: -62167219200)
  let year_zero = fs.stat(file)?
  assert year_zero.atime_ns == 1700000000123456789
  assert year_zero.mtime_ns < -2000000000000000000

  let mixed = fs.set_times(file, mtime_ns: 1, mtime_sec: 1)
  assert mixed is Err(_)
  test.error_kind(mixed, "fs-set-times")
  let orphan = fs.set_times(file, atime_nsec: 5)
  assert orphan is Err(_)
  test.error_kind(orphan, "fs-set-times")
  let range = fs.set_times(file, atime_sec: 1, atime_nsec: 1000000000)
  assert range is Err(_)
  test.error_kind(range, "fs-set-times")
}

test test_set_times_now_uses_the_kernel_clock { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-times-now")?
  let file = fp"{root}/file"
  # Malware scanners on macOS read a file that was just written, which moves its
  # access time. An empty file has nothing to read.
  file.write("")
  fs.set_times(file, atime_ns: 1000000000, mtime_ns: 2000000000)

  fs.set_times(file, mtime_now: true)
  let touched = fs.stat(file)?
  assert touched.atime_ns == 1000000000
  assert touched.mtime_ns > 1600000000000000000

  fs.set_times(file, atime_now: true)
  let read = fs.stat(file)?
  assert read.atime_ns > 1600000000000000000
  assert read.mtime_ns == touched.mtime_ns

  let both = fs.set_times(file, atime_ns: 1, atime_now: true)
  assert both is Err(_)
  test.error_kind(both, "fs-set-times")
}

test test_set_times_nofollow_changes_the_link_not_its_target { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-times-link")?
  let file = fp"{root}/file"
  let link = fp"{root}/link"
  file.write("x")
  link.symlink(to: p"file")
  fs.set_times(file, atime_ns: 1000000000, mtime_ns: 1000000000)

  fs.set_times(link, atime_ns: 3000000000, mtime_ns: 3000000000)
  assert fs.stat(link)?.mtime_ns == 3000000000
  assert fs.stat(file)?.mtime_ns == 1000000000

  fs.set_times(link, mtime_ns: 4000000000, follow_symlinks: true)
  assert fs.stat(file)?.mtime_ns == 4000000000
  assert fs.stat(link)?.mtime_ns == 3000000000
}

test test_set_owner_changes_both_ids_and_leaves_null_alone { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-owner")?
  let file = fp"{root}/file"
  let link = fp"{root}/link"
  file.write("x")
  link.symlink(to: p"file")
  let before = fs.stat(file)?

  fs.set_owner(file)
  fs.set_owner(file, uid: before.uid, gid: before.gid)
  assert fs.stat(file)?.uid == before.uid

  if applet.current_euid() == 0 {
    fs.set_owner(file, uid: 12345, gid: 54321)
    let changed = fs.stat(file)?
    assert changed.uid == 12345
    assert changed.gid == 54321

    fs.set_owner(file, gid: 777)
    assert fs.stat(file)?.uid == 12345
    assert fs.stat(file)?.gid == 777

    fs.set_owner(link, uid: 4242)
    assert fs.stat(link)?.uid == 4242
    assert fs.stat(file)?.uid == 12345

    fs.set_owner(link, uid: 4343, follow_symlinks: true)
    assert fs.stat(file)?.uid == 4343
    assert fs.stat(link)?.uid == 4242
  } else {
    let denied = fs.set_owner(file, uid: 0)
    assert denied is Err(is PermissionDenied)
    if let Err(failure) = denied {
      assert failure.errno == 1
    }
  }
}

test test_set_owner_rejects_ids_the_kernel_reads_as_unchanged { |ctx|
  let root = test.temp_dir(ctx, name: "fs-set-owner-range")?
  let file = fp"{root}/file"
  file.write("x")
  assert fs.set_owner(file, uid: -1) is Err(_)
  assert fs.set_owner(file, gid: 4294967295) is Err(_)
  assert fs.set_owner(file, uid: 4294967296) is Err(_)
}

test test_chmod_can_refuse_to_follow_a_symlink { |ctx|
  let root = test.temp_dir(ctx, name: "fs-chmod-link")?
  let file = fp"{root}/file"
  let link = fp"{root}/link"
  file.write("x")
  link.symlink(to: p"file")
  file.chmod(0o600)

  file.chmod(0o640, follow_symlinks: false)
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o640

  link.chmod(0o604)
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o604

  if system.uname()?.sysname == "Linux" {
    let refused = link.chmod(0o600, follow_symlinks: false)
    assert refused is Err(_)
    if let Err(failure) = refused {
      assert failure.errno != null
    }

    assert fs.stat(file)?.mode.bit_and(0o7777) == 0o604
  }

  assert file.chmod(0o10000) is Err(_)
}

test test_chmod_runs_in_every_call_position { |ctx|
  let root = test.temp_dir(ctx, name: "fs-chmod-positions")?
  let file = fp"{root}/file"
  file.write("x")

  assert file.chmod(0o611, follow_symlinks: true) is Ok(_)
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o611
  assert file.chmod(0o622, follow_symlinks: false) is Ok(_)
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o622

  let present: Path? = file
  let changed = present?.chmod(0o633)
  assert changed != null
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o633
  let _ = present?.chmod(0o644, follow_symlinks: false)
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o644
  let named = present?.chmod(0o655, follow_symlinks: true)
  assert named != null
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o655

  let absent: Path? = null
  let skipped = absent?.chmod(0o600)
  assert skipped == null
  assert fs.stat(file)?.mode.bit_and(0o7777) == 0o655
}

test test_mknod_creates_nodes_under_the_umask { |ctx|
  let root = test.temp_dir(ctx, name: "fs-mknod")?
  let mask = fs.umask()?
  assert mask >= 0 and mask <= 0o777

  fs.mknod(fp"{root}/fifo", "fifo", 0o666)
  let fifo = fs.stat(fp"{root}/fifo")?
  assert fifo.kind == "fifo"
  assert fifo.mode.bit_and(0o777) == 0o666.clear_bits(mask)

  fs.mknod(fp"{root}/regular", "file", 0o640)
  let regular = fs.stat(fp"{root}/regular")?
  assert regular.kind == "file"
  assert regular.size == 0

  let again = fs.mknod(fp"{root}/fifo", "fifo", 0o600)
  assert again is Err(_)
  if let Err(failure) = again {
    assert failure.errno == 17
  }

  assert fs.mknod(fp"{root}/bad", "pipe", 0o600) is Err(_)
  assert fs.mknod(fp"{root}/bad", "fifo", 0o600, major: 1, minor: 3) is Err(_)
  assert fs.mknod(fp"{root}/bad", "fifo", 0o20000) is Err(_)
}

test test_mknod_device_nodes_need_privilege_and_carry_device_numbers { |ctx|
  let root = test.temp_dir(ctx, name: "fs-mknod-dev")?
  let node = fp"{root}/node"
  if applet.current_euid() == 0 {
    let made = fs.mknod(node, "char", 0o600, major: 1, minor: 3)
    guard made is Ok(_) else {
      test.skip("the environment forbids device nodes")
      return
    }
    let st = fs.stat(node)?
    assert st.kind == "char"
    assert st.rdev == fs.makedev(1, 3)
    assert fs.dev_major(st.rdev) == 1
    assert fs.dev_minor(st.rdev) == 3
  } else {
    let denied = fs.mknod(node, "block", 0o600, major: 7, minor: 0)
    assert denied is Err(is PermissionDenied)
    if let Err(failure) = denied {
      assert failure.errno == 1
    }
  }
}

test test_device_numbers_round_trip_extended_encodings {
  assert fs.dev_major(fs.makedev(1, 3)) == 1
  assert fs.dev_minor(fs.makedev(1, 3)) == 3
  if system.uname()?.sysname == "Linux" {
    assert fs.dev_major(fs.makedev(1234, 567890)) == 1234
    assert fs.dev_minor(fs.makedev(1234, 567890)) == 567890
  } else {
    assert fs.dev_major(fs.makedev(12, 567890)) == 12
    assert fs.dev_minor(fs.makedev(12, 567890)) == 567890
  }
}

test test_link_follows_a_source_symlink_only_when_asked { |ctx|
  let root = test.temp_dir(ctx, name: "fs-link")?
  let file = fp"{root}/file"
  let link = fp"{root}/link"
  file.write("x")
  link.symlink(to: p"file")

  fs.link(link, fp"{root}/to-link")
  assert fs.stat(fp"{root}/to-link")?.kind == "symlink"
  assert fs.stat(fp"{root}/to-link")?.ino == fs.stat(link)?.ino

  fs.link(link, fp"{root}/to-file", follow_symlinks: true)
  assert fs.stat(fp"{root}/to-file")?.kind == "file"
  assert fs.stat(fp"{root}/to-file")?.ino == fs.stat(file)?.ino
  assert fs.stat(file)?.nlink == 2
}

test test_statvfs_reports_raw_counters_and_mount_identity { |ctx|
  let root = test.temp_dir(ctx, name: "fs-statvfs")?
  let raw = fs.statvfs(root)?
  assert raw.block_size > 0
  assert raw.fragment_size > 0
  assert raw.blocks > 0
  assert raw.blocks_available <= raw.blocks_free
  assert raw.blocks_free <= raw.blocks
  assert raw.files_free <= raw.files or raw.files == 0
  assert raw.name_max > 0
  if system.uname()?.sysname == "Linux" {
    assert raw.type_magic != null
  }

  let summary = fs.filesystem_stats(root)?
  assert summary.blocks_1k == raw.blocks * raw.fragment_size / 1024

  let mount = fs.mount_for(root)?
  assert mount.device == fs.stat(mount.mounted_on)?.dev
  assert mount.readonly == raw.readonly

  let missing = fs.statvfs(fp"{root}/missing")
  assert missing is Err(is NotFound)
}

test test_rename_noreplace_never_replaces_an_existing_destination { |ctx|
  let root = test.temp_dir(ctx, name: "fs-rename-noreplace")?
  let source = fp"{root}/source"
  let taken = fp"{root}/taken"
  let free = fp"{root}/free"
  source.write("source")
  taken.write("taken")

  let refused = fs.rename_noreplace(source, taken)
  assert refused is Err(_)
  if let Err(failure) = refused {
    if failure.errno == 22 or failure.errno == 95 {
      test.skip("the filesystem lacks RENAME_NOREPLACE")
      return
    }

    assert failure.errno == 17
  }

  assert source.read_text()? == "source"
  assert taken.read_text()? == "taken"

  fs.rename_noreplace(source, free)
  assert ! source.exists()?
  assert free.read_text()? == "source"

  let missing = fs.rename_noreplace(source, fp"{root}/elsewhere")
  assert missing is Err(is NotFound)
}

test test_data_ranges_lists_allocated_runs_of_a_sparse_file { |ctx|
  let root = test.temp_dir(ctx, name: "fs-data-ranges")?
  let file = fp"{root}/sparse"
  let size = 4194304
  let _ = bytes.write_at(file, 0, b"head", create: true)?
  let _ = bytes.write_at(file, size - 4, b"tail", create: true)?

  let ranges = fs.data_ranges(file)?
  assert ranges.len() >= 1
  assert ranges[0].offset == 0
  let last = ranges[-1]
  assert last.offset + last.length == size

  var covered = 0
  for range in ranges {
    covered = covered + range.length
  }

  if ranges.len() == 1 {
    test.skip("the filesystem reports no holes")
    return
  }

  assert ranges.len() == 2
  assert covered < size
  assert fs.data_ranges(fp"{root}/never-created") is Err(is NotFound)
}

test test_data_ranges_of_empty_and_dense_files { |ctx|
  let root = test.temp_dir(ctx, name: "fs-data-ranges-dense")?
  let empty = fp"{root}/empty"
  let dense = fp"{root}/dense"
  empty.write("")
  dense.write("0123456789")
  assert fs.data_ranges(empty)?.len() == 0
  let ranges = fs.data_ranges(dense)?
  assert ranges.len() == 1
  assert ranges[0].offset == 0
  assert ranges[0].length == 10
}

test test_copy_file_copies_bytes_with_the_source_mode_and_reports_the_method { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  source.write("hello world", mode: 0o640)

  let copied = fs.copy_file(source, dest)?
  assert ! copied.destination_replaced
  assert copied.reflink_error == null
  assert copied.bytes == 11
  assert copied.hole_bytes == 0
  assert copied.method == "copy_file_range" or copied.method == "read_write"
  assert dest.read_text()? == "hello world"
  assert fs.stat(dest)?.mode.bit_and(0o7777) == 0o640.clear_bits(fs.umask()?)
  assert fs.stat(dest)?.ino != fs.stat(source)?.ino

  let explicit = fp"{root}/explicit"
  let _ = fs.copy_file(source, explicit, mode: 0o600)?
  assert fs.stat(explicit)?.mode.bit_and(0o7777) == 0o600.clear_bits(fs.umask()?)

  let empty = fp"{root}/empty"
  let empty_copy = fp"{root}/empty-copy"
  empty.write("")
  assert fs.copy_file(empty, empty_copy)?.bytes == 0
  assert fs.stat(empty_copy)?.size == 0
}

test test_copy_file_overwrite_truncates_and_exclusive_refuses { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-overwrite")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  source.write("new")
  dest.write("a much longer previous content")

  let refused = fs.copy_file(source, dest, overwrite: false)
  assert refused is Err(_)
  if let Err(failure) = refused {
    assert failure.errno == 17
  }

  assert dest.read_text()? == "a much longer previous content"

  let overwritten = fs.copy_file(source, dest)?
  assert ! overwritten.destination_replaced
  assert dest.read_text()? == "new"
}

test test_copy_file_refuses_the_same_file_and_directory_sources { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-refuse")?
  let source = fp"{root}/source"
  let alias = fp"{root}/alias"
  source.write("keep")
  fs.link(source, alias)

  assert fs.copy_file(source, source) is Err(_)
  assert fs.copy_file(source, alias) is Err(_)
  assert source.read_text()? == "keep"

  assert fs.copy_file(root, fp"{root}/dir-copy") is Err(_)
  assert ! fp"{root}/dir-copy".exists()?

  let missing = fs.copy_file(fp"{root}/missing", fp"{root}/out")
  assert missing is Err(is NotFound)
  assert ! fp"{root}/out".exists()?

  assert fs.copy_file(source, fp"{root}/out", sparse: "sometimes") is Err(_)
  assert fs.copy_file(source, fp"{root}/out", reflink: "yes") is Err(_)
  assert ! fp"{root}/out".exists()?
}

test test_copy_file_preserves_holes_unless_told_not_to { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-sparse")?
  let source = fp"{root}/source"
  let size = 4194304
  let _ = bytes.write_at(source, 0, b"head", create: true)?
  let _ = bytes.write_at(source, size - 4, b"tail", create: true)?
  if fs.data_ranges(source)?.len() < 2 {
    test.skip("the filesystem reports no holes")
    return
  }

  let kept = fp"{root}/kept"
  let report = fs.copy_file(source, kept)?
  assert report.bytes == size
  assert report.hole_bytes > size / 2
  assert fs.stat(kept)?.size == size
  assert fs.data_ranges(kept)?.len() == 2
  assert kept.read_bytes()? == source.read_bytes()?

  let dense = fp"{root}/dense"
  let dense_report = fs.copy_file(source, dense, sparse: "never")?
  assert dense_report.hole_bytes == 0
  assert fs.stat(dense)?.size == size
  assert fs.stat(dense)?.blocks_512 * 512 >= size
  assert dense.read_bytes()? == source.read_bytes()?
}

test test_copy_file_sparse_always_turns_zero_blocks_into_holes { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-zeros")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  let zeros = bytes.zero(1048576)?
  source.write(bytes.concat([zeros, b"data", zeros]))
  assert fs.stat(source)?.blocks_512 * 512 >= 2097152

  let report = fs.copy_file(source, dest, sparse: "always")?
  assert report.bytes == 2097156
  assert report.hole_bytes >= 2097152 - 8192
  assert dest.read_bytes()? == source.read_bytes()?
  let kept = fs.data_ranges(dest)?
  if kept.len() == 1 and kept[0].length >= report.bytes {
    test.skip("the filesystem does not keep holes")
    return
  }

  # APFS keeps the final partial block of a file as data.
  let tail = if system.uname()?.sysname == "Darwin" { [{offset: 2097152, length: 4}] } else { [] }
  assert kept[1..] == tail
  assert kept[0].offset >= 1048576 - 4096
  assert fs.stat(dest)?.blocks_512 * 512 < 1048576
}

test test_copy_file_reflink_clones_or_fails_with_an_errno { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-reflink")?
  let source = fp"{root}/source"
  let auto = fp"{root}/auto"
  let strict = fp"{root}/strict"
  source.write("reflink me")

  let fallback = fs.copy_file(source, auto, reflink: "auto")?
  assert auto.read_text()? == "reflink me"
  assert fallback.method == "clone" or fallback.method == "copy_file_range" or fallback.method == "read_write"

  let always = fs.copy_file(source, strict, reflink: "always")
  if let Ok(cloned) = always {
    assert cloned.method == "clone"
    assert cloned.reflink_error == null and cloned.offload_error == null
    assert strict.read_text()? == "reflink me"
  } else if let Err(failure) = always {
    assert failure.errno != null
    assert fallback.reflink_error?.errno == failure.errno
    assert ! strict.exists()?
  }
}

test test_copy_file_reflink_clones_on_apfs_and_keeps_destination_semantics { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("clonefile is macOS only")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-clonefile")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  source.write("cloned bytes", mode: 0o640)

  let always = fs.copy_file(source, dest, reflink: "always")
  if let Err(failure) = always {
    # A temporary directory outside APFS cannot clone: the refusal is the
    # kernel's ENOTSUP, the destination is not left behind, and auto copies.
    assert failure.errno == 45
    assert ! dest.exists()?
    let copied = fs.copy_file(source, dest, reflink: "auto")?
    assert copied.method != "clone" and copied.reflink_error?.errno == 45
    test.skip("the temporary directory is not on APFS")
    return
  }
  let cloned = always?
  assert cloned.method == "clone"
  assert cloned.bytes == 12 and cloned.hole_bytes == 0
  assert cloned.reflink_error == null and cloned.offload_error == null
  assert dest.read_text()? == "cloned bytes"
  assert fs.stat(dest)?.mode.bit_and(0o777) == 0o640.clear_bits(fs.umask()?)
  # A clone is copy-on-write: the files are independent after either changes.
  source.write("source changed")
  assert dest.read_text()? == "cloned bytes"
  dest.write("dest changed")
  assert source.read_text()? == "source changed"

  # An existing destination keeps its mode and takes the source's content
  # through the directory entry, so a symlink at the destination is followed.
  let target = fp"{root}/target"
  let link = fp"{root}/link"
  target.write("old", mode: 0o600)
  link.symlink(to: p"target")
  let through = fs.copy_file(source, link, reflink: "always")?
  assert through.method == "clone"
  assert fs.stat(link)?.kind == "symlink"
  assert target.read_text()? == "source changed"
  assert fs.stat(target)?.mode.bit_and(0o777) == 0o600

  # Cloning leaves no staging name behind.
  assert ! (fs.walk(root, gitignore: false, hidden: true)? |> any ".xsh-clone-" in .name)
}

proc clone_supported(root: Path) -> Result[Bool, Error] {
  let source = fp"{root}/clone-support-source"
  let dest = fp"{root}/clone-support-dest"
  source.write("probe")
  if let Ok(report) = fs.copy_file(source, dest, reflink: "always") {
    return Ok(report.method == "clone")
  }
  Ok(false)
}

test test_copy_file_clone_copies_only_the_creation_mode { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("clonefile is macOS only")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-clone-metadata")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  source.write("clone metadata", mode: 0o640)
  fs.xattr_set(source, "user.xsh_clone_meta", b"value")
  let old = 1251486000000000000
  fs.set_times(source, atime_ns: old, mtime_ns: old)
  if ! clone_supported(root) {
    test.skip("the temporary directory is not on APFS")
    return
  }
  let report = fs.copy_file(source, dest, reflink: "always")?
  assert report.method == "clone"
  assert fs.xattr_get(dest, "user.xsh_clone_meta") is Err(_)
  assert "user.xsh_clone_meta" not in fs.xattr_list(dest)?
  let dest_meta = fs.stat(dest)?
  let source_meta = fs.stat(source)?
  assert dest_meta.mtime_ns != source_meta.mtime_ns
  assert dest_meta.mtime_ns > source_meta.mtime_ns
  assert dest_meta.mode.bit_and(0o7777) == 0o640.clear_bits(fs.umask()?)
}

test test_copy_file_auto_clone_respects_sparse_and_existing_destination { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("clonefile is macOS only")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-auto-constraints")?
  let source = fp"{root}/zeros"
  source.write(bytes.zero(1048576)?)
  fs.xattr_set(source, "user.xsh_auto_clone", b"value")
  if ! clone_supported(root) {
    test.skip("the temporary directory is not on APFS")
    return
  }
  let probe = fp"{root}/probe"
  assert fs.copy_file(source, probe, reflink: "auto")?.method == "clone"
  let sparse = fp"{root}/sparse"
  let sparse_copy = fs.copy_file(source, sparse, reflink: "auto", sparse: "always")?
  assert sparse_copy.method != "clone"
  assert fs.stat(sparse)?.blocks_512 * 512 < 1048576
  assert "user.xsh_auto_clone" not in fs.xattr_list(sparse)?
  let existing = fp"{root}/existing"
  existing.write("old")
  fs.xattr_set(existing, "user.xsh_existing", b"kept")
  let before = fs.stat(existing)?.ino
  let overwrite = fs.copy_file(source, existing, reflink: "auto")?
  assert overwrite.method != "clone"
  assert fs.stat(existing)?.ino == before
  assert existing.read_bytes()? == source.read_bytes()?
  assert "user.xsh_existing" in fs.xattr_list(existing)?
}

test test_copy_file_clone_declines_flagged_source { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("clonefile is macOS only")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-clone-flags")?
  if ! clone_supported(root) {
    test.skip("the temporary directory is not on APFS")
    return
  }
  let source = fp"{root}/hidden"
  let dest = fp"{root}/dest"
  source.write("hidden payload")
  defer {
    let _ = run.capture --text /usr/bin/chflags 0 $source
  }
  let marked = run.capture --text /usr/bin/chflags hidden,nodump $source
  assert marked.status.ok, marked.stderr
  let copied = fs.copy_file(source, dest, reflink: "auto")?
  assert copied.method != "clone"
  assert dest.read_text()? == "hidden payload"
  let flags = run.capture --text /usr/bin/stat -f "%Sf" $dest
  assert flags.status.ok, flags.stderr
  assert flags.stdout.trim() == "-", flags.stdout
  let never = fp"{root}/never"
  assert fs.copy_file(source, never, reflink: "never")?.method == "read_write"
  let never_flags = run.capture --text /usr/bin/stat -f "%Sf" $never
  assert never_flags.status.ok, never_flags.stderr
  assert never_flags.stdout.trim() == "-", never_flags.stdout
  let strict = fp"{root}/strict"
  assert fs.copy_file(source, strict, reflink: "always") is Err(_)
  assert ! strict.exists()?
  assert ! (fs.walk(root, gitignore: false, hidden: true)? |> any ".xsh-clone-" in .name)
}

test test_copy_file_clone_declines_immutable_source { |ctx|
  guard system.uname()?.sysname == "Darwin" else {
    test.skip("clonefile is macOS only")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-clone-immutable")?
  if ! clone_supported(root) {
    test.skip("the temporary directory is not on APFS")
    return
  }
  let source = fp"{root}/locked"
  source.write("locked payload")
  defer {
    let _ = run.capture --text /usr/bin/chflags 0 $source
  }
  let locked = run.capture --text /usr/bin/chflags uchg $source
  assert locked.status.ok, locked.stderr
  let copied = fp"{root}/copied"
  let auto = fs.copy_file(source, copied, reflink: "auto")?
  assert auto.method != "clone"
  assert copied.read_text()? == "locked payload"
  let flags = run.capture --text /usr/bin/stat -f "%Sf" $copied
  assert flags.status.ok, flags.stderr
  assert flags.stdout.trim() == "-", flags.stdout
  let strict = fp"{root}/strict"
  assert fs.copy_file(source, strict, reflink: "always") is Err(_)
  assert ! strict.exists()?
  assert ! (fs.walk(root, gitignore: false, hidden: true)? |> any ".xsh-clone-" in .name)
}

test test_copy_file_clone_reports_the_kernel_errno_across_volumes_and_off_apfs { |ctx|
  if system.uname()?.sysname != "Darwin" or ! p"/usr/bin/hdiutil".exists() {
    test.skip("requires macOS and hdiutil to attach an HFS+ volume")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-file-clone-volumes")?
  let source = fp"{root}/source"
  let mount = fp"{root}/mount"
  source.write("volume payload")
  mount.mkdir()
  let attach = spawn run sh -c "hdiutil create -size 8m -fs HFS+ -volname xshclone \"$2\" > /dev/null 2>&1 && hdiutil attach -nobrowse -mountpoint \"$1\" \"$2\" > /dev/null 2>&1" sh $mount fp"{root}/volume.dmg" ?
  if ! (wait attach?).ok {
    test.skip("could not attach an HFS+ volume")
    return
  }
  defer {
    let detach = spawn run hdiutil detach -force $mount ?
    let _ = wait detach?
  }
  if fs.copy_file(source, fp"{root}/probe", reflink: "always") is Err(_) {
    test.skip("the temporary directory is not on APFS")
    return
  }

  # A clone cannot cross volumes (EXDEV), and no filesystem without cloning
  # (HFS+) can hold one (ENOTSUP). "always" reports it and leaves nothing
  # behind; "auto" records the same errno and copies.
  let other = fp"{mount}/other"
  let crossing = fs.copy_file(source, other, reflink: "always")
  assert crossing is Err(_)
  if let Err(failure) = crossing { assert failure.errno == 18 }
  assert ! other.exists()?
  let copied = fs.copy_file(source, other, reflink: "auto")?
  assert copied.method == "read_write" and copied.reflink_error?.errno == 18
  assert other.read_text()? == "volume payload"

  let inside = fp"{mount}/inside"
  let refused = fs.copy_file(other, inside, reflink: "always")
  assert refused is Err(_)
  if let Err(failure) = refused { assert failure.errno == 45 }
  assert ! inside.exists()?
  let fallback = fs.copy_file(other, inside, reflink: "auto")?
  assert fallback.method == "read_write" and fallback.reflink_error?.errno == 45
  assert inside.read_text()? == "volume payload"
}

test test_copy_file_never_clones_by_default { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-file-never")?
  let source = fp"{root}/source"
  source.write("data")
  assert fs.copy_file(source, fp"{root}/dest")?.method != "clone"
  assert fs.copy_file(source, fp"{root}/dest2", reflink: "never")?.method != "clone"
}

test test_copy_file_reads_zero_size_virtual_files_until_eof { |ctx|
  let source = p"/proc/version"
  if ! source.exists() {
    test.skip("procfs is unavailable")
    return
  }

  let root = test.temp_dir(ctx, name: "fs-copy-proc")?
  let proc_root = fs.open_root(p"/proc")?
  let expected = proc_root.read_bytes(p"version")?
  assert fs.stat(source)?.size == 0
  assert ! expected.is_empty()
  for sparse in ["auto", "always", "never"] {
    let dest = fp"{root}/{sparse}"
    let report = fs.copy_file(source, dest, sparse:, reflink: "auto")?
    if sparse == "always" {
      assert report.offload_error == null
    } else {
      assert report.offload_error?.errno == 18
    }
    assert report.bytes == expected.len()
    assert dest.read_bytes()? == expected
    assert report.method == "read_write"
  }
}

test test_copy_file_does_not_pad_sysfs_files_to_their_reported_size { |ctx|
  let source = p"/sys/kernel/uevent_seqnum"
  if ! source.exists() {
    test.skip("sysfs is unavailable")
    return
  }

  let root = test.temp_dir(ctx, name: "fs-copy-sys")?
  for sparse in ["auto", "always", "never"] {
    let dest = fp"{root}/{sparse}"
    let report = fs.copy_file(source, dest, sparse:)?
    let content = dest.read_bytes()?
    assert report.bytes == content.len()
    assert ! content.is_empty()
    assert content.len() < fs.stat(source)?.size
    assert dest.read_text()?.ends_with("\n")
    assert ! (b"\0" in content)
  }
}

test test_copy_file_streams_fifo_bytes_and_refuses_same_fifo_without_a_writer { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-fifo")?
  let fifo = fp"{root}/fifo"
  let dest = fp"{root}/dest"
  fs.mknod(fifo, "fifo", 0o600)
  assert fs.copy_file(fifo, fifo) is Err(_)
  let writer = spawn run sh -c "printf \"fifo payload\" > \"$1\"" sh $fifo ?
  let report = fs.copy_file(fifo, dest)?
  assert (wait writer?).ok
  assert report.bytes == 12
  assert report.hole_bytes == 0
  assert report.method == "read_write"
  assert dest.read_bytes()? == b"fifo payload"

  let sparse = fp"{root}/sparse"
  let zeros = spawn run sh -c "printf '\\000\\000\\000' > \"$1\"" sh $fifo ?
  let holes = fs.copy_file(fifo, sparse, sparse: "always")?
  assert (wait zeros?).ok
  assert holes.bytes == 3
  assert holes.hole_bytes == 3
  assert sparse.read_bytes()? == bytes.zero(3)?
}

test test_copy_file_streams_device_sources_and_keeps_same_inode_symlinks { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-device")?
  let empty = fp"{root}/empty"
  assert fs.copy_file(p"/dev/null", empty)?.bytes == 0
  assert empty.read_bytes()? == b""
  let source = fp"{root}/source"
  let alias = fp"{root}/alias"
  source.write("keep")
  alias.symlink(to: p"source")
  assert fs.copy_file(source, alias) is Err(_)
  assert source.read_text()? == "keep"
}

test test_copy_file_streams_to_devices_without_truncating_or_claiming_holes { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-device-output")?
  let source = fp"{root}/source"
  let payload = bytes.concat([bytes.zero(65536)?, b"payload"])
  source.write(payload)
  for sparse in ["auto", "always", "never"] {
    let report = fs.copy_file(source, p"/dev/null", sparse:, reflink: "auto")?
    assert report.bytes == payload.len()
    assert report.hole_bytes == 0
    assert report.method == "read_write"
    assert fs.stat(p"/dev/null")?.kind == "char"
  }
  assert fs.copy_file(source, p"/dev/null", reflink: "always") is Err(_)
  if p"/dev/full".exists() {
    let full = fs.copy_file(source, p"/dev/full")
    assert full is Err(_)
    if let Err(failure) = full {
      assert failure.errno == 28
    }
    assert fs.stat(p"/dev/full")?.kind == "char"
  }
}

test test_copy_file_reflink_always_reports_the_kernel_errno_for_devices { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-reflink-device")?
  if p"/dev/full".exists() {
    let device = fs.copy_file(p"/dev/null", p"/dev/full", reflink: "always")
    assert device is Err(_)
    test.error_kind(device, "fs-copy")
    if let Err(failure) = device { assert failure.errno == 22 }
  }
  let target = fp"{root}/target"
  let crossing = fs.copy_file(p"/dev/null", target, reflink: "always")
  assert crossing is Err(_)
  if let Err(failure) = crossing {
    # Linux refuses the clone across mounts (EXDEV); macOS refuses the device source (EINVAL).
    let expected = if system.uname()?.sysname == "Linux" { 18 } else { 22 }
    assert failure.errno == expected
  }
  assert ! target.exists()?
}

test test_copy_file_streams_every_byte_to_a_fifo_destination { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-fifo-output")?
  let source = fp"{root}/source"
  let fifo = fp"{root}/fifo"
  let received = fp"{root}/received"
  let payload = bytes.concat([bytes.zero(131072)?, b"tail"])
  source.write(payload)
  fs.mknod(fifo, "fifo", 0o600)
  # The child owns the reader and exits at EOF; the native spawn lifecycle
  # cleans it up if copying or an assertion fails.
  let reader = spawn run sh -c "cat < \"$1\" > \"$2\"" sh $fifo $received ?
  let report = fs.copy_file(source, fifo, sparse: "always", reflink: "auto")?
  assert (wait reader?).ok
  assert report.bytes == payload.len()
  assert report.hole_bytes == 0
  assert report.method == "read_write"
  assert received.read_bytes()? == payload
  assert fs.stat(fifo)?.kind == "fifo"
  assert fs.copy_file(source, fifo, reflink: "always") is Err(_)
}

test test_copy_file_force_preserves_destinations_for_missing_and_invalid_sources { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-force-source-errors")?
  let dest = fp"{root}/dest"
  dest.write("keep")
  let ino = fs.stat(dest)?.ino
  assert fs.copy_file(fp"{root}/missing", dest, force: true) is Err(is NotFound)
  assert dest.read_text()? == "keep"
  assert fs.stat(dest)?.ino == ino
  assert fs.copy_file(root, dest, force: true) is Err(_)
  assert dest.read_text()? == "keep"
  assert fs.copy_file(dest, dest, force: true) is Err(_)
  assert dest.read_text()? == "keep"
}

test test_copy_file_force_replaces_only_an_unopenable_destination { |ctx|
  if applet.current_euid() == 0 {
    test.skip("requires unprivileged ownership to exercise open permission failures")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-copy-force-permissions")?
  let source = fp"{root}/source"
  let dest = fp"{root}/dest"
  let retained = fp"{root}/retained"
  source.write("copied")
  dest.write("keep", mode: 0o400)
  fs.link(dest, retained)
  let old_ino = fs.stat(dest)?.ino
  assert fs.copy_file(source, dest) is Err(_)
  assert dest.read_text()? == "keep"
  assert fs.copy_file(source, dest, force: true, overwrite: false) is Err(_)
  assert fs.stat(dest)?.ino == old_ino
  source.chmod(0o000)
  let refused_source = fs.copy_file(source, dest, force: true)
  assert refused_source is Err(_)
  if let Err(failure) = refused_source {
    assert failure.errno == 13
  }
  assert dest.read_text()? == "keep"
  assert fs.stat(dest)?.ino == old_ino
  source.chmod(0o600)
  let report = fs.copy_file(source, dest, force: true)?
  assert report.destination_replaced
  assert report.bytes == 6
  assert dest.read_text()? == "copied"
  assert fs.stat(dest)?.ino != old_ino
  assert retained.read_text()? == "keep"
}

test test_copy_file_force_replaces_only_proven_final_symlink_loops { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-force-loop")?
  let source = fp"{root}/source"
  let loop_path = fp"{root}/loop"
  source.write("copied")
  loop_path.symlink(to: p"loop")
  assert fs.copy_file(source, loop_path) is Err(_)
  assert fs.copy_file(source, loop_path, force: true, overwrite: false) is Err(_)
  assert loop_path.readlink()? == p"loop"
  let missing = fp"{root}/missing"
  assert fs.copy_file(missing, loop_path, force: true) is Err(is NotFound)
  assert loop_path.readlink()? == p"loop"
  let replaced = fs.copy_file(source, loop_path, force: true)?
  assert replaced.destination_replaced
  assert replaced.bytes == 6
  assert fs.stat(loop_path)?.kind == "file"
  assert loop_path.read_text()? == "copied"

  let ancestor = fp"{root}/ancestor"
  ancestor.symlink(to: p"ancestor")
  let refused = fs.copy_file(source, fp"{ancestor}/child", force: true)
  assert refused is Err(_)
  if let Err(failure) = refused {
    assert failure.errno == 40 or failure.errno == 62
  }
  assert ancestor.readlink()? == p"ancestor"
  assert source.read_text()? == "copied"
}

test test_copy_file_reports_cross_device_fallback_without_replacing_or_losing_bytes { |ctx|
  if system.uname()?.sysname != "Linux" or ! p"/dev/shm".exists() {
    test.skip("cross-device fallback requires Linux tmpfs")
    return
  }
  let root = test.temp_dir(ctx, name: "copy-cross-device")?
  let remote = fs.tempdir_in(p"/dev/shm")?
    let remote_path = remote.host_path()?
  if fs.stat(root)?.dev == fs.stat(remote_path)?.dev {
    test.skip("test root and tmpfs share a device")
    return
  }
  let source = fp"{root}/source"
  let dest = fp"{remote_path}/dest"
  source.write("cross-device payload")
  dest.write("old destination with a longer tail")
  let before = fs.stat(dest)?

  let copied = fs.copy_file(source, dest, reflink: "auto", sparse: "never")?
  assert copied.reflink_error?.errno == 18
  assert copied.offload_error?.errno == 18
  assert copied.method == "read_write"
  assert copied.bytes == 20 and copied.hole_bytes == 0
  assert ! copied.destination_replaced
  assert fs.stat(dest)?.ino == before.ino
  assert source.read_text()? == "cross-device payload"
  assert dest.read_bytes()? == source.read_bytes()?

  let strict = fp"{remote_path}/strict"
  let refused = fs.copy_file(source, strict, reflink: "always")
  assert refused is Err(_)
  if let Err(failure) = refused { assert failure.errno == copied.reflink_error?.errno }
  assert ! strict.exists()?

  let streamed = fs.copy_file(source, fp"{remote_path}/streamed", sparse: "always", reflink: "never")?
  assert streamed.reflink_error == null and streamed.offload_error == null
  assert fp"{remote_path}/streamed".read_bytes()? == source.read_bytes()?
}

test test_copy_file_from_a_stalled_fifo_ends_on_term_and_int { |ctx|
  for signal in ["TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"fs-copy-stalled-fifo-{signal}")?
    let fifo = fp"{root}/in.fifo"
    let dest = fp"{root}/out.bin"
    let stdout = fp"{root}/stdout"
    let stderr = fp"{root}/stderr"
    fs.mkfifo(fifo, 0o600)
    let child_script = fp"{root}/child.xsh"
    child_script.write("let _ = fs.copy_file(Path(args[0]), Path(args[1]), reflink: \"never\")?\n")
    let writer = spawn process.command_argv(
      "sh",
      ["sh", "-c", "exec 3>\"$1\"; printf abc >&3; sleep 30", "sh", fifo],
      root,
      {},
      b"",
      fp"{root}/writer-out",
      fp"{root}/writer-err",
    )?
    defer { writer.cancel(signal: "KILL", kill_after: 0ms) }
    let copier = spawn process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, child_script, fifo, dest],
      root,
      {},
      b"",
      stdout,
      stderr,
    )?
    defer {
      if let Ok(_) = process.kill(copier.pid, signal: "0") {
        copier.cancel(signal: "KILL", kill_after: 0ms)
      }
    }

    let started = time.now()
    while ! (dest.exists() and fs.stat(dest)?.size == 3) {
      if time.now() - started > 10000 {
        test.fail(f"the copy did not receive the first bytes: {stderr.read_text()?}")
      }
      time.sleep(10ms)
    }

    process.kill(copier.pid, signal:)
    let finished = process.wait_timeout([copier], 5s)?
    if let child = finished {
      let status = child.status.shell_code()?
      assert status == 3, f"{signal}: expected status 3, got {status}: {stderr.read_text()?}"
    } else {
      test.fail(f"{signal} did not stop a copy blocked on a stalled FIFO")
    }
  }
}

test test_copy_file_cancel_before_fifo_peer_opens { |ctx|
  let linux = system.uname()?.sysname == "Linux"
  if linux and ! p"/proc/self/fd".exists() {
    test.skip("requires Linux procfs to observe the copy's source descriptor")
  }
  for side in ["source", "destination"] {
    for signal in ["TERM", "INT"] {
      let root = test.temp_dir(ctx, name: f"fs-copy-no-peer-{side}-{signal}")?
      let fifo = fp"{root}/pipe"
      let regular = fp"{root}/regular"
      let stderr = fp"{root}/stderr"
      fs.mkfifo(fifo, 0o600)
      regular.write("preserve")
      let source = if side == "source" { fifo } else { regular }
      let dest = if side == "source" { regular } else { fifo }
      let ready = fp"{root}/ready"
      let script = fp"{root}/copy.xsh"
      script.write("Path(args[2]).write(\"x\")\nlet _ = fs.copy_file(Path(args[0]), Path(args[1]), reflink: \"never\", force: true)?\n")
      let copier = spawn process.command_argv(
        ctx.xsh_bin, [ctx.xsh_bin, script, source, dest, ready], root, {}, b"", fp"{root}/stdout", stderr,
      )?
      defer {
        if let Ok(_) = process.kill(copier.pid, signal: "0") {
          copier.cancel(signal: "KILL", kill_after: 0ms)
        }
      }

      # Do not accidentally count a signal delivered during startup as success.
      let expected = source.resolve()?
      let started = time.now()
      var opened = false
      while ! opened {
        if linux {
          for fd in fs.children(fp"/proc/{copier.pid}/fd")? {
            if let Ok(target) = fd.path.readlink() {
              if target == expected {
                opened = true
              }
            }
          }
        } else if ready.exists() {
          # macOS shows no descriptors of another process, so give the open time to block.
          time.sleep(100ms)
          opened = true
        }
        if time.now() - started > 5000 {
          test.fail(f"copy never opened {source}: {stderr.read_text()?}")
        }
        time.sleep(10ms)
      }
      process.kill(copier.pid, signal:)
      let finished = process.wait_timeout([copier], 5s)?
      if let child = finished {
        let status = child.status.shell_code()?
        assert status == 3, f"{side} {signal}: got {status}: {stderr.read_text()?}"
      } else {
        test.fail(f"{signal} did not interrupt the {side} FIFO open")
      }
      assert regular.read_text()? == "preserve"
      assert fs.stat(fifo)?.kind == "fifo"
    }
  }
}

test test_copy_file_empty_fifo_peer_is_eof { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-empty-peer")?
  let fifo = fp"{root}/in"
  let dest = fp"{root}/out"
  fs.mkfifo(fifo, 0o600)
  dest.write("truncate")
  let script = fp"{root}/copy.xsh"
  script.write("let _ = fs.copy_file(Path(args[0]), Path(args[1]), reflink: \"never\")?\n")
  let copier = spawn process.command_argv(
    ctx.xsh_bin, [ctx.xsh_bin, script, fifo, dest], root, {}, b"", fp"{root}/stdout", fp"{root}/stderr",
  )?
  defer {
    if let Ok(_) = process.kill(copier.pid, signal: "0") {
      copier.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  let writer = spawn process.command_argv(
    "sh", ["sh", "-c", ": >\"$1\"", "sh", fifo], root, {}, b"", fp"{root}/writer-out", fp"{root}/writer-err",
  )?
  defer {
    if let Ok(_) = process.kill(writer.pid, signal: "0") {
      writer.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  let finished = process.wait_timeout([copier], 5s)?
  if let child = finished {
    assert child.status.shell_code()? == 0
  } else {
    test.fail("an empty writer closed, but the copy kept waiting")
  }
  let closed = process.wait_timeout([writer], 5s)?
  if let child = closed {
    assert child.status.shell_code()? == 0
  } else {
    test.fail("the copy did not open the FIFO for reading")
  }
  assert dest.read_text()? == ""
}

test test_copy_file_cancels_a_full_connected_fifo { |ctx|
  let found = process.which("perl")
  if found is Err(is NotFound) {
    test.skip("requires perl for the FIFO readiness fixture")
    return
  }
  let perl = found?
  let probe = run.text $perl -e "print 1"
  assert probe == "1", "the Perl fixture probe must print 1"
  for signal in ["continue", "TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"fs-copy-full-fifo-{signal}")?
    let fifo = fp"{root}/pipe"
    let regular = fp"{root}/regular"
    let full = fp"{root}/full"
    let drain = fp"{root}/drain"
    let out = fp"{root}/stdout"
    let err = fp"{root}/stderr"
    fs.mkfifo(fifo, 0o600)
    let fixture = fp"{root}/reader.pl"
    fixture.write("use strict;\nuse warnings;\nuse Fcntl qw(O_RDONLY O_NONBLOCK);\nopen(my $source, '>', $ARGV[0]) or die $!;\nprint {$source} 'x' x (8 * 1024 * 1024) or die $!;\nclose($source) or die $!;\nsysopen(my $pipe, $ARGV[1], O_RDONLY | O_NONBLOCK) or die $!;\n# Read no bytes from the pipe. Linux reports its capacity (F_GETPIPE_SZ);\n# elsewhere the pipe is full once its byte count has stopped growing.\nmy $linux = $^O eq 'linux';\nmy $capacity = $linux ? (fcntl($pipe, 1032, 0) or die $!) : 0;\nmy $fionread = $linux ? 0x541b : 0x4004667f;\nmy ($last, $steady) = (0, 0);\nfor (1..500) {\n    my $queued = pack('i', 0);\n    ioctl($pipe, $fionread, $queued) or die $!;\n    my $count = unpack('i', $queued);\n    $steady = $count && $count == $last ? $steady + 1 : 0;\n    $last = $count;\n    if ($linux ? $count == $capacity : $steady >= 20) {\n        open(my $ready, '>', $ARGV[2]) or die $!;\n        close($ready) or die $!;\n        for (1..1000) {\n            if (-e $ARGV[3]) {\n                fcntl($pipe, 4, 0) or die $!; # F_SETFL; clear O_NONBLOCK.\n                my $total = 0;\n                while (1) {\n                    my $n = read($pipe, my $chunk, 65536);\n                    defined($n) or die $!;\n                    last if !$n;\n                    $chunk eq ('x' x $n) or die \"corrupt FIFO bytes\";\n                    $total += $n;\n                }\n                $total == 8 * 1024 * 1024 or die \"incorrect byte count: $total\";\n                exit 0;\n            }\n            select(undef, undef, undef, 0.01);\n        }\n        die \"never cleared FIFO backpressure\";\n    }\n    select(undef, undef, undef, 0.01);\n}\ndie \"FIFO never filled\\n\";\n")
    let reader = spawn run $perl $fixture $regular $fifo $full $drain ?
    defer { reader.cancel(signal: "KILL", kill_after: 0ms) }
    let started = time.now()
    # The regular file exists before the helper finishes writing it; wait for
    # the full source length before allowing the copier to open it.
    while ! regular.exists() or fs.stat(regular)?.size != 8388608 {
      if time.now() - started > 5000 {
        test.fail("FIFO fixture did not write the source file")
      }
      time.sleep(10ms)
    }
    let script = fp"{root}/copy.xsh"
    script.write("let _ = fs.copy_file(Path(args[0]), Path(args[1]), reflink: \"never\")?\nprint \"completed\"\n")
    let copier = spawn process.command_argv(
      ctx.xsh_bin, [ctx.xsh_bin, script, regular, fifo], root, {}, b"", out, err,
    )?
    defer {
      if let Ok(_) = process.kill(copier.pid, signal: "0") {
        copier.cancel(signal: "KILL", kill_after: 0ms)
      }
    }
    let launched = time.now()
    while ! full.exists() {
      if time.now() - launched > 5000 {
        test.fail(f"FIFO never filled: {err.read_text()?}")
      }
      time.sleep(10ms)
    }
    if signal == "continue" {
      drain.write("drain")
      let copied = process.wait_timeout([copier], 3s)?
      if let child = copied {
        assert child.status.shell_code()? == 0, err.read_text()?
      } else {
        test.fail("copy did not resume after the reader drained the full FIFO")
      }
      let checked = process.wait_timeout([reader], 3s)?
      if let child = checked {
        assert child.status.shell_code()? == 0
      } else {
        test.fail("FIFO reader did not finish checking the output")
      }
      assert out.read_text()? == "completed\n"
      continue
    }
    process.kill(copier.pid, signal:)
    let finished = process.wait_timeout([copier], 2s)?
    if let child = finished {
      assert child.status.shell_code()? == 3, f"{signal}: {err.read_text()?}"
    } else {
      test.fail(f"{signal} did not interrupt the connected FIFO write")
    }
    assert out.read_text()? == ""
    assert fs.stat(fifo)?.kind == "fifo"
    assert fs.stat(regular)?.size == 8388608
  }
}

test test_copy_file_cancels_an_idle_connected_fifo_source { |ctx|
  let found = process.which("perl")
  if found is Err(is NotFound) {
    test.skip("requires perl for the FIFO readiness fixture")
    return
  }
  let perl = found?
  let probe = run.text $perl -e "print 1"
  assert probe == "1", "the Perl fixture probe must print 1"
  for signal in ["continue", "TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"fs-copy-idle-source-{signal}")?
    let source = fp"{root}/source"
    let dest = fp"{root}/dest"
    let ready = fp"{root}/ready"
    let finish = fp"{root}/finish"
    let out = fp"{root}/stdout"
    let err = fp"{root}/stderr"
    fs.mkfifo(source, 0o600)
    fs.mkfifo(dest, 0o600)
    let fixture = fp"{root}/peers.pl"
    fixture.write("use strict;\nuse warnings;\nuse Errno qw(EAGAIN EINTR ENXIO);\nuse Fcntl qw(O_RDONLY O_WRONLY O_NONBLOCK);\nmy (\$source, \$dest, \$ready, \$finish) = @ARGV;\nsysopen(my \$reader, \$dest, O_RDONLY | O_NONBLOCK) or die \$!;\nmy \$writer;\nfor (1..500) {\n    last if sysopen(\$writer, \$source, O_WRONLY | O_NONBLOCK);\n    die \$! unless \$! == ENXIO;\n    select(undef, undef, undef, 0.01);\n}\ndefined(fileno(\$writer)) or die \"source never connected\";\nmy \$expected = \"source-connected\\x00binary\\xff\\n\";\nsyswrite(\$writer, \$expected) == length(\$expected) or die \"sentinel write failed\";\nmy \$seen = \"\";\nfor (1..500) {\n    my \$n = sysread(\$reader, my \$bytes, 1024);\n    if (defined(\$n)) { \$seen .= \$bytes; }\n    elsif (\$! != EAGAIN && \$! != EINTR) { die \$!; }\n    last if length(\$seen) >= length(\$expected);\n    select(undef, undef, undef, 0.01);\n}\n\$seen eq \$expected or die \"sentinel mismatch\";\nopen(my \$marker, '>', \$ready) or die \$!;\nclose(\$marker) or die \$!;\nfor (1..1000) {\n    if (-e \$finish) {\n        close(\$writer) or die \$!;\n        for (1..500) {\n            my \$n = sysread(\$reader, my \$extra, 1024);\n            if (defined(\$n)) { exit 0 if !\$n; die \"extra FIFO bytes\"; }\n            die \$! unless \$! == EAGAIN || \$! == EINTR;\n            select(undef, undef, undef, 0.01);\n        }\n        die \"destination did not reach EOF\";\n    }\n    select(undef, undef, undef, 0.01);\n}\ndie \"source writer was not released\";\n")
    let peers = spawn run $perl $fixture $source $dest $ready $finish ?
    defer { peers.cancel(signal: "KILL", kill_after: 0ms) }
    let script = fp"{root}/copy.xsh"
    script.write("let _ = fs.copy_file(Path(args[0]), Path(args[1]), reflink: \"never\")?\nprint \"completed\"\n")
    let copier = spawn process.command_argv(
      ctx.xsh_bin, [ctx.xsh_bin, script, source, dest], root, {}, b"", out, err,
    )?
    defer {
      if let Ok(_) = process.kill(copier.pid, signal: "0") {
        copier.cancel(signal: "KILL", kill_after: 0ms)
      }
    }
    # The marker proves the exact binary sentinel reached the other FIFO.
    # The helper holds the input writer open and idle until explicitly released.
    let started = time.now()
    while ! ready.exists() {
      if time.now() - started > 5000 {
        test.fail(f"FIFO sentinel did not arrive: {err.read_text()?}")
      }
      time.sleep(10ms)
    }
    if signal == "continue" {
      finish.write("close writer")
    } else {
      process.kill(copier.pid, signal:)
    }
    let copied = process.wait_timeout([copier], 2s)?
    if let child = copied {
      if signal == "continue" {
        assert child.status.shell_code()? == 0, err.read_text()?
        assert out.read_text()? == "completed\n"
      } else {
        assert child.status.shell_code()? == 3, f"{signal}: {err.read_text()?}"
        assert out.read_text()? == ""
        finish.write("close writer")
      }
    } else {
      test.fail(f"{signal} did not finish the connected FIFO copy")
    }
    let checked = process.wait_timeout([peers], 3s)?
    if let child = checked {
      assert child.status.shell_code()? == 0
    } else {
      test.fail("FIFO helper did not finish its byte and EOF checks")
    }
    assert fs.stat(source)?.kind == "fifo"
    assert fs.stat(dest)?.kind == "fifo"
  }
}
