test fs_root_methods_keep_child_independent_after_parent_close { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-methods")?)?
  root.mkdir(p"child")
  let child = root.open_root(p"child")?
    let erased: Any = root
  let validated = erased.require(FsRoot)?
  validated.close()
  child.write(p"data", "payload")
  assert child.read_text(p"data")? == "payload"
  assert child.read_bytes(p"data")? == b"payload"
  assert root.exists(p"child") is Err(_)
}

test fs_tempdir_in_creates_a_private_child_and_removes_it_on_close { |ctx|
  let parent = test.temp_dir(ctx, name: "fs-tempdir-in-parent")?
  let root = fs.tempdir_in(parent)?
  let root_path = root.host_path()?

  assert fs.stat(root_path)?.mode.bit_and(0o777) == 0o700
  root.write(p"chunk", "data")
  root.chmod(p"chunk", 0o600)
  assert fs.stat(fp"{root_path}/chunk")?.mode.bit_and(0o777) == 0o600
  assert (fs.children(parent)? |> count()) == 1

  root.close()
  assert (fs.children(parent)? |> count()) == 0
}

test fs_root_methods_preserve_bounded_observations_and_raw_names {
  let root = fs.tempdir()?
  let raw = (b"raw-name" as Path).require(RelPath)?
  root.write(raw, b"abc\0def")
  root.write_atomic(p"text", "atomic")
  root.write_atomic(p"binary", b"bytes")
  assert root.read_bytes(raw)? == b"abc\0def"
  let native_name = (b"raw-\xff" as Path).require(RelPath)?
  let native_observation = root.read_result(native_name)?
  assert native_observation.state in ["absent", "read_failure"]
  assert root.read_text(p"text")? == "atomic"
  let observed = root.read_result(raw, max_bytes: 3)?
  assert observed.state == "observed"
  assert observed.data == b"abc"
  assert observed.truncated
  let children = root.children(p".", max_entries: 1)?
  assert children.state == "truncated"
  assert children.children.len() == 1
  let all: List[RelPath] = root.children(p".")?.children
  assert raw in all
  assert root.filesystem_stats(p".")?.state == "observed"
  test.error_kind(root.read_result(raw, max_bytes: -1), "fs-root-read-result")
  test.error_kind(root.children(p".", max_entries: -1), "fs-root-children")
  assert root.read_result(p"missing")?.state == "absent"
}

test fs_root_methods_keep_mutation_defaults_and_symlink_confinement { |ctx|
  let root = fs.tempdir()?
  root.mkdir(p"nested/child", parents: true)
  root.mkdir(p"restricted", mode: 0o700)
  assert root.metadata(p"restricted")?.mode % 512 == 0o700
  root.write(p"nested/data", "data")
  root.chmod(p"nested/data", 0o600)
  assert root.metadata(p"nested/data")?.mode % 512 == 0o600
  root.symlink(target: p"data", path: p"nested/link")
  assert root.readlink(p"nested/link")? == p"data"
  assert root.readlink_result(p"nested/link")?.state == "observed"
  assert root.read_text(p"nested/link")? == "data"
  assert root.readlink_result(p"missing")?.state == "absent"
  let outside = test.temp_path(ctx, name: "root-outside")
  root.symlink(target: outside, path: p"escape")
  test.error_kind(root.read_text(p"escape"), "fs-root-read")
  root.remove(p"nested/link")
  assert ! root.exists(p"nested/link")?
  root.remove(p"nested/child", dir: true)
  assert root.host_path() is Ok(_)
}

test fs_root_methods_named_arguments_evaluate_in_source_order { |ctx|
  let output = test.expect(
    ctx,
    r"""
let root = fs.tempdir()?
defer root.close()?
proc next_path() [] -> RelPath {
  print "path"
  p"data"
}
proc data() [] -> Str {
  print "data"
  "payload"
}
root.write(data: data(), path: next_path())?
print (root.read_text(p"data")?)
""",
    status: 0,
  )?
  assert output.stdout == """data
path
payload
"""
}

test fs_root_methods_reject_structural_forgery_aliases_and_missing_effect { |ctx|
  for source in [
    """let forged: FsRoot = {id: 1}
""",
    """let forged: Any = {id: 1}
let _ = forged.require(FsRoot)?
""",
    """let root = fs.tempdir()?
fs.close_root(root)?
""",
    """proc read(root: FsRoot) [] -> Result[Bytes] { root.read_bytes(p"data") }
""",
  ] {
    let output = test.run_script(ctx, source)?
    assert output.status != 0
  }
}

test fs_root_methods_reject_paths_independently { |ctx|
  let path_parameter_cases = [
    r"""proc read(root: FsRoot, file: Path) [fs, error] -> Result[Bytes] {
  root.read_bytes(file)
}
""",
    r"""proc install(source_root: FsRoot, source: Path, dest_root: FsRoot, destination: RelPath) [fs, error] {
  fs.root_install_file(source_root, source, dest_root, destination, 0o600)
}
""",
    r"""proc install(source_root: FsRoot, source: RelPath, dest_root: FsRoot, destination: Path) [fs, error] {
  fs.root_install_file(source_root, source, dest_root, destination, 0o600)
}
""",
  ]
  for index, source in path_parameter_cases {
    let rejected = test.expect(ctx, source, status: 2, stderr: ["[check.type-mismatch]"])?
    assert rejected.stderr.split("[check.type-mismatch]").len() - 1 == 1, f"path parameter case {index}"
  }

  let invalid_literal_cases = [
    r"""proc read(root: FsRoot) [fs, error] -> Result[Str] {
  root.read_text(p"/tmp")
}
""",
    r"""proc read(root: FsRoot) [fs, error] -> Result[Str] {
  root.read_text(p"../secret.txt")
}
""",
    r"""proc exists(root: FsRoot) [fs, error] -> Result[Bool] {
  root.exists(p"../escape")
}
""",
    r"""proc readlink(root: FsRoot) [fs, error] {
  root.readlink_result(p"../escape")
}
""",
    r"""proc readlink(root: FsRoot) [fs, error] {
  root.readlink_result(p"nested/../../escape")
}
""",
    r"""proc stat(root: FsRoot) [fs, error] {
  root.stat(p"../outside")
}
""",
    r"""proc symlink(root: FsRoot, target: Path) [fs, error] {
  root.symlink(target: target, path: p"../escape")
}
""",
  ]
  for index, source in invalid_literal_cases {
    let rejected = test.expect(ctx, source, status: 2, stderr: ["[check.validated-literal]"])?
    assert rejected.stderr.split("[check.validated-literal]").len() - 1 == 1, f"literal case {index}"
  }

  let symlink_target = test.expect(
    ctx,
    r"""proc symlink(root: FsRoot, target: Path, link: RelPath) [fs, error] {
  root.symlink(target: target, path: link)
}
""",
    status: 0,
  )?
  assert symlink_target.stdout == ""
}

test fs_root_methods_accept_validated_paths {
  let source_root = fs.tempdir()?
  let dest_root = fs.tempdir()?
  let source: RelPath = "source"
  let dest: RelPath = "dest"
  source_root.write(source, "payload")
  fs.root_install_file(source_root, source, dest_root, dest, 0o600)
  assert dest_root.read_text(dest)? == "payload"
}

test fs_root_removed_spellings_remain_usable_as_user_module_functions { |ctx|
  let root = test.temp_dir(ctx, name: "root-user-module")?
  fp"{root}/helper.xsh".write_atomic("""
##! Caller-owned functions.
## Returns its argument unchanged.
export pure root_path(value: Str) -> Str { value }
## Returns its argument unchanged.
export pure close_root(value: Str) -> Str { value }
""")
  let output = test.expect(
    ctx,
    """
use helper
print helper.root_path("path")
print helper.close_root("closed")
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == """path
closed
"""
}

test fs_root_methods_optional_receiver_keeps_arguments_lazy {
  let absent: FsRoot? = null
  let missing = absent?.read_bytes(optional_root_path())
  assert missing == null
  let present: FsRoot? = fs.tempdir()?
  defer present.require(FsRoot)?.close()
  assert present?.children(p".") != null
}

proc optional_root_path() [error] -> RelPath {
  error.fail("must stay lazy")
  p"data"
}

test fs_root_methods_trace_retains_native_host_operation_identity { |ctx|
  let output = test.run_xsht_trace(
    ctx,
    """
let root = fs.tempdir()?
defer root.close()?
root.write(p"data", "trace")?
print (root.read_text(p"data")?)
""",
    ["--raw", "--trace-format", "jsonl"],
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """trace
"""
  assert "method.FsRoot.write" in output.stderr
  assert "FsRoot.read_text" in output.stderr
}

test fs_root_mkdir_with_parents_accepts_an_existing_directory_only { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-mkdir-parents")?)?
  root.mkdir(p"x")
  assert root.mkdir(p"x") is Err(_)
  root.mkdir(p"x", parents: true)
  root.mkdir(p"x/y/z", parents: true)
  root.mkdir(p"x/y/z", parents: true)
  root.write(p"file", "data")
  assert root.mkdir(p"file", parents: true) is Err(_)
  assert root.mkdir(p"file/sub", parents: true) is Err(_)
  root.symlink(target: test.temp_path(ctx, name: "root-mkdir-outside"), path: p"escape")
  assert root.mkdir(p"escape", parents: true) is Err(_)
}

proc permission_mode(entry: Path) [fs, error] -> Result[Int, Error] {
  Ok(fs.stat(entry)?.mode.bit_and(0o7777))
}

test fs_root_mkdir_keeps_an_inherited_set_group_id_bit_unless_given_a_mode { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("only Linux gives a new directory its parent's set-group-ID bit")
    return
  }
  let shared = test.temp_dir(ctx, name: "root-mkdir-setgid")?
  shared.chmod(0o2755)
  guard permission_mode(shared)? == 0o2755 else {
    test.skip("the host refused the set-group-ID bit on the fixture")
    return
  }
  let root = fs.open_root(shared)?
  root.mkdir(p"plain")
  root.mkdir(p"nested/leaf", parents: true)
  root.symlink(target: p"target", path: p"linked/link", parents: true)
  root.mkdir(p"exact", mode: 0o750)
  let umask = fs.umask()?
  for name in ["plain", "nested", "nested/leaf", "linked"] {
    assert permission_mode(fp"{shared}/{name}")? == 0o2777.clear_bits(umask), name
  }
  assert permission_mode(fp"{shared}/exact")? == 0o750
}

test fs_root_install_file_sha256_returns_the_digest_of_the_installed_bytes { |ctx|
  let source = fs.open_root(test.temp_dir(ctx, name: "root-install-source")?)?
  let dest = fs.open_root(test.temp_dir(ctx, name: "root-install-dest")?)?
  source.write(p"payload", "abc")
  let digest = fs.root_install_file_sha256(source, p"payload", dest, p"out/payload", 0o640)?
  assert digest.hex() == hash.sha256(b"abc").hex()
  assert dest.read_text(p"out/payload")? == "abc"
  assert dest.metadata(p"out/payload")?.mode % 512 == 0o640
  assert fs.root_install_file_sha256(source, p"payload", dest, p"out/payload", 0o640) is Err(_)
  source.write(p"payload", "abcd")
  let replaced = fs.root_install_file_sha256(source, p"payload", dest, p"out/payload", 0o640, overwrite: true)?
  assert replaced.hex() == hash.sha256(b"abcd").hex()
  assert fs.root_install_file_sha256(source, p"missing", dest, p"out/missing", 0o640) is Err(_)
}

test fs_root_tempdir_is_private_owned_and_removed_after_the_parent_moves { |ctx|
  let base = fs.open_root(test.temp_dir(ctx, name: "root-tempdir")?)?
  base.mkdir(p"publication")
  let publication = base.open_root(p"publication")?
  let work = publication.tempdir(prefix: "work-")?
  let plain = publication.tempdir()?
  assert (publication.children(p".")?.children |> count()) == 2
  assert publication.children(p".")?.children |> all { |entry| entry.name().starts_with("work-") or entry.name().starts_with(".tmp-") }
  work.write(p"chunk", "data")
  work.mkdir(p"nested/deep", parents: true)
  base.rename(from: p"publication", to: p"moved")
  work.close()
  plain.close()
  assert (base.children(p"moved")?.children |> count()) == 0
  test.error_kind(publication.tempdir(prefix: "a/b"), "fs-root-tempdir")
}

test fs_root_syncfs_flushes_the_containing_filesystem { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("syncfs is Linux only"); return }
  let root = fs.open_root(test.temp_dir(ctx, name: "root-syncfs")?)?
  root.write(p"file", "data")
  if let Err(failure) = root.syncfs() {
    if failure.errno == 95 { test.skip("syncfs is Linux only"); return }
    test.fail(failure.message)
  }
}

test fs_root_rename_refuses_to_clobber_unless_asked { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-rename")?)?
  root.mkdir(p"sub")
  root.write(p"sub/new", "new")
  root.write(p"kept", "kept")
  assert root.rename(from: p"sub/new", to: p"kept") is Err(_)
  assert root.read_text(p"kept")? == "kept"
  assert root.read_text(p"sub/new")? == "new"
  root.rename(from: p"sub/new", to: p"kept", replace: true)
  assert root.read_text(p"kept")? == "new"
  assert root.exists(p"sub/new")? == false
}

test fs_root_fsync_flushes_files_and_directories_but_not_links { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-fsync")?)?
  root.mkdir(p"sub")
  root.write(p"sub/file", "data")
  root.symlink(target: p"sub/file", path: p"link")
  root.fsync(p"sub/file")
  root.fsync(p"sub")
  root.fsync(p".")
  assert root.fsync(p"link") is Err(_)
  assert root.fsync(p"missing") is Err(_)
}

test fs_root_read_regular_reports_the_opened_regular_file { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-read-regular")?)?
  root.write(p"data", "payload")
  root.chmod(p"data", 0o640)
  fs.link(fp"{root.host_path()?}/data", fp"{root.host_path()?}/alias")
  let opened = root.read_regular(p"data", max_bytes: 64)?
  let stat = root.stat(p"data")?
  assert opened.data == b"payload"
  assert opened.kind == "file"
  assert opened.size == 7
  assert opened.mode.bit_and(0o777) == 0o640
  assert opened.nlink == 2
  assert opened.mode == stat.mode
  assert opened.uid == stat.uid
  assert opened.gid == stat.gid
  assert [opened.dev, opened.ino] == [stat.dev, stat.ino]
  assert root.read_regular(p"data")?.data == b"payload"
}

test fs_root_read_regular_refuses_symlinks_in_every_component { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-read-regular-links")?)?
  root.write(p"real", "data")
  root.mkdir(p"dir")
  root.write(p"dir/file", "data")
  root.symlink(target: p"real", path: p"final")
  root.symlink(target: p"dir", path: p"link")
  assert root.read_text(p"final")? == "data"
  assert root.read_text(p"link/file")? == "data"
  let final_refused = root.read_regular(p"final")
  test.error_kind(final_refused, "fs-root-read-regular")
  if let Err(failure) = final_refused { assert failure.errno == 40 or failure.errno == 62 }
  let parent_refused = root.read_regular(p"link/file")
  test.error_kind(parent_refused, "fs-root-read-regular")
  if let Err(failure) = parent_refused { assert failure.errno == 40 or failure.errno == 62 }
}

test fs_root_read_regular_refuses_non_regular_entries_without_blocking { |ctx|
  test.timeout(ctx, 10s)
  let root = fs.open_root(test.temp_dir(ctx, name: "root-read-regular-fifo")?)?
  fs.mkfifo(fp"{root.host_path()?}/fifo", 0o600)
  root.mkdir(p"dir")
  root.symlink(target: p"fifo", path: p"fifo-link")
  test.error_kind(root.read_regular(p"fifo"), "not-regular-file")
  test.error_kind(root.read_regular(p"dir"), "not-regular-file")
  test.error_kind(root.read_regular(p"fifo-link"), "fs-root-read-regular")
  assert root.stat(p"fifo")?.kind == "fifo"
}

test fs_root_read_regular_refuses_an_oversized_file { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-read-regular-size")?)?
  root.write(p"big", "12345")
  root.write(p"empty", "")
  test.error_kind(root.read_regular(p"big", max_bytes: 4), "oversize")
  test.error_kind(root.read_regular(p"big", max_bytes: 0), "oversize")
  assert root.read_regular(p"big", max_bytes: 5)?.data == b"12345"
  let empty = root.read_regular(p"empty", max_bytes: 0)?
  assert empty.data == b"" and empty.size == 0
  test.error_kind(root.read_regular(p"big", max_bytes: -1), "fs-root-read-regular")
  test.error_kind(root.read_regular(p"big", max_bytes: 16777217), "fs-root-read-regular")
}

test fs_root_read_regular_reports_the_replaced_opened_object { |ctx|
  let root = fs.open_root(test.temp_dir(ctx, name: "root-read-regular-replace")?)?
  root.write(p"control", "first")
  root.write(p"next", "second!")
  let original = root.stat(p"control")?
  let replacement = root.stat(p"next")?
  let first = root.read_regular(p"control")?
  root.rename(from: p"next", to: p"control", replace: true)
  let second = root.read_regular(p"control")?
  assert first.data == b"first" and first.size == 5
  assert [first.dev, first.ino] == [original.dev, original.ino]
  assert second.data == b"second!" and second.size == 7
  assert [second.dev, second.ino] == [replacement.dev, replacement.ino]
  assert first.ino != second.ino
}

test fs_root_extract_stays_beneath_the_retained_root { |ctx|
  let base = test.temp_dir(ctx, name: "root-extract")?
  let src = fp"{base}/src"
  fp"{src}/dir".mkdir()
  fp"{src}/dir/a.txt".write("alpha")
  let tarball = fp"{base}/pkg.tar"
  archive.create(tarball, src, [p"."], .Tar)
  fp"{base}/root".mkdir()
  fp"{base}/outside".mkdir()
  fp"{base}/outside/sentinel".write("sentinel")
  let root = fs.open_root(fp"{base}/root")?
  root.extract(tarball, p"gen/1", .Tar)
  assert root.read_text(p"gen/1/dir/a.txt")? == "alpha"
  assert root.extract(tarball, p"gen/1", .Tar) is Err(.Collision {..})
  assert root.extract(tarball, p"gen/1/dir/a.txt", .Tar) is Err(_)
  assert fp"{base}/outside/sentinel".read_text()? == "sentinel"
}

test fs_root_mkdir_without_a_mode_applies_the_umask_like_path_mkdir { |ctx|
  for entry in [{mask: 0o022, text: "022"}, {mask: 0o077, text: "077"}] {
    let mask = entry.mask
    let base = test.temp_dir(ctx, name: f"root-mkdir-umask-{entry.text}")?
    let script = fp"{base}/main.xsh"
    let body = r"""let mask = MASK
assert fs.umask()? == mask
let wide = 0o777.clear_bits(mask)
fp"BASE/tree".mkdir()
let root = fs.open_root(fp"BASE/tree")?
fp"BASE/tree/by-path".mkdir()
fp"BASE/tree/by-path-parents/a/b".mkdir(parents: true)
assert fp"BASE/tree/by-path".metadata()?.mode % 4096 == wide
root.mkdir(p"plain")
root.mkdir(p"chain/a/b", parents: true)
root.mkdir(p"exact", mode: 0o750)
root.mkdir(p"open", mode: 0o777)
root.mkdir(p"exact-chain/a/b", mode: 0o750, parents: true)
root.symlink(target: p"plain", path: p"links/a/link", parents: true)
root.write(p"payload", "x")
fs.root_install_file(root, p"payload", root, p"installed/a/payload", 0o640, parents: true)
assert root.metadata(p"plain")?.mode % 4096 == wide
assert root.metadata(p"chain")?.mode % 4096 == wide
assert root.metadata(p"chain/a")?.mode % 4096 == wide
assert root.metadata(p"chain/a/b")?.mode % 4096 == wide
assert root.metadata(p"exact")?.mode % 4096 == 0o750
assert root.metadata(p"open")?.mode % 4096 == 0o777
assert root.metadata(p"exact-chain/a")?.mode % 4096 == 0o750
assert root.metadata(p"exact-chain/a/b")?.mode % 4096 == 0o750
assert root.metadata(p"links")?.mode % 4096 == wide
assert root.metadata(p"links/a")?.mode % 4096 == wide
assert root.metadata(p"installed")?.mode % 4096 == wide
assert root.metadata(p"installed/a")?.mode % 4096 == wide
assert root.metadata(p"installed/a/payload")?.mode % 4096 == 0o640
assert fp"BASE/tree/by-path-parents/a".metadata()?.mode % 4096 == wide
assert fp"BASE/tree/by-path-parents/a/b".metadata()?.mode % 4096 == wide
"""
    script.write(body.replace("MASK", with: f"{mask}").replace("BASE", with: f"{base}"))
    let xsh = ctx.xsh_bin
    let command = process.command_argv(
      p"/bin/sh",
      [r"sh", r"-c", r"umask $1; exec $2 $3", r"sh", entry.text, f"{xsh}", f"{script}"],
      cwd: base,
      stdout: fp"{base}/stdout.txt",
      stderr: fp"{base}/stderr.txt",
    )
    let status = process.run(command)?
    assert status.shell_code()? == 0, fp"{base}/stderr.txt".read_text()?
  }
}

test fs_root_exists_does_not_open_a_fifo_for_reading { |ctx|
  test.timeout(ctx, 10s)
  let root = fs.open_root(test.temp_dir(ctx, name: "root-exists-fifo")?)?
  fs.mkfifo(fp"{root.host_path()?}/fifo", 0o600)
  root.symlink(target: p"fifo", path: p"link")
  assert root.exists(p"fifo")?
  assert root.exists(p"link")?
  assert root.exists(p"fifo", follow_symlinks: false)?
  assert root.exists(p"link", follow_symlinks: false)?
  assert ! root.exists(p"absent")?
}

test fs_root_exists_follows_links_only_inside_its_root { |ctx|
  let base = test.temp_dir(ctx, name: "root-exists-links")?
  let dir = fp"{base}/root"
  dir.mkdir()
  fp"{dir}/real".write("x")
  fp"{base}/outside".write("y")
  fp"{dir}/rel".symlink(to: fp"real")
  fp"{dir}/dangling".symlink(to: fp"missing")
  fp"{dir}/abs_inside".symlink(to: fp"{dir}/real")
  fp"{dir}/abs_outside".symlink(to: fp"{base}/outside")
  fp"{dir}/up".symlink(to: fp"../outside")
  fp"{dir}/loop".symlink(to: fp"loop")
  fp"{dir}/sub".mkdir()
  fp"{dir}/sub/inner".symlink(to: fp"/nowhere")
  let root = fs.open_root(dir)?

  assert root.exists(p"real")?
  assert root.exists(p"rel")?
  assert ! root.exists(p"dangling")?
  assert ! root.exists(p"nope")?
  assert root.exists(p"abs_inside") is Err(_)
  assert root.exists(p"abs_outside") is Err(_)
  assert root.exists(p"up") is Err(_)
  assert root.exists(p"loop") is Err(_)

  assert root.exists(p"abs_inside", follow_symlinks: true) is Err(_)
  assert root.exists(p"loop", follow_symlinks: true) is Err(_)
  assert root.exists(p"rel", follow_symlinks: true)?
  assert ! root.exists(p"dangling", follow_symlinks: true)?

  assert root.exists(p"rel", follow_symlinks: false)?
  assert root.exists(p"dangling", follow_symlinks: false)?
  assert root.exists(p"abs_inside", follow_symlinks: false)?
  assert root.exists(p"abs_outside", follow_symlinks: false)?
  assert root.exists(p"up", follow_symlinks: false)?
  assert root.exists(p"loop", follow_symlinks: false)?
  assert root.exists(p"sub/inner", follow_symlinks: false)?
  assert root.exists(p"real", follow_symlinks: false)?
  assert root.exists(p"sub", follow_symlinks: false)?
  assert root.exists(p".", follow_symlinks: false)?
  assert ! root.exists(p"nope", follow_symlinks: false)?
  assert ! root.exists(p"sub/nope", follow_symlinks: false)?
  assert ! root.exists(p"nodir/nope", follow_symlinks: false)?
}
