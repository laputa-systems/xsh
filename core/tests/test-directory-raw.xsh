use support.uu

proc raw_directories_supported(scene: uu.Scene) -> Result[Bool] {
  let probe = uu.at_bytes(scene, b"raw-probe\xff")?
  if let Err(failure) = probe.mkdir() {
    # EILSEQ and ENOTSUP for the respective kernels.
    let unsupported = if system.uname()?.sysname == "Darwin" { [92, 45] } else { [84, 95] }
    assert (failure.errno ?? 0) in unsupported, failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return Ok(false)
  }
  probe.remove_dir()
  Ok(true)
}

test test_mkdir_keeps_raw_paths_through_the_parent_walk { |ctx|
  let scene = uu.scene(ctx)?
  return unless raw_directories_supported(scene)
  let path = b"-parent\xff//leaf\xfe"
  let made = uu.invoke_paths(
    scene, "mkdir", [b"-pv" as Path, b"-m700" as Path, b"--" as Path, path as Path],
  )?
  uu.succeeds(made)
  uu.stdout_only(made, "mkdir: created directory '-parent'$'\\377'\nmkdir: created directory '-parent'$'\\377''//leaf'$'\\376'\n")
  let leaf = uu.at_bytes(scene, path)?
  assert leaf.is_dir()?
  assert leaf.metadata()?.mode.bit_and(0o777) == 0o700

  let duplicate = uu.invoke_paths(scene, "mkdir", [b"--" as Path, path as Path])?
  uu.fails_with_code(duplicate, 1)
  uu.stderr_only(duplicate, "mkdir: cannot create directory '-parent\\377//leaf\\376': File exists\n")
}

test test_rmdir_keeps_raw_paths_through_the_parent_walk { |ctx|
  let scene = uu.scene(ctx)?
  return unless raw_directories_supported(scene)
  let leaf = uu.at_bytes(scene, b"parent\xff/leaf\xfe")?
  leaf.mkdir()
  let removed = uu.invoke_paths(scene, "rmdir", [b"-pv" as Path, b"parent\xff/leaf\xfe/" as Path])?
  uu.succeeds(removed)
  uu.stdout_only(removed, "rmdir: removing directory, 'parent'$'\\377''/leaf'$'\\376''/'\nrmdir: removing directory, 'parent'$'\\377'\n")
  assert ! uu.at_bytes(scene, b"parent\xff")?.exists()?
}

test test_rmdir_reports_raw_trailing_symlink_without_removing_it { |ctx|
  let scene = uu.scene(ctx)?
  return unless raw_directories_supported(scene)
  let target = uu.at(scene, "target")
  let link = uu.at_bytes(scene, b"link\xff")?
  target.mkdir()
  link.symlink(to: p"target")
  let refused = uu.invoke_paths(scene, "rmdir", [b"link\xff/" as Path])?
  uu.fails_with_code(refused, 1)
  uu.stderr_only(refused, "rmdir: failed to remove 'link'$'\\377''/': Symbolic link not followed\n")
  assert target.is_dir()?
  assert fs.stat(link)?.kind == "symlink"
}
