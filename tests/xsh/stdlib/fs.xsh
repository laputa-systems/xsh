test test_missing_file_read_propagates_structured_error { |ctx|
  let missing = test.temp_path(ctx, name: "missing-read")
  test.expect(
    ctx,
    f"""let _ = p"{missing}".read_bytes()?
""",
    status: 3,
    stderr: ["fs-read"],
  )?
}

test test_fs_walk_and_files_take_any_break_and_count { |ctx|
  let root = test.temp_dir(ctx, name: "fs-walk-stage")?
  var index = 0
  while index < 50 {
    fp"{root}/f{index}.txt".write("x")
    index = index + 1
  }

  let first3 = fs.files(root)
    |> take(3)
    |> map .name
  assert first3.len() == 3
  assert fs.walk(root) |> any .kind == "file"

  var visited = []
  for entry in fs.files(root) {
    visited += [entry.name]
    break when visited.len() >= 2
  }

  assert visited.len() == 2
  assert (fs.files(root) |> count()) == 50
}

test test_fs_children_for_yields_precollected_entries { |ctx|
  let root = test.temp_dir(ctx, name: "fs-children-for")?
  fp"{root}/second".write("2")
  fp"{root}/first".write("1")

  let names = collect {
    for entry in fs.children(root)? { yield entry.name }
  }

  assert names == ["first", "second"]
}

test test_fs_dirs_stream_is_owned_before_materialization { |ctx|
  let root = test.temp_dir(ctx, name: "fs-dirs-owner")?
  fp"{root}/nested".mkdir()
  assert fs.dirs(root)? |> any .name == "nested"
}

test test_fs_walk_dynamic_stat_flag_preserves_metadata_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "fs-walk-dynamic-stat")?
  fp"{root}/file.txt".write("data")
  test.expect(
    ctx,
    f"""
let root = p"{root}"
let use_stat = false
let entry = fs.walk(root, stat: use_stat) |> first()?
print ${{entry.size}}
""",
    status: 3,
    stderr: ["metadata-unavailable"],
  )?
}

test test_fs_walk_stat_true_matches_direct_record_and_snapshots_metadata { |ctx|
  let root = test.temp_dir(ctx, name: "fs-walk-stat-record")?
  let file = fp"{root}/entry.txt"
  file.write("old")

  let walked = fs.files(root, gitignore: false) |> first()?
  let direct = fs.children(root)? |> first()?
  assert walked == direct
  assert walked.keys() == direct.keys()
  assert walked.size == 3

  file.write("new longer content")
  assert walked.size == 3
  assert walked.get("size")? == 3
}

test test_fs_files_dynamic_walk_flags_are_evaluated { |ctx|
  let root = test.temp_dir(ctx, name: "fs-files-dynamic-flags")?
  fp"{root}/normal.txt".write("data")
  fp"{root}/ignored.txt".write("ignored")
  fp"{root}/.hidden.txt".write("hidden")
  fp"{root}/.gitignore".write(
    """ignored.txt
""",
  )

  let include_hidden = true
  let exclude_hidden = false
  assert fs.files(root, gitignore: false, hidden: include_hidden) |> any .name == ".hidden.txt"
  assert ! (fs.files(root, gitignore: false, hidden: exclude_hidden) |> any .name == ".hidden.txt")

  let use_gitignore = true
  let skip_gitignore = false
  assert ! (fs.files(root, gitignore: use_gitignore) |> any .name == "ignored.txt")
  assert fs.files(root, gitignore: skip_gitignore) |> any .name == "ignored.txt"

  let use_stat = true
  let normal = fs.files(root, stat: use_stat)
    |> where .name == "normal.txt"
    |> first()?
  assert normal.size == 4

  test.expect(
    ctx,
    f"""
let root = p"{root}"
let use_stat = false
let entry = fs.files(root, stat: use_stat) |> where .name == "normal.txt" |> first()?
print ${{entry.size}}
""",
    status: 3,
    stderr: ["metadata-unavailable"],
  )?
}

test test_fs_remove_deletes_trees_without_following_symlinks { |ctx|
  let root = test.temp_dir(ctx, name: "fs-remove-tree")?
  let outside = fp"{root}/outside"
  outside.mkdir()
  fp"{outside}/kept.txt".write("kept")
  let tree = fp"{root}/tree"
  fp"{tree}/nested/deeper".mkdir()
  fp"{tree}/nested/deeper/file.txt".write("gone")
  fp"{tree}/nested/link".symlink(to: outside)

  tree.remove(missing_ok: false)
  assert ! tree.exists()?
  assert fp"{outside}/kept.txt".read_text()? == "kept"

  let path_tree = fp"{root}/path-tree"
  fp"{path_tree}/child".mkdir()
  fp"{path_tree}/child/file.txt".write("gone")
  path_tree.remove(missing_ok: false)
  assert ! path_tree.exists()?
}

test test_fs_staged_writes_report_the_os_error_number { |ctx|
  let root = test.temp_dir(ctx, name: "staged-errno")?
  let missing = fp"{root}/missing"
  match fp"{missing}/file".write_atomic("data") {
    Ok(_) => test.fail("a missing directory took a staged file")
    Err(failure) => assert failure.errno == 2, failure.message
  }
  match fs.tempdir_in(missing) {
    Ok(_) => test.fail("a missing directory took a temporary one")
    Err(failure) => assert failure.errno == 2, failure.message
  }
}

test test_fs_staged_install_reports_the_os_error_number { |ctx|
  if applet.current_euid() == 0 {
    test.skip("root bypasses directory write permissions")
    return
  }

  let root = test.temp_dir(ctx, name: "install-errno")?
  let source = fp"{root}/source"
  source.write("data")
  let restricted = fp"{root}/restricted"
  restricted.mkdir()
  defer { restricted.chmod(0o700) }
  restricted.chmod(0o500)
  match fs.install(source, fp"{restricted}/file", 0o600) {
    Ok(_) => test.fail("a directory without write permission took a staged file")
    Err(failure) => assert failure.errno == 13, failure.message
  }
}

test test_fs_write_atomic_keeps_plain_write_modes { |ctx|
  let root = test.temp_dir(ctx, name: "fs-atomic-mode")?
  let plain = fp"{root}/plain.txt"
  let atomic = fp"{root}/atomic.txt"
  plain.write("plain")
  atomic.write_atomic("atomic")
  # A new file gets the mode a plain write gives under the same umask, not
  # the temporary file's private 0600.
  assert atomic.metadata()?.mode % 512 == plain.metadata()?.mode % 512

  # Replacing a file keeps its mode, as a plain write over it does.
  atomic.chmod(0o751)
  atomic.write_atomic("replaced")
  assert atomic.read_text()? == "replaced"
  assert atomic.metadata()?.mode % 512 == 0o751
}

test test_path_mkdir_defaults_to_parents_and_rename_preserves_existing_entries { |ctx|
  let root = test.temp_dir(ctx, name: "path-defaults")?
  let dir = root / "new" / "nested"
  assert dir.mkdir(parents: false) is Err(_)
  dir.mkdir()
  dir.mkdir()
  assert dir.mkdir(parents: false) is Err(_)
  let old = dir / "old"
  let source = dir / "source"
  old.write("old")
  source.write("new")
  assert source.rename(to: old) is Err(_)
  assert old.read_text()? == "old"
  assert source.read_text()? == "new"
  source.rename(to: old, overwrite: true)
  assert old.read_text()? == "new"
  assert !source.exists()?
  let link = dir / "link"
  link.symlink(to: p"missing")
  assert old.rename(to: link) is Err(_)
  assert link.readlink()? == p"missing"
  old.rename(to: link, overwrite: true)
  assert !link.is_symlink()?
  assert link.read_text()? == "new"
  assert !(dir / "missing").exists()?
}

test test_path_copy_gives_a_new_destination_the_source_mode { |ctx|
  let root = test.temp_dir(ctx, name: "fs-copy-mode")?
  let umask = fs.umask()?
  for mode in [0o755, 0o600, 0o4751] {
    let source = fp"{root}/source-{mode}"
    let dest = fp"{root}/dest-{mode}"
    source.write("#!/bin/sh\n", mode:)
    source.copy(to: dest)
    let copied = dest.metadata()?.mode % 4096
    assert copied == (mode % 512).clear_bits(umask), f"{mode}: {copied}"
  }

  # An existing destination keeps its own mode, as cp does.
  let existing = fp"{root}/existing"
  existing.write("old", mode: 0o640)
  fp"{root}/source-{0o755}".copy(to: existing, overwrite: true)
  assert existing.read_text()? == "#!/bin/sh\n"
  assert existing.metadata()?.mode % 4096 == 0o640.clear_bits(umask)
}

# The parameter keeps the post-close operation on the runtime error path.
proc assert_closed_temp_root_rejects_host_path(root: FsRoot) [fs] {
  test.error_kind(root.host_path(), "fs-root")
}

test test_fs_tree_metadata_install_and_locking { |ctx|
  let root = test.temp_dir(ctx, name: "fs")?
  let src = fp"{root}/src"
  let nested = fp"{src}/nested"
  nested.mkdir()
  let file = fp"{nested}/data.txt"
  file.write("hello")
  fp"{nested}/bytes.bin".write(b"bytes")
  fp"{nested}/atomic.txt".write_atomic("atomic")
  fp"{nested}/atomic.bin".write_atomic(b"atomic-bytes")
  file.chmod(0o755)
  assert file.read_text()? == "hello"
  assert file.exists()?
  assert file.executable()?
  let file_meta = file.metadata()?
  assert file_meta.name == "data.txt"
  assert file_meta.executable
  assert file_meta.owner_executable
  assert file_meta.group_executable
  assert file_meta.other_executable
  assert fs.executable(file_meta.mode)
  assert fs.owner_executable(file_meta.mode)
  assert fs.group_executable(file_meta.mode)
  assert fs.other_executable(file_meta.mode)
  assert ! fs.world_writable(file_meta.mode)
  assert fs.setuid(0o4755)
  assert fs.setgid(0o2755)
  assert fs.sticky(0o1777)
  assert ! fs.setuid(0o0755)
  assert ! fs.setgid(0o0755)
  assert ! fs.sticky(0o0755)
  assert ! file_meta.world_writable
  assert fs.filesystem_stats(root)?.blocks_1k > 0
  let mounts = fs.mounts()?.collect()
  assert ! mounts.is_empty()
  assert mounts |> any .mounted_on == "/"
  let root_mount = fs.mount_for(root)?
  assert root_mount.blocks_1k > 0
  assert root_mount.available_1k >= 0
  assert root_mount.capacity_percent >= 0
  assert root_mount.fstype != ""
  assert fs.cwd()?.display() != ""
  let gitroot = fs.gitroot()?
  assert fp"{gitroot}/docs/SPEC.md".exists()?
  let children = fs.children(nested)? |> sort-by .name
  let listed = fs.children(nested, stat: true, ordered: true)? |> sort-by .name
  assert children.len() == listed.len()
  assert fs.children(nested, stat: false, ordered: false)? |> any .name == "data.txt"
  test.expect(
    ctx,
    f"""
let entry = fs.children(fp"{nested}", stat: false, ordered: false)? |> first()?
print \$entry.size
""",
    status: 3,
    stderr: ["metadata-unavailable"],
  )?
  assert fs.walk(src)? |> any .name == "data.txt"
  assert fs.files(src)? |> any .name == "data.txt"
  assert fs.dirs(src)? |> any .name == "nested"
  let cache = fp"{root}/remote-cache"
  fp"{cache}/packages".mkdir()
  let tarball = fp"{cache}/packages/pkg.tar"
  tarball.write("package")
  fp"{root}/old-build".mkdir()
  fp"{root}/old-file".write("stale")

  for entry in fs.children(root)? {
    if entry.name != "remote-cache" and entry.name != "src" {
      entry.path.remove()
    }
  }

  assert cache.exists()?
  assert cache.exists()?
  assert tarball.exists()?
  let copied = fp"{root}/copied.txt"
  file.copy(to: copied)
  assert copied.read_text()? == "hello"
  let renamed = fp"{root}/renamed.txt"
  copied.rename(to: renamed)
  assert ! copied.exists()?
  assert renamed.read_text()? == "hello"
  let tree = fp"{root}/tree-copy"
  let tree_result = fs.copy_tree(src, tree)?
  assert tree_result.files >= 4
  assert fp"{tree}/nested/data.txt".read_text()? == "hello"
  let install_dest = fp"{root}/install/bin/data.txt"
  fs.install(file, install_dest, 0o600)
  assert install_dest.metadata()?.mode % 512 == 0o600
  let current_user = user.current()?
  let current_group = group.current()?
  fs.install_as(file, fp"{root}/install-as/data.txt", 0o600, current_user, current_group)
  install_dest.chmod(0o644)
  fs.chown(install_dest, current_user)
  fs.chgrp(install_dest, current_group)
  assert install_dest.metadata()?.mode % 512 == 0o644
  let fifo = fp"{root}/fifo"
  fs.mkfifo(fifo, 0o600)
  assert fifo.exists()?
  fs.fsync(file)
  fs.sync()
  let link = fp"{root}/link"
  link.symlink(to: file)
  assert link.readlink()?.display() == file.display()
  let lock_file = fp"{root}/lock"
  let lock = fs.lock(lock_file, shared: true)?
  assert lock.path == lock_file
  assert lock.shared
  fs.unlock(lock)
  let manifest_result = fs.remove_manifest(root, [p"renamed.txt", p"missing.txt"], missing_ok: true, prune_dirs: false)?
  assert manifest_result.removed == 1
  assert manifest_result.missing == 1
  fp"{root}/missing-again".remove()
  tree.remove(missing_ok: false)
  let temp_file = fs.tempfile()?
  let temp_file_path = temp_file.path.require(RelPath)?
  assert temp_file.root.exists(temp_file_path)?
  temp_file.root.write(temp_file_path, "temp")
  assert temp_file.root.read_text(temp_file_path)? == "temp"
  temp_file.root.close()
  let temp_dir = fs.tempdir()?
  temp_dir.mkdir(p"child")
  assert temp_dir.metadata(p"child")?.kind == "dir"
  let temp_path = temp_dir.host_path()?
  fp"{temp_path}/host-path.txt".write("host")
  assert temp_dir.read_text(p"host-path.txt")? == "host"
  let closed_temp_dir = temp_dir
  temp_dir.close()
  assert_closed_temp_root_rejects_host_path(closed_temp_dir)
  let home = fs.user_root("home")?
  assert home.exists(p".")?
  home.close()
  let project = fs.project_root("cache", "dev", "LaputaSystems", "xsh-test")?
  project.mkdir(p"project-directories-check", parents: true)
  assert project.exists(p"project-directories-check")?
  project.remove(p"project-directories-check", dir: true)
  project.close()
  test.error_kind(fs.user_root("bogus"), "fs-dir")
  test.error_kind(fs.project_root("bogus", "dev", "LaputaSystems", "xsh-test"), "fs-dir")
}

test test_directory_errors_name_operation_and_path { |ctx|
  let file = test.temp_path(ctx, name: "not-a-directory")
  file.write("blocked")
  test.expect(ctx, "let _ = fs.user_root(\"home\")?\n",
    env: {HOME: file}, status: 3, stderr: [f"fs-dir: open {file}:"])?
  if system.uname()?.sysname == "Linux" {
    test.expect(ctx, "let _ = fs.project_root(\"cache\", \"dev\", \"LaputaSystems\", \"xsh-test\")?\n",
      env: {XDG_CACHE_HOME: file}, status: 3, stderr: [f"fs-dir: create {file}/xsh-test:"])?
  }
}

test test_fs_root_operations_reject_traversal { |ctx|
  let root_dir = test.temp_dir(ctx, name: "fs-root")?
  let outside = test.temp_dir(ctx, name: "fs-root-outside")?
  fp"{outside}/secret.txt".write("secret")
  let root = fs.open_root(root_dir)?
  root.mkdir(p"nested")
  root.mkdir(p"restricted", mode: 0o700)
  assert root.metadata(p"restricted")?.mode % 512 == 0o700
  root.mkdir(p"parents/child", parents: true)
  assert root.exists(p"parents/child")?
  root.write(p"nested/data.txt", "rooted")
  assert root.read_text(p"nested/data.txt")? == "rooted"
  let observed = root.read_result(p"nested/data.txt")?
  assert observed.state == "observed"
  assert observed.data == b"rooted"
  assert observed.errno == null
  assert ! observed.truncated
  let filesystem = root.filesystem_stats(p".")?
  assert filesystem.state == "observed"
  assert filesystem.total_bytes != null and filesystem.total_bytes > 0
  assert filesystem.used_bytes != null and (filesystem.used_bytes ?? -1) >= 0
  assert filesystem.available_bytes != null and (filesystem.available_bytes ?? -1) >= 0
  assert filesystem.block_size_bytes != null and filesystem.block_size_bytes > 0
  let nested_filesystem = root.filesystem_stats(p"nested")?
  assert nested_filesystem.state == "observed"
  let file_filesystem = root.filesystem_stats(p"nested/data.txt")?
  assert file_filesystem.state == "observed"
  assert file_filesystem.total_bytes == nested_filesystem.total_bytes
  let absent_filesystem = root.filesystem_stats(p"nested/missing")?
  assert absent_filesystem.state == "absent"
  assert absent_filesystem.error_kind == "not_found"
  let limited = root.read_result(p"nested/data.txt", max_bytes: 2)?
  assert limited.data == b"ro"
  assert limited.truncated
  let missing = root.read_result(p"nested/missing.txt")?
  assert missing.state == "absent"
  assert missing.error_kind == "not_found"
  assert missing.errno != null
  test.error_kind(
    root.read_result(p"nested/data.txt", max_bytes: -1),
    "fs-root-read-result",
  )
  let empty_directory = root.children(p"parents/child")?
  assert empty_directory.state == "complete"
  assert empty_directory.enumeration_succeeded
  assert empty_directory.children == []
  let absent_directory = root.children(p"absent")?
  assert absent_directory.state == "absent"
  assert absent_directory.error_kind == "not_found"
  assert ! absent_directory.enumeration_succeeded
  assert root.children(p"nested")?.children == [p"nested/data.txt"]
  root.write(p"nested/data.bin", b"rooted\0bytes")
  assert root.children(p"nested")?.children == [p"nested/data.bin", p"nested/data.txt"]
  let truncated_directory = root.children(p"nested", max_entries: 1)?
  assert truncated_directory.state == "truncated"
  assert ! truncated_directory.enumeration_succeeded
  assert truncated_directory.children == [p"nested/data.bin"]
  assert root.read_bytes(p"nested/data.bin")? == b"rooted\0bytes"
  root.write_atomic(p"nested/data.txt", "atomic")
  assert root.read_text(p"nested/data.txt")? == "atomic"
  root.chmod(p"nested/data.txt", 0o700)
  assert root.metadata(p"nested/data.txt")?.mode % 512 == 0o700
  assert root.exists(p"nested/data.txt")?
  assert ! root.exists(p"nested/missing.txt")?
  assert root.metadata(p"nested/data.txt")?.kind == "file"
  let nested_root = root.open_root(p"nested")?
  assert nested_root.read_text(p"data.txt")? == "atomic"
  root.symlink(target: p"data.txt", path: p"nested/internal-link")
  assert root.readlink(p"nested/internal-link")?.display() == "data.txt"
  assert root.read_text(p"nested/internal-link")? == "atomic"
  assert root.read_text(p"nested/../nested/data.txt")? == "atomic"
  let source_root = fs.open_root(outside)?
  fs.root_install_file(source_root, p"secret.txt", root, p"installed/secret.txt", 0o600)
  assert root.read_text(p"installed/secret.txt")? == "secret"
  assert root.metadata(p"installed/secret.txt")?.mode % 512 == 0o600
  source_root.write(p"secret.txt", "changed")

  test.error_kind(
    fs.root_install_file(source_root, p"secret.txt", root, p"installed/secret.txt", 0o600),
    "fs-root-install",
  )

  fs.root_install_file(source_root, p"secret.txt", root, p"installed/secret.txt", 0o600, overwrite: true)
  assert root.read_text(p"installed/secret.txt")? == "changed"
  fp"{root_dir}/nested/link".symlink(to: fp"{outside}/secret.txt")
  test.error_kind(root.read_text(p"nested/link"), "fs-root-read")
  let escaped_directory = root.children(p"nested/link")?
  assert ! escaped_directory.enumeration_succeeded
  test.error_kind(root.write_atomic(p"missing/parent.txt", "x"), "fs-root-write")
  root.remove(p"nested/data.txt")
  assert ! root.exists(p"nested/data.txt")?
  source_root.close()
  nested_root.close()
  root.close()
}

test test_fs_root_stat_preserves_metadata_and_symlink_policy { |ctx|
  let root_dir = test.temp_dir(ctx, name: "fs-root-stat")?
  let root = fs.open_root(root_dir)?
  root.mkdir(p"nested")
  root.write(p"nested/data.txt", "rooted")
  root.symlink(target: p"data.txt", path: p"nested/link")

  let file = root.stat(p"nested/data.txt")?
  assert file.kind == "file"
  assert file.size == 6
  assert file.mode > 0 and file.blocks_512 >= 0 and file.blksize > 0
  assert file.uid >= 0 and file.gid >= 0 and file.rdev >= 0
  assert file.dev >= 0 and file.ino > 0 and file.nlink > 0
  assert file.atime_ns > 0 and file.mtime_ns > 0 and file.ctime_ns > 0

  let link = root.stat(p"nested/link")?
  assert link.kind == "symlink"
  let followed = root.stat(p"nested/link", follow_symlinks: true)?
  assert followed.kind == "file"
  assert followed.dev == file.dev and followed.ino == file.ino

  let directory = root.stat(p"nested")?
  assert directory.kind == "dir"
  test.error_kind(root.stat(p"nested/missing"), "fs-root-stat")
  root.close()
}

test test_fs_root_children_reads_without_search_permission { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("Linux descriptor semantics are required")
    return
  }
  if unix.id()?.euid == 0 {
    test.skip("root bypasses directory permission checks")
    return
  }

  let root_dir = test.temp_dir(ctx, name: "fs-root-read-no-search")?
  let blocked = fp"{root_dir}/blocked"
  blocked.mkdir()
  fp"{blocked}/child".write("data")
  defer { blocked.chmod(0o700) }
  blocked.chmod(0o600)
  let root = fs.open_root(root_dir)?
  defer root.close()
  let listing = root.children(p"blocked")?
  assert listing.enumeration_succeeded
  assert listing.children == [p"blocked/child"]
  assert root.stat(p"blocked/child") is Err(_)
}

test test_fs_root_and_children_preserve_non_utf8_name { |ctx|
  if system.uname()?.sysname == "Darwin" {
    test.skip("macOS filesystems reject non-UTF-8 filenames")
    return
  }

  let dir = test.temp_dir(ctx, name: "fs-raw-name")?
  let root = fs.open_root(dir)?
  let raw_name = (b"raw\xfffile" as Path).require(RelPath)?
  root.write(raw_name, b"ok")
  assert root.read_bytes(raw_name)? == b"ok"
  assert root.children(p".")?.children == [raw_name]

  let entries = fs.children(dir)?.collect()
  assert entries.len() == 1
  assert entries[0].path.relative_to(dir) == raw_name
  assert entries[0].path.read_bytes()? == b"ok"
  root.close()
}

test test_fs_root_atomic_interruption_keeps_old_file_and_contains_partial_write { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("SIGXFSZ resource-limit behavior is required")
    return
  }

  let root_dir = test.temp_dir(ctx, name: "fs-root-atomic-interruption")?
  let outside = test.temp_dir(ctx, name: "fs-root-atomic-interruption-outside")?
  let outside_sentinel = fp"{outside}/sentinel"
  outside_sentinel.write("outside")

  let root = fs.open_root(root_dir)?
  root.write(p"state", "old")

  let child = test.run_script(
    ctx,
    """
process.set_signal_action("XFSZ", "default")?
process.set_rlimit("fsize", soft: 4096)?
let root = fs.open_root(args[0] as Path)?
root.write_atomic(p"state", bytes.zero(8192)?)
""",
    [root_dir],
  )?

  assert child.status == 153, f"status={child.status} stdout={child.stdout} stderr={child.stderr}"
  assert root.read_text(p"state")? == "old"
  let leftovers = [entry for entry in root.children(p".")?.children if entry != p"state"]
  assert leftovers.len() == 1
  let partial_path = leftovers[0]
  let partial = root.stat(partial_path)?
  assert partial.kind == "file" and partial.size == 4096
  assert outside_sentinel.read_text()? == "outside"
  assert fs.children(outside)?.collect().len() == 1
}

test test_fs_root_atomic_publication_keeps_hardlinks_and_confines_symlinks { |ctx|
  let root_dir = test.temp_dir(ctx, name: "fs-root-atomic-boundary")?
  let outside = test.temp_dir(ctx, name: "fs-root-atomic-outside")?
  let outside_link = fp"{outside}/retained"
  let outside_secret = fp"{outside}/secret"
  outside_secret.write("outside")

  let root = fs.open_root(root_dir)?
  root.write(p"linked", "old")
  fs.link(fp"{root_dir}/linked", outside_link)
  let original = root.stat(p"linked")?
  assert original.nlink == 2

  root.write_atomic(p"linked", "new")
  let published = root.stat(p"linked")?
  let retained = fs.stat(outside_link)?
  assert root.read_text(p"linked")? == "new"
  assert outside_link.read_text()? == "old"
  assert published.ino != original.ino
  assert retained.ino == original.ino

  root.symlink(target: outside_secret, path: p"escape")
  test.error_kind(root.read_text(p"escape"), "fs-root-read")
  root.write_atomic(p"escape", "contained")
  assert root.stat(p"escape")?.kind == "file"
  assert root.read_text(p"escape")? == "contained"
  assert outside_secret.read_text()? == "outside"

  root.mkdir(p"occupied")
  root.write(p"occupied/data", "stable")
  assert root.write_atomic(p"occupied", "replacement") is Err(_)
  assert root.read_text(p"occupied/data")? == "stable"
  assert root.children(p".")?.children == [p"escape", p"linked", p"occupied"]
}

test test_fs_root_atomic_permission_failure_keeps_existing_file { |ctx|
  if applet.current_euid() == 0 {
    test.skip("root bypasses directory write permissions")
    return
  }

  let root_dir = test.temp_dir(ctx, name: "fs-root-atomic-permission")?
  let root = fs.open_root(root_dir)?
  root.mkdir(p"restricted")
  root.write(p"restricted/state", "old")
  defer { root.chmod(p"restricted", 0o700) }
  root.chmod(p"restricted", 0o500)

  let result = root.write_atomic(p"restricted/state", "new")
  root.chmod(p"restricted", 0o700)
  assert result is Err(_)
  assert root.read_text(p"restricted/state")? == "old"
}

test test_fs_root_symlink_preserves_default_parents_with_named_overwrite { |ctx|
  let root_dir = test.temp_dir(ctx, name: "root-symlink-overwrite-defaults")?
  let root = fs.open_root(root_dir)?
  let overwrite = false
  root.symlink(target: p"target", path: p"nested/link", overwrite:)
  assert root.readlink(p"nested/link")?.display() == "target"
  root.close()
}

test test_fs_walk_filters_large_flat_directory { |ctx|
  let root = test.temp_dir(ctx, name: "fs-walk-flat")?
  let sub = fp"{root}/sub"
  let ignored = fp"{root}/ignored"
  sub.mkdir()
  ignored.mkdir()

  fp"{root}/.gitignore".write("""ignored/
*.log
""")

  for index in [0] |> range(0, 200) {
    fp"{sub}/f{index}.txt".write("x")
    fp"{sub}/f{index}.log".write("x")
  }

  fp"{ignored}/hidden.txt".write("x")

  let paths = fs.walk(root)
    |> map .path.display()
    |> sort-by .

  let file_count = fs.files(root) |> count()
  let has_hidden = paths |> any "hidden" in .

  # 200 .txt files survive; plus root and sub directories.
  assert paths.len() == 202
  assert file_count == 200
  assert has_hidden == false
}

test test_fs_walk_honors_gitignore_by_default_and_can_disable_it { |ctx|
  let root = test.temp_dir(ctx, name: "fs-walk-gitignore")?
  fp"{root}/ignored".mkdir()
  fp"{root}/nested".mkdir()
  fp"{root}/build".mkdir()
  fp"{root}/.git".mkdir()
  fp"{root}/.cache".mkdir()

  fp"{root}/.gitignore".write("""ignored/
*.log
!keep.log
/build
""")

  fp"{root}/visible.txt".write("visible")
  fp"{root}/a.log".write("ignored")
  fp"{root}/keep.log".write("kept")
  fp"{root}/ignored/hidden.txt".write("ignored")
  fp"{root}/nested/a.log".write("ignored")
  fp"{root}/build/output.txt".write("ignored")
  fp"{root}/.git/config".write("ignored")
  fp"{root}/.cache/secret.txt".write("hidden")
  fp"{root}/.env".write("hidden")

  let filtered = fs.files(root)
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let raw = fs.files(root, gitignore: false)
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let raw_hidden = fs.files(root, gitignore: false, hidden: true)
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  assert "visible.txt" in filtered
  assert "keep.log" in filtered
  assert ! ("a.log" in filtered)
  assert ! ("ignored/hidden.txt" in filtered)
  assert ! ("nested/a.log" in filtered)
  assert ! ("build/output.txt" in filtered)
  assert ! (".git/config" in filtered)
  assert ! (".cache/secret.txt" in filtered)
  assert ! (".env" in filtered)
  assert "a.log" in raw
  assert "ignored/hidden.txt" in raw
  assert "nested/a.log" in raw
  assert "build/output.txt" in raw
  assert ! (".git/config" in raw)
  assert ! (".cache/secret.txt" in raw)
  assert ! (".env" in raw)
  assert ".gitignore" in raw_hidden
  assert ".git/config" in raw_hidden
  assert ".cache/secret.txt" in raw_hidden
  assert ".env" in raw_hidden
}

test test_fs_optional_arguments_accept_positional_forms { |ctx|
  # Positional optional arguments must compile and behave identically to the
  # equivalent named form (regression for compact-runtime fs.files/fs.walk).
  let root = test.temp_dir(ctx, name: "fs-positional-optional")?
  fp"{root}/nested".mkdir()
  fp"{root}/.git".mkdir()
  fp"{root}/.gitignore".write(""".git/
*.log
""")
  fp"{root}/a.txt".write("text")
  fp"{root}/b.log".write("ignored")
  fp"{root}/nested/c.txt".write("text")
  fp"{root}/.git/config".write("ignored")

  let by_name = fs.files(root, gitignore: false)
    |> sort-by .path
    |> map { |e|
      e.path.display()
    }
    |> collect()
  let by_position = fs.files(root, false)
    |> sort-by .path
    |> map { |e|
      e.path.display()
    }
    |> collect()
  assert by_position.join(",") == by_name.join(",")

  let walk_by_name = fs.walk(root, gitignore: false)
    |> sort-by .path
    |> map { |e|
      e.path.display()
    }
    |> collect()
  let walk_by_position = fs.walk(root, false)
    |> sort-by .path
    |> map { |e|
      e.path.display()
    }
    |> collect()
  assert walk_by_position.join(",") == walk_by_name.join(",")
  assert "b.log" in by_name.join(",")
  assert "nested/c.txt" in by_name.join(",")
}

test test_fs_files_recurses_with_raw_walk_and_preserves_entry_ext { |ctx|
  let root = test.temp_dir(ctx, name: "fs-files-recursive")?
  fp"{root}/include/bits".mkdir()
  fp"{root}/include/sys".mkdir()
  fp"{root}/src".mkdir()
  fp"{root}/obj".mkdir()

  fp"{root}/.gitignore".write("""*.lo
*.so
*.a
/obj/
""")

  fp"{root}/include/top.h".write("top")
  fp"{root}/include/bits/alltypes.h".write("bits")
  fp"{root}/include/sys/stat.h".write("sys")
  fp"{root}/src/main.c".write("main")
  fp"{root}/src/Makefile".write("all:")
  fp"{root}/src/skip.lo".write("obj")
  fp"{root}/obj/hidden.h".write("hidden")

  let raw_headers = fs.files(fp"{root}/include", gitignore: false)
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let filtered = fs.files(root)
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let c_files = fs.files(fp"{root}/src", gitignore: false) |> where .ext == "c"
  let dot_c_files = fs.files(fp"{root}/src", gitignore: false) |> where .ext == ".c"

  let source_headers = fs.files(root, exts: ["h", "c"])
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let extensionless = fs.files(root, exts: [""])
    |> sort-by .path
    |> map { |entry|
      entry.path.strip_prefix(root)?.display()
    }

  let cheap_c = fs.files(root, gitignore: false, stat: false, exts: ["c"]) |> first()?
  assert raw_headers.len() == 3
  assert "include/top.h" in raw_headers
  assert "include/bits/alltypes.h" in raw_headers
  assert "include/sys/stat.h" in raw_headers
  assert "include/top.h" in filtered
  assert "include/bits/alltypes.h" in filtered
  assert "include/sys/stat.h" in filtered
  assert "src/main.c" in filtered
  assert ! ("src/skip.lo" in filtered)
  assert ! ("obj/hidden.h" in filtered)
  assert c_files.len() == 1
  assert c_files[0].name == "main.c"
  assert c_files[0].ext == "c"
  assert dot_c_files.is_empty()
  assert source_headers.len() == 4
  assert "include/top.h" in source_headers
  assert "src/main.c" in source_headers
  assert ! ("src/skip.lo" in source_headers)
  assert (fs.files(root, exts: [".c"]) |> count()) == 0
  assert extensionless.len() == 1
  assert "src/Makefile" in extensionless
  assert cheap_c.name == "main.c"
  assert cheap_c.ext == "c"
  assert cheap_c.kind == "file"
  test.expect(
    ctx,
    f"""
let entry = fs.files(fp"{root}", false, false, [], true) |> first()?
print \$entry.size
""",
    status: 3,
    stderr: ["metadata-unavailable"],
  )?
  assert cheap_c.path.strip_prefix(root)?.display() == "src/main.c"
}

test test_filesystem_path_and_install_apis { |ctx|
  let root = test.temp_dir(ctx, name: "fs-path-install")?
  let note = fp"{root}/note.txt"
  note.write_atomic("old")

  note.write_atomic("""hello
""")

  let note_text = note.read_text()?
  note.chmod(0o600)
  let link = fp"{root}/note.link"
  link.symlink(to: note)
  let entries = fs.children(root) |> sort-by .name
  let files = fs.children(root) |> where .kind == "file"
  let usage = root.du()?
  let renamed = note.with_ext("log")
  let stripped = note.strip_prefix(root)?
  let resolved = root.resolve()?
  let cwd = fs.cwd()?
  let scratch = fs.tempdir()?
  let temp = fs.tempfile()?
  assert entries[0].name == "note.link"
  assert entries[1].name == "note.txt"
  assert files[0].mode % 512 == 0o600
  assert files[0].uid >= 0
  assert files[0].modified > 0
  assert renamed.name == "note.log"
  assert renamed.ext == "log"
  assert note.parent().name() == root.name()
  assert stripped == "note.txt"
  assert usage >= 6
  assert resolved.name() == root.name()

  assert note_text == """hello
"""

  assert scratch.exists(p".")?
  let temp_path = temp.path.require(RelPath)?
  assert temp.root.exists(temp_path)?
  let copy = fp"{root}/copy.txt"
  let moved = fp"{root}/moved.txt"
  let hard = fp"{root}/hard.txt"
  let empty = fp"{root}/empty"
  note.copy(to: copy)
  let refused = note.copy(to: copy)
  copy.rename(to: moved)
  moved.truncate(4)
  let moved_text = moved.read_text()?
  let moved_meta = moved.metadata()?
  let installed = fp"{root}/bin/tool"
  fs.install(moved, installed, 0o755)
  let install_refused = fs.install(moved, installed, 0o755)
  fs.install(moved, installed, 0o700, parents: false, overwrite: true)
  let installed_meta = installed.metadata()?
  fs.fsync(installed)
  let fifo = fp"{root}/control"
  fs.mkfifo(fifo, 0o600)
  let fifo_meta = fifo.metadata()?
  let install_link = fp"{root}/installed.link"
  install_link.symlink(to: installed)
  let symlink_refused = fs.install(moved, install_link, 0o755)
  fp"{root}/stamp".touch()
  empty.mkdir()
  empty.remove_dir()
  moved.hardlink(at: hard)
  hard.unlink()
  let link_target = link.readlink()?
  assert moved_text == "hell"
  assert moved_meta.size == 4
  assert link_target.display() == note.display()
  assert cwd.name() != ""
  assert installed_meta.mode % 512 == 0o700
  assert installed.read_text()? == moved_text
  assert fifo_meta.kind == "other"
  test.error_kind(refused, "fs-copy")
  test.error_kind(install_refused, "fs-install")
  test.error_kind(symlink_refused, "fs-install")
  temp.root.close()
  scratch.close()
}

test test_filesystem_package_policy_apis { |ctx|
  let root = test.temp_dir(ctx, name: "package-policy-fs")?
  let src = fp"{root}/src"
  fp"{src}/dir".mkdir()
  let tool = fp"{src}/dir/tool"

  tool.write(
    """tool
""",
    mode: 0o755,
  )
  fp"{src}/tool.link".symlink(to: p"dir/tool")
  let copied = fs.copy_tree(src, fp"{root}/copy")?
  let me = user.current()?
  let grp = group.current()?
  let copied_tool = fp"{root}/copy/dir/tool"
  fs.chown(copied_tool, me)
  fs.chgrp(copied_tool, grp)
  let lock = fs.lock(fp"{root}/pm.lock")?
  assert lock.path == fp"{root}/pm.lock"
  assert ! lock.shared
  fs.unlock(lock)
  let installed = fp"{root}/image/usr/bin/tool"
  fs.install_as(copied_tool, installed, 0o755, me, grp)
  let installed_meta = installed.metadata()?
  let removed = fs.remove_manifest(fp"{root}/image", [p"usr/bin/tool"])?
  assert copied.files == 1
  assert copied.dirs == 2
  assert copied.symlinks == 1
  assert installed_meta.mode % 512 == 0o755
  assert removed.removed == 1
  assert removed.pruned_dirs == 2
  assert ! installed.exists()?
  test.error_kind(fs.remove_manifest(fp"{root}/image", [p"../escape"], missing_ok: true), "fs-remove-manifest")
  test.error_kind(fs.copy_tree(src, fp"{root}/copy"), "fs-copy-tree")
}

test test_remove_manifest_does_not_follow_linked_directories { |ctx|
  let base = test.temp_dir(ctx, name: "remove-manifest-links")?
  let root = fp"{base}/root"
  let outside = fp"{base}/outside"
  root.mkdir()
  outside.mkdir()
  fp"{outside}/victim".write("kept")
  fp"{root}/link".symlink(to: outside)
  for prune_dirs in [true, false] {
    test.error_kind(fs.remove_manifest(root, [p"link/victim"], missing_ok: true, prune_dirs:), "fs-remove-manifest")
    assert fp"{outside}/victim".read_text()? == "kept"
  }
  assert fs.remove_manifest(root, [p"link"])?.removed == 1
  test.error_kind(fp"{root}/link".is_symlink(), "fs-metadata")
  assert fp"{outside}/victim".read_text()? == "kept"
}

test test_copy_tree_copies_read_only_directories { |ctx|
  let base = test.temp_dir(ctx, name: "copy-tree-read-only")?
  let locked = fp"{base}/source/parent/locked"
  locked.mkdir()
  fp"{locked}/file".write("data")
  locked.chmod(0o555)
  defer locked.chmod(0o755)
  let copied = fp"{base}/copy/parent/locked"
  let counts = fs.copy_tree(fp"{base}/source", fp"{base}/copy")?
  assert counts.files == 1 and counts.dirs == 3
  assert fp"{copied}/file".read_text()? == "data"
  assert copied.metadata()?.mode % 512 == 0o555
  let _ = fs.copy_tree(fp"{base}/source", fp"{base}/copy", overwrite: true)?
  assert copied.metadata()?.mode % 512 == 0o555
  copied.chmod(0o755)
}

test test_rooted_operations_do_not_wait_on_a_fifo { |ctx|
  let base = test.temp_dir(ctx, name: "rooted-fifo")?
  fs.mkfifo(fp"{base}/pipe", 0o600)
  fp"{base}/directory".mkdir()
  let root = fs.open_root(base)?
  let script = fp"{base}/operation.xsh"
  script.write("""proc attempt(root: FsRoot, operation: Str) [fs, error] {
  match operation {
    "read_result" => { let _ = root.read_result(p"pipe")? }
    "read_bytes" => { let _ = root.read_bytes(p"pipe")? }
    "read_text" => { let _ = root.read_text(p"pipe")? }
    "install" => { fs.root_install_file(root, p"pipe", root, p"copy", 0o600)? }
    "metadata" => { let _ = root.metadata(p"pipe")? }
    else => { root.chmod(p"pipe", 0o640)? }
  }
}

proc main(base: Path, operation: Str) [fs, error] {
  match attempt(fs.open_root(base)?, operation) {
    Ok(_) => { print "done" }
    Err(failure) => { print $failure.message }
  }
}
""")
  for operation in ["read_result", "read_bytes", "read_text", "install", "metadata", "chmod"] {
    let expected = if operation in ["metadata", "chmod"] { "done\n" } else { "path must name a regular file\n" }
    let shown = run.text --timeout=10s ${ctx.xsh_bin} $script $base $operation
    assert shown.ends_with(expected), f"{operation}: {shown}"
  }
  test.error_kind(root.read_result(p"pipe"), "not-regular-file")
  test.error_kind(root.read_bytes(p"pipe"), "not-regular-file")
  test.error_kind(root.read_text(p"pipe"), "not-regular-file")
  test.error_kind(fs.root_install_file(root, p"pipe", root, p"copy", 0o600), "not-regular-file")
  assert fs.stat(fp"{base}/pipe")?.mode % 512 == 0o640
  assert root.read_result(p"directory")?.state == "read_failure"
}

test test_stable_tables_sort_files_and_process_records { |ctx|
  let root = test.temp_dir(ctx, name: "table-sort-process")?
  fp"{root}/small".write("a")
  fp"{root}/large".write("abcd")
  let entries = fs.children(root) |> sort-by .size
  assert entries[0].name == "small"
  assert entries[0].size == 1
  assert entries[1].name == "large"
  assert entries[1].size == 4
  assert (process.list() |> count()) > 0
}

test test_fs_walk_and_files_iteration_failures_are_catchable { |ctx|
  guard applet.current_euid() != 0 else {
    test.skip("root reads unreadable directories")
    return
  }
  let root = test.temp_dir(ctx, name: "fs-walk-denied")?
  let locked = fp"{root}/a/locked"
  locked.mkdir()
  fp"{locked}/inside.txt".write("x")
  fp"{root}/b.txt".write("x")
  locked.chmod(0o000)
  defer locked.chmod(0o755)

  let walked: Result[Int] = try {
    var count = 0
    for _ in fs.walk(root)? {
      count += 1
    }

    count
  }
  assert walked is Err(_)
  let counted: Result[Int] = try {
    fs.files(root)? |> count()
  }
  if let Err(failure) = counted {
    assert "locked" in failure.message, failure.message
  } else {
    test.fail("expected the walk to fail")
  }
}

test test_host_filesystem_errors_implement_error_facets [fs, error] { |ctx|
  let missing = test.temp_path(ctx, name: "missing-facet")
  let root = test.temp_dir(ctx, name: "facet-root")?
  let file = fp"{root}/plain.txt"
  file.write("text")
  let read = missing.read_text()
  assert read is Err(is NotFound)
  if let Err(error) = read {
    assert error is NotFound
  } else {
    assert false, "missing file read"
  }

  assert missing.read_bytes() is Err(is NotFound)
  assert missing.read_text() is Err(is NotFound)
  assert fs.files(missing) is Err(is NotFound)
  let below_file = fp"{file}/child".read_text()
  assert below_file is Err(is HostIo)
  assert ! (below_file is Err(is NotFound))
}

proc refused_lock(link: Path, eloop: Int) [fs, error] {
  let locked = fs.lock(link)
  test.error_kind(locked, "fs-lock", message: "lock path is a symlink")
  if let Err(failure) = locked { assert failure.errno == eloop }
}

test test_fs_lock_applies_mode_only_at_creation { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-create-mode")?
  let umask = fs.umask()?
  let default = fp"{dir}/default"
  let default_lock = fs.lock(default)?
  assert default.metadata()?.mode % 4096 == 0o666.clear_bits(umask)
  fs.unlock(default_lock)

  let private = fp"{dir}/private"
  let private_lock = fs.lock(private, mode: 0o600)?
  assert private.metadata()?.mode % 4096 == 0o600.clear_bits(umask)
  fs.unlock(private_lock)

  let existing = fp"{dir}/existing"
  existing.write("keep", mode: 0o640)
  let existing_lock = fs.lock(existing, true, true, mode: 0o600)?
  assert existing_lock.shared
  assert existing.metadata()?.mode % 4096 == 0o640
  assert existing.read_text()? == "keep"
  fs.unlock(existing_lock)
}

test test_fs_lock_create_mode_respects_child_umask { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-create-umask")?
  let script = fp"{dir}/lock.xsh"
  script.write("""
let lock = fs.lock(p"private", mode: 0o600)?
fs.unlock(lock)
""")
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script], cwd: dir)
  assert process.run(command, umask: 0o200)?.ok
  assert fp"{dir}/private".metadata()?.mode % 4096 == 0o400
}

test test_fs_lock_rejects_out_of_range_create_modes_before_open { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-invalid-mode")?
  let path = fp"{dir}/never-created"
  for mode in [-1, 0o10000] {
    test.error_kind(fs.lock(path, mode:), "fs-lock", message: "mode is out of range")
    assert ! path.exists()?
  }
}

test test_fs_lock_identity_matches_open_directory { |ctx|
  let dir = test.temp_dir(ctx, name: "locked-dir")?
  let other = test.temp_dir(ctx, name: "other-dir")?
  let root = fs.open_root(dir)?
  let other_root = fs.open_root(other)?
  let lock = fs.lock(dir)?
  let held = fs.lock_identity(lock)?
  let same = root.stat(p".")?
  let different = other_root.stat(p".")?
  assert held.dev == same.dev and held.ino == same.ino
  assert held.dev != different.dev or held.ino != different.ino
  let alias = lock
  fs.unlock(lock)
  test.error_kind(fs.lock_identity(alias), "fs-lock", message: "lock handle is not active")
}

test test_fs_rewrite_locked_retains_held_file_and_refuses_other_kinds { |ctx|
  let dir = test.temp_dir(ctx, name: "locked-rewrite")?
  let file = fp"{dir}/lease"
  file.write_atomic("old data and a trailing suffix")
  let held = fs.lock(file)?
  let original = fs.lock_identity(held)?
  let moved = fp"{dir}/moved"
  file.rename(to: moved)
  file.write_atomic("replacement")
  fs.rewrite_locked(held, bytes.from_text("fence"))
  assert moved.read_text()? == "fence"
  assert file.read_text()? == "replacement"
  assert fs.lock_identity(held)? == original
  assert fs.lock(moved, nonblocking: true) is Err(is WouldBlock)
  let alias = held
  fs.unlock(held)
  test.error_kind(fs.rewrite_locked(alias, bytes.from_text("closed")), "fs-lock", message: "lock handle is not active")
  let shared = fs.lock(moved, shared: true)?
  test.error_kind(fs.rewrite_locked(shared, bytes.from_text("shared")), "fs-lock", message: "rewrite requires an exclusive regular-file lock")
  assert moved.read_text()? == "fence"
  assert file.read_text()? == "replacement"
  let directory = fs.lock(dir)?
  test.error_kind(fs.rewrite_locked(directory, bytes.from_text("directory")), "fs-lock", message: "rewrite requires an exclusive regular-file lock")
}

test test_fs_lock_nonblocking_distinguishes_contention_from_path_errors { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-contention")?
  let path = fp"{dir}/held"
  let held = fs.lock(path)?
  let busy = fs.lock(path, nonblocking: true)
  assert busy is Err(is WouldBlock)
  if let Err(error) = busy {
    assert error is HostIo
    assert error.errno != null
  }
  let missing = fs.lock(fp"{dir}/missing/lock", nonblocking: true)
  assert missing is Err(is NotFound)
  assert ! (missing is Err(is WouldBlock))
  fs.unlock(held)
  let again = fs.lock(path, nonblocking: true)?
  fs.unlock(again)
}

test test_fs_lock_wait_stops_at_a_within_deadline { |ctx|
  let path = fp"{test.temp_dir(ctx, name: "lock-deadline")?}/held"
  for case in [{held: false, wanted: false}, {held: false, wanted: true}, {held: true, wanted: false}] {
    let held = fs.lock(path, shared: case.held)?
    let started = time.now()
    var entered = false
    let result = within 50ms {
      with waited = fs.lock(path, shared: case.wanted)? { entered = true }
    }
    assert result is Err(is Timeout)
    assert ! entered
    assert time.now() - started < 10000
    fs.unlock(held)
    fs.unlock(fs.lock(path, nonblocking: true)?)
  }
}

test test_fs_lock_wait_is_granted_when_the_holder_lets_go { |ctx|
  let root = test.temp_dir(ctx, name: "lock-handover")?
  let path = fp"{root}/lock"
  let count = fp"{root}/count"
  count.write("0")
  let result = within 30s {
    [0, 1, 2, 3] |> par-map(jobs: 4) { |_|
      with held = fs.lock(path)? {
        let seen = count.read_text()?.parse_int()?
        time.sleep(20ms)
        count.write(f"{seen + 1}")
      }?
    }
  }
  assert result is Ok(_)
  assert count.read_text()? == "4"
}

test test_fs_lock_wait_leaves_no_descriptor_open { |ctx|
  let path = fp"{test.temp_dir(ctx, name: "lock-descriptors")?}/lock"
  let output = test.expect(
    ctx,
    """let path = Path(args[0])
let held = fs.lock(path)?
let before = fs.children(p"/dev/fd")? |> count()
for _ in range(5) {
  assert within 1ms { fs.lock(path)?.shared } is Err(is Timeout)
}
let after = fs.children(p"/dev/fd")? |> count()
print f"{after - before}"
fs.unlock(held)
""",
    status: 0,
    args: [path],
  )?
  assert output.stdout == "0\n"
}

test test_fs_lock_wait_stops_for_a_signal { |ctx|
  let path = fp"{test.temp_dir(ctx, name: "lock-signal")?}/lock"
  let script = """let path = Path(args[0])
let held = fs.lock(path)?
defer { print "cleanup" }
run sh -c "(sleep 0.1; kill -TERM $1) > /dev/null 2>&1 &" sh (process.current_pid()?)
let second = fs.lock(path)?
print "taken"
"""
  let unhooked = test.expect(ctx, script, status: 3, args: [path])?
  assert unhooked.stdout == "cleanup\n"
  let hooked = test.expect(ctx, "on TERM [] { print \"hook\" }\n" + script, status: 3, args: [path])?
  assert hooked.stdout == "hook\ncleanup\n"
}

test test_fs_lock_directory_contends_on_the_directory { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-directory")?
  let exclusive = fs.lock(dir)?
  assert exclusive.path == dir
  assert fs.lock(dir, shared: true, nonblocking: true) is Err(_)
  assert fs.lock(dir, nonblocking: true) is Err(_)
  fs.unlock(exclusive)
  let first = fs.lock(dir, shared: true, nonblocking: true)?
  let second = fs.lock(dir, shared: true, nonblocking: true)?
  assert fs.lock(dir, nonblocking: true) is Err(_)
  fs.unlock(second)
  fs.unlock(first)
  let again = fs.lock(dir, nonblocking: true)?
  fs.unlock(again)
  assert (fs.children(dir)? |> count()) == 0
}

test test_fs_lock_refuses_a_symlink_and_leaves_its_target_alone { |ctx|
  let dir = test.temp_dir(ctx, name: "lock-symlink")?
  let victim = fp"{dir}/victim"
  victim.write("keep")
  let before = fs.stat(victim)?
  fp"{dir}/existing".symlink(to: p"victim")
  fp"{dir}/dangling".symlink(to: p"missing")
  let eloop = if system.uname()?.sysname == "Linux" { 40 } else { 62 }
  refused_lock(fp"{dir}/existing", eloop)
  refused_lock(fp"{dir}/dangling", eloop)
  fp"{dir}/directory".mkdir()
  fp"{dir}/directory-link".symlink(to: p"directory")
  refused_lock(fp"{dir}/directory-link", eloop)
  refused_lock(fp"{dir}/directory-link/", eloop)
  let after = fs.stat(victim)?
  assert victim.read_text()? == "keep"
  assert after.mtime_ns == before.mtime_ns and after.ctime_ns == before.ctime_ns
  assert fs.stat(fp"{dir}/missing", follow_symlinks: false) is Err(_)

  let fresh = fs.lock(fp"{dir}/fresh")?
  assert fs.stat(fp"{dir}/fresh", follow_symlinks: false)?.kind == "file"
  fs.unlock(fresh)
  let again = fs.lock(victim)?
  fs.unlock(again)
  assert victim.read_text()? == "keep"
}

proc foreign_open_file(path: Path) [fs, error] -> Result[FsFile] {
  let files = [path, fp"{path}.other"] |> par-map(jobs: 2) { |open_path| fs.open_file(open_path, create: true)? }
  files[0]
}

test test_fs_file_positioned_io_resize_sync_and_inode_lifetime { |ctx|
  let dir = test.temp_dir(ctx, name: "file-io")?
  let path = fp"{dir}/data"
  let file = fs.open_file(path, create: true, exclusive: true)?
  assert file.size()? == 0
  file.write_at(0, "hello")
  assert file.read_at(0, 3)? == b"hel"
  assert file.read_at(3, 10)? == b"lo"
  assert file.read_at(5, 4)? == b""
  assert file.read_at(100, 4)? == b""
  assert file.read_at(0, 0)? == b""
  file.write_at(5, b" world")
  assert file.size()? == 11
  assert file.read_at(0, 100)? == b"hello world"
  file.resize(5)
  assert file.size()? == 5
  assert file.read_at(0, 100)? == b"hello"
  file.resize(8)
  assert file.size()? == 8
  assert file.read_at(5, 4)?.len() == 3
  let id = file.identity()?
  assert id.ino > 0
  assert id == file.identity()?
  file.sync(durability: .Barrier)
  file.sync(durability: .Full)
  file.sync()
  file.sync_data()
  let renamed = fp"{dir}/renamed"
  path.rename(to: renamed)
  assert ! path.exists()?
  file.write_at(0, b"HELLO")
  assert file.read_at(0, 5)? == b"HELLO"
  file.resize(13)
  file.write_at(13, "tail")
  assert file.read_at(13, 10)? == b"tail"
  assert file.size()? == 17
  file.sync(durability: .Full)
  assert file.identity()? == id
  renamed.unlink()
  assert ! renamed.exists()?
  file.write_at(0, b"still")
  assert file.read_at(0, 5)? == b"still"
  file.resize(2)
  assert file.read_at(0, 10)? == b"st"
  file.sync_data()
  assert file.identity()? == id
  let alias = file
  file.close()
  test.error_kind(alias.read_at(0, 1), "fs-file", message: "file handle is not active")
  test.error_kind(alias.write_at(0, "x"), "fs-file", message: "file handle is not active")
  test.error_kind(alias.size(), "fs-file", message: "file handle is not active")
  test.error_kind(alias.identity(), "fs-file", message: "file handle is not active")
  test.error_kind(alias.resize(1), "fs-file", message: "file handle is not active")
  test.error_kind(alias.sync(), "fs-file", message: "file handle is not active")
  test.error_kind(alias.sync_data(), "fs-file", message: "file handle is not active")
  test.error_kind(alias.close(), "fs-file", message: "file handle is not active")
}

test test_fs_file_create_modes_read_only_errors_and_scope_release { |ctx|
  let dir = test.temp_dir(ctx, name: "file-open")?
  let missing = fp"{dir}/missing"
  test.error_kind(fs.open_file(missing), "fs-file")
  let existing = fp"{dir}/existing"
  existing.write("keep")
  let first = fs.open_file(existing)?
  assert first.read_at(0, 10)? == b"keep"
  first.close()
  let created_existing = fs.open_file(existing, create: true)?
  assert created_existing.read_at(0, 10)? == b"keep"
  created_existing.close()
  let excluded = fs.open_file(existing, create: true, exclusive: true)
  test.error_kind(excluded, "fs-file")
  if let Err(failure) = fs.open_file(existing, create: true, exclusive: true) { assert failure.errno == 17 }
  test.error_kind(fs.open_file(fp"{dir}/bad", exclusive: true), "fs-file", message: "exclusive requires create")

  let ro = fs.open_file(existing, writable: false)?
  assert ro.read_at(0, 10)? == b"keep"
  let denied = ro.write_at(0, "no")
  test.error_kind(denied, "fs-file")
  if let Err(failure) = ro.write_at(0, "no") { assert failure.errno == 9 }
  test.error_kind(ro.resize(1), "fs-file")
  # A descriptor not open for writing is not a resize target: EINVAL on
  # both macOS and Linux.
  if let Err(failure) = ro.resize(1) { assert failure.errno == 22 }
  fs.set_range(ro, 0, 4, .Shared)
  test.error_kind(fs.set_range(ro, 0, 4, .Exclusive), "fs-file")
  ro.close()

  test.error_kind(fs.open_file(dir), "fs-file", message: "open_file requires a regular file")
  fp"{dir}/link".symlink(to: p"existing")
  let eloop = if system.uname()?.sysname == "Linux" { 40 } else { 62 }
  let linked = fs.open_file(fp"{dir}/link")
  test.error_kind(linked, "fs-file", message: "file path is a symlink")
  if let Err(failure) = linked { assert failure.errno == eloop }

  let held_path = fp"{dir}/held"
  let other = fs.open_file(held_path, create: true)?
  var closed = null
  with held = fs.open_file(held_path)? {
    held.write_at(0, "scoped")
    fs.set_range(held, 0, 0, .Exclusive)
    assert fs.range_blocked(other, 0, 1, .Shared)?
    closed = held
  }?
  fs.set_range(other, 0, 1, .Exclusive)
  fs.set_range(other, 0, 1, .Unlocked)
  if let released = closed {
    test.error_kind(released.read_at(0, 1), "fs-file", message: "file handle is not active")
  } else {
    fail "scope did not keep the closed handle alias"
  }
  other.close()
}

test test_fs_file_foreign_evaluator_rejects_handle { |ctx|
  let dir = test.temp_dir(ctx, name: "file-foreign")?
  let foreign = foreign_open_file(fp"{dir}/foreign")?
  test.error_kind(foreign.read_at(0, 1), "fs-file", message: "file handle is not active")
  test.error_kind(foreign.size(), "fs-file", message: "file handle is not active")
  test.error_kind(foreign.close(), "fs-file", message: "file handle is not active")
}

test test_fs_file_range_locks_release_and_killed_holder { |ctx|
  let dir = test.temp_dir(ctx, name: "file-ranges")?
  let path = fp"{dir}/data"
  path.write("0123456789abcdefghijklmnopqrstuvwxyz")
  let a = fs.open_file(path)?
  let b = fs.open_file(path)?

  fs.set_range(a, 0, 10, .Shared)
  fs.set_range(b, 0, 10, .Shared)
  assert fs.range_blocked(b, 0, 10, .Shared)? == false
  assert fs.range_blocked(b, 0, 10, .Exclusive)?
  assert fs.range_blocked(b, 0, 10, .Unlocked)? == false
  assert fs.set_range(b, 0, 10, .Exclusive) is Err(is WouldBlock)

  fs.set_range(a, 20, 10, .Exclusive)
  assert fs.range_blocked(b, 20, 10, .Shared)?
  assert fs.range_blocked(b, 20, 10, .Exclusive)?
  assert fs.range_blocked(b, 30, 10, .Shared)? == false
  fs.set_range(b, 30, 10, .Shared)
  let _ = path.read_text()?
  let unrelated = fs.open_file(path)?
  let _ = unrelated.read_at(0, 1)?
  unrelated.close()
  assert fs.range_blocked(b, 20, 10, .Shared)?

  fs.set_range(b, 0, 10, .Unlocked)
  fs.set_range(b, 30, 10, .Unlocked)
  fs.set_range(a, 0, 30, .Exclusive)
  assert fs.range_blocked(b, 5, 1, .Shared)?
  assert fs.set_range(b, 5, 1, .Shared) is Err(is WouldBlock)
  fs.set_range(a, 0, 30, .Shared)
  assert fs.range_blocked(b, 5, 1, .Shared)? == false
  assert fs.set_range(b, 5, 1, .Exclusive) is Err(is WouldBlock)

  fs.set_range(a, 25, 0, .Exclusive)
  assert fs.range_blocked(b, 25, 1, .Shared)?
  assert fs.range_blocked(b, 100, 1, .Shared)?
  assert fs.set_range(b, 30, 0, .Exclusive) is Err(is WouldBlock)
  fs.set_range(a, 25, 0, .Unlocked)
  assert fs.range_blocked(b, 25, 1, .Shared)? == false
  fs.set_range(b, 50, 5, .Unlocked)

  let readonly = fs.open_file(path, writable: false)?
  fs.set_range(readonly, 45, 5, .Shared)
  test.error_kind(fs.set_range(readonly, 45, 5, .Exclusive), "fs-file")
  readonly.close()

  fs.set_range(a, 0, 0, .Unlocked)
  let c = fs.open_file(path)?
  fs.set_range(c, 0, 0, .Exclusive)
  c.close()
  fs.set_range(b, 0, 0, .Exclusive)
  fs.set_range(b, 0, 0, .Unlocked)

  let a_alias = a
  let b_alias = b
  a.close()
  b.close()
  test.error_kind(fs.set_range(a_alias, 0, 1, .Shared), "fs-file", message: "file handle is not active")
  test.error_kind(fs.range_blocked(b_alias, 0, 1, .Shared), "fs-file", message: "file handle is not active")

  let other = fs.open_file(path)?
  let ready = fp"{dir}/ready"
  let script = fp"{dir}/holder.xsh"
  script.write("""
let path = Path(args[0])
let ready = Path(args[1])
let file = fs.open_file(path)?
fs.set_range(file, 0, 0, .Exclusive)?
ready.write("ready")
time.sleep(30s)
""")
  let stderr = fp"{dir}/stderr"
  let holder = spawn process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, script, path, ready],
    dir,
    {},
    b"",
    fp"{dir}/stdout",
    stderr,
  )?
  defer {
    if let Ok(_) = process.kill(holder.pid, signal: "0") {
      holder.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  let started = time.now()
  while ! ready.exists() {
    if time.now() - started > 10000 {
      test.fail(f"range lock holder did not start: {stderr.read_text()?}")
    }
    time.sleep(10ms)
  }
  assert fs.range_blocked(other, 0, 1, .Shared)?
  assert fs.set_range(other, 0, 1, .Exclusive) is Err(is WouldBlock)
  process.kill(holder.pid, signal: "KILL")
  let finished = process.wait_timeout([holder], 5s)?
  guard let done = finished else { fail "range lock holder did not exit" }
  assert done.status.signaled()
  fs.set_range(other, 0, 1, .Exclusive)
  assert ! fs.range_blocked(other, 0, 1, .Shared)?
  other.close()
}

proc foreign_open_map(path: Path) [fs, error] -> Result[SharedMap] {
  let maps = [path, fp"{path}.other"] |> par-map(jobs: 2) { |map_path|
    let file = fs.open_file(map_path, create: true)?
    file.write_at(0, "0123456789abcdef")
    fs.map_shared(file, 16)?
  }
  maps[0]
}

test test_fs_shared_map_byte_and_atomic_operations { |ctx|
  let dir = test.temp_dir(ctx, name: "shared-map-io")?
  let path = fp"{dir}/data"
  let file = fs.open_file(path, create: true)?
  file.write_at(0, "0123456789abcdef")
  let map = fs.map_shared(file, 16)?
  assert map.length()? == 16
  assert map.read_at(0, 4)? == b"0123"
  assert map.read_at(12, 4)? == b"cdef"
  assert map.read_at(14, 2)? == b"ef"
  assert map.read_at(16, 0)? == b""
  map.write_at(4, b"WXYZ")
  assert map.read_at(0, 8)? == b"0123WXYZ"
  assert map.read_at(0, 16)? == b"0123WXYZ89abcdef"
  assert file.read_at(0, 16)? == b"0123WXYZ89abcdef"
  test.error_kind(map.read_at(12, 5), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(map.read_at(20, 0), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(map.write_at(12, b"12345"), "fs-map", message: "range exceeds the mapped length")

  map.store_u32(0, 287454020, .Relaxed)
  assert map.load_u32(0, .Relaxed)? == 287454020
  map.store_u32(0, 1432778632, .Release)
  assert map.load_u32(0, .Acquire)? == 1432778632
  map.store_u32(12, 7, .SeqCst)
  assert map.load_u32(12, .SeqCst)? == 7
  assert map.read_at(12, 4)? == bytes.from_ints([7, 0, 0, 0])?
  test.error_kind(map.fence(.Relaxed), "fs-map", message: "fence requires Acquire, Release, AcqRel or SeqCst memory order")
  map.fence(.Acquire)
  map.fence(.Release)
  map.fence(.AcqRel)
  map.fence(.SeqCst)
  test.error_kind(map.load_u32(0, .Release), "fs-map")
  test.error_kind(map.load_u32(0, .AcqRel), "fs-map")
  test.error_kind(map.store_u32(0, 1, .Acquire), "fs-map")
  test.error_kind(map.store_u32(0, 1, .AcqRel), "fs-map")
  test.error_kind(map.load_u32(2, .SeqCst), "fs-map", message: "load_u32 offset must be aligned to 4 bytes")
  test.error_kind(map.store_u32(2, 1, .SeqCst), "fs-map", message: "store_u32 offset must be aligned to 4 bytes")
  test.error_kind(map.load_u32(16, .SeqCst), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(map.store_u32(16, 1, .SeqCst), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(map.store_u32(0, 4294967296, .SeqCst), "fs-map", message: "store_u32 value must fit in 32 bits")

  let alias = map
  map.close()
  test.error_kind(alias.length(), "fs-map", message: "shared map is not active")
  test.error_kind(alias.read_at(0, 1), "fs-map", message: "shared map is not active")
  test.error_kind(alias.write_at(0, b"x"), "fs-map", message: "shared map is not active")
  test.error_kind(alias.load_u16(0, .SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.store_u16(0, 1, .SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.load_u32(0, .SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.store_u32(0, 1, .SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.fence(.SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.close(), "fs-map", message: "shared map is not active")
  file.close()
}

test test_fs_shared_map_u16_atomic_operations { |ctx|
  let dir = test.temp_dir(ctx, name: "shared-map-u16")?
  let path = fp"{dir}/data"
  let file = fs.open_file(path, create: true)?
  file.write_at(0, "0123456789abcdef")
  let first = fs.map_shared(file, 16)?
  let second_file = fs.open_file(path)?
  let second = fs.map_shared(second_file, 16)?
  assert first.read_at(0, 2)? == b"01"
  first.store_u16(0, 4660, .Relaxed)
  assert second.load_u16(0, .Relaxed)? == 4660
  assert second.read_at(0, 2)? == bytes.from_ints([52, 18])?
  second.store_u16(2, 65535, .Release)
  assert first.load_u16(2, .Acquire)? == 65535
  assert first.read_at(2, 2)? == bytes.from_ints([255, 255])?
  first.store_u16(14, 7, .SeqCst)
  assert second.load_u16(14, .SeqCst)? == 7
  assert second.read_at(14, 2)? == bytes.from_ints([7, 0])?
  let before = first.read_at(0, 16)?
  test.error_kind(first.load_u16(1, .SeqCst), "fs-map", message: "load_u16 offset must be aligned to 2 bytes")
  test.error_kind(first.store_u16(1, 9, .SeqCst), "fs-map", message: "store_u16 offset must be aligned to 2 bytes")
  test.error_kind(first.store_u16(0, 65536, .SeqCst), "fs-map", message: "store_u16 value must fit in 16 bits")
  assert first.read_at(0, 16)? == before
  test.error_kind(first.load_u16(16, .SeqCst), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(first.store_u16(16, 1, .SeqCst), "fs-map", message: "range exceeds the mapped length")
  test.error_kind(first.load_u16(0, .Release), "fs-map")
  test.error_kind(first.load_u16(0, .AcqRel), "fs-map")
  test.error_kind(first.store_u16(0, 1, .Acquire), "fs-map")
  test.error_kind(first.store_u16(0, 1, .AcqRel), "fs-map")
  assert first.read_at(0, 16)? == before
  first.store_u32(4, 287454020, .Release)
  assert second.load_u32(4, .Acquire)? == 287454020
  second.store_u32(8, 1432778632, .SeqCst)
  assert first.load_u32(8, .SeqCst)? == 1432778632
  test.error_kind(first.load_u32(2, .SeqCst), "fs-map", message: "load_u32 offset must be aligned to 4 bytes")
  test.error_kind(first.store_u32(2, 1, .SeqCst), "fs-map", message: "store_u32 offset must be aligned to 4 bytes")
  test.error_kind(first.load_u32(12, .Release), "fs-map")
  test.error_kind(first.store_u32(12, 1, .Acquire), "fs-map")
  let alias = first
  first.close()
  test.error_kind(alias.load_u16(0, .SeqCst), "fs-map", message: "shared map is not active")
  test.error_kind(alias.store_u16(0, 1, .SeqCst), "fs-map", message: "shared map is not active")
  second.close()
  second_file.close()
  file.close()
}

test test_fs_shared_map_rejects_bad_mappings_and_guards_truncation { |ctx|
  let dir = test.temp_dir(ctx, name: "shared-map-open")?
  let path = fp"{dir}/data"
  path.write("0123456789abcdef")
  let empty = fp"{dir}/empty"
  empty.write("")
  let file = fs.open_file(path)?
  test.error_kind(fs.map_shared(file, 0), "fs-map", message: "mapping length must be greater than zero")
  test.error_kind(fs.map_shared(file, 17), "fs-map", message: "mapping length exceeds the current file size")
  let ro = fs.open_file(path, writable: false)?
  test.error_kind(fs.map_shared(ro, 4), "fs-map", message: "mapping requires a writable file handle")
  ro.close()
  let blank = fs.open_file(empty)?
  test.error_kind(fs.map_shared(blank, 4), "fs-map", message: "mapping length exceeds the current file size")
  blank.close()

  let map = fs.map_shared(file, 16)?
  test.error_kind(file.resize(8), "fs-map", message: "cannot truncate a file below a live shared mapping of it")
  test.error_kind(path.truncate(8), "fs-map", message: "cannot truncate a file below a live shared mapping of it")
  test.error_kind(path.write("short"), "fs-map", message: "cannot truncate a file below a live shared mapping of it")
  let source = fp"{dir}/source"
  source.write("x")
  test.error_kind(fs.copy_file(source, path, overwrite: true), "fs-map", message: "cannot truncate a file below a live shared mapping of it")
  assert path.read_text()? == "0123456789abcdef"
  file.resize(16)
  assert map.length()? == 16
  file.resize(32)
  assert map.read_at(0, 4)? == b"0123"
  map.close()
  file.resize(8)
  assert file.size()? == 8
  assert path.read_text()? == "01234567"
  file.close()
}

test test_fs_shared_map_scope_release_and_foreign_evaluator { |ctx|
  let dir = test.temp_dir(ctx, name: "shared-map-scope")?
  let path = fp"{dir}/data"
  path.write("0123456789abcdef")
  let file = fs.open_file(path)?
  var closed = null
  with held = fs.map_shared(file, 16)? {
    held.store_u32(0, 9, .Release)
    closed = held
  }?
  if let released = closed {
    test.error_kind(released.read_at(0, 1), "fs-map", message: "shared map is not active")
  } else {
    fail "scope did not keep the closed mapping alias"
  }
  file.resize(8)
  assert file.size()? == 8
  file.close()

  let foreign = foreign_open_map(fp"{dir}/foreign")?
  test.error_kind(foreign.length(), "fs-map", message: "shared map is not active")
  test.error_kind(foreign.read_at(0, 1), "fs-map", message: "shared map is not active")
  test.error_kind(foreign.write_at(0, b"x"), "fs-map", message: "shared map is not active")
  test.error_kind(foreign.close(), "fs-map", message: "shared map is not active")
}
