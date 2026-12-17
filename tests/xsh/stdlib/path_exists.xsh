test test_path_exists_follows_a_symlink_like_test_dash_e { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists")?
  let dir = fp"{root}/dir"
  let file = fp"{root}/file"
  dir.mkdir()
  file.write("text")
  assert dir.exists()?
  assert file.exists()?
  assert ! fp"{root}/absent".exists()?

  let to_dir = fp"{root}/to-dir"
  let to_file = fp"{root}/to-file"
  to_dir.symlink(to: dir)
  to_file.symlink(to: file)
  assert to_dir.exists()?
  assert to_file.exists()?
}

test test_path_exists_is_false_for_a_dangling_symlink { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-dangling")?
  let dangling = fp"{root}/dangling"
  dangling.symlink(to: fp"{root}/absent")

  assert ! dangling.exists()?
  assert dangling.is_symlink()?
  assert fs.stat(dangling, follow_symlinks: false)?.kind == "symlink"
  assert fs.stat(dangling) is Ok(_)
  assert fs.stat(dangling, follow_symlinks: true) is Err(is NotFound)
}

test test_path_exists_is_false_for_a_symlink_loop { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-loop")?
  let left = fp"{root}/left"
  let right = fp"{root}/right"
  left.symlink(to: right)
  right.symlink(to: left)
  let selfish = fp"{root}/selfish"
  selfish.symlink(to: selfish)

  assert ! left.exists()?
  assert ! selfish.exists()?
  assert left.is_symlink()?
}

test test_path_exists_follows_links_earlier_in_the_path { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-prefix")?
  let dir = fp"{root}/dir"
  dir.mkdir()
  fp"{dir}/inner".write("x")
  let alias = fp"{root}/alias"
  alias.symlink(to: dir)
  assert fp"{alias}/inner".exists()?
  assert ! fp"{alias}/missing".exists()?
}

test test_path_exists_without_following_tests_the_entry_itself { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-entry")?
  let file = fp"{root}/file"
  file.write("text")
  let to_file = fp"{root}/to-file"
  let dangling = fp"{root}/dangling"
  let left = fp"{root}/left"
  let right = fp"{root}/right"
  to_file.symlink(to: file)
  dangling.symlink(to: fp"{root}/absent")
  left.symlink(to: right)
  right.symlink(to: left)

  for present in [file, to_file, dangling, left, right] {
    assert present.exists(follow_symlinks: false)?
  }
  assert ! fp"{root}/missing".exists(follow_symlinks: false)?

  # The default and `follow_symlinks: true` follow the link.
  assert ! dangling.exists(follow_symlinks: true)?
  assert ! left.exists(follow_symlinks: true)?
  assert to_file.exists(follow_symlinks: true)?
}

test test_path_exists_without_following_keeps_lookup_failures_as_errors { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-entry-error")?
  let outer = fp"{root}/outer"
  outer.mkdir()
  let inner = fp"{outer}/inner"
  inner.write("x")
  outer.chmod(0o000)
  let followed = inner.exists()
  let entry = inner.exists(follow_symlinks: false)
  outer.chmod(0o755)
  if fs.stat(root)?.uid != 0 {
    assert followed is Err(_)
    assert entry is Err(_)
  }
}

proc consume_follow_marker(marker: Path) -> Result[Bool] {
  marker.unlink()
  Ok(false)
}

test test_path_exists_uses_the_supplied_follow_mode_once { |ctx|
  let root = test.temp_dir(ctx, name: "path-exists-operand")?
  let dangling = fp"{root}/dangling"
  dangling.symlink(to: fp"{root}/absent")
  let present: Path? = dangling
  let absent: Path? = null
  for follow in [false, true] {
    let expected = ! follow
    assert dangling.exists(follow_symlinks: follow)? == expected
    assert (present?.exists(follow_symlinks: follow) ?? Ok(false))? == expected
  }

  let marker = fp"{root}/marker"
  marker.write("token")
  assert ! (absent?.exists(follow_symlinks: consume_follow_marker(marker)?) ?? Ok(false))?
  assert marker.exists()?
  assert (present?.exists(follow_symlinks: consume_follow_marker(marker)?) ?? Ok(false))?
  assert ! marker.exists()?
  assert ! dangling.exists()?
}
