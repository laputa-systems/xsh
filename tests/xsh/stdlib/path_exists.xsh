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
  assert dangling.metadata()?.kind == "symlink"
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
