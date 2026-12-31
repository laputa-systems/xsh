test test_walk_ignore_basenames_are_explicit_and_local { |ctx|
  let root = test.temp_dir(ctx, name: "ignore-policy")?
  (root / ".fdignore").write("first\n")
  (root / ".other").write("second\n")
  (root / ".ignore").write("third\n")
  for name in ["first", "second", "third"] { (root / name).write("data") }
  let default_files = [row.path for row in fs.walk(root)? if row.kind == "file"]
  assert default_files == [root / "second"]
  let custom = [row.path for row in fs.walk(root, ignore_names: [".other"])? if row.kind == "file"]
  assert custom == [root / "first"]
  let standard = [row.path for row in fs.walk(root, ignore_names: [])? if row.kind == "file"]
  assert standard.to_set() == [root / "first", root / "second"].to_set()
  for invalid in ["", ".", "..", "/outside", "sub/file", "a\0b"] {
    assert fs.walk(root, ignore_names: [invalid]) is Err(_)
  }
}

test test_fs_discover_returns_matches_in_order_without_entering_them { |ctx|
  let root = test.temp_dir(ctx, name: "discover-order")?
  for directory in ["b/target/debug/target", "a/target", "target-old", "c/.git/target"] { fp"{root}/{directory}".mkdir() }
  fp"{root}/b/HEAD".write("ref")
  let found = fs.discover(root, ["target", ".git", "HEAD"])?
  assert [row.path for row in found] == [fp"{root}/a/target", fp"{root}/b/HEAD", fp"{root}/b/target", fp"{root}/c/.git"]
  assert [row.kind for row in found] == ["dir", "file", "dir", "dir"]
  assert found |> all .error == null
}

test test_fs_discover_can_enter_matching_directories { |ctx|
  let root = test.temp_dir(ctx, name: "discover-enter-matches")?
  fp"{root}/match/match".mkdir()
  fp"{root}/match/match/match".write("data")
  let pruned = fs.discover(root, ["match"])?
  assert [row.path for row in pruned] == [fp"{root}/match"]
  let entered = fs.discover(root, ["match"], prune: false)?
  assert [row.path for row in entered] == [fp"{root}/match", fp"{root}/match/match", fp"{root}/match/match/match"]
  let filtered = fs.discover(root, ["match"], prune: false, ignore_files: true)?
  assert [row.path for row in filtered] == [row.path for row in entered]
}

test test_fs_discover_prefers_names_to_keep_and_keep_to_skip { |ctx|
  let root = test.temp_dir(ctx, name: "discover-rules")?
  for directory in [".venv/cache", ".work/cache", "Library/cache", "app/Library/cache", ".cache-a1", ".cache-zz/cache"] {
    fp"{root}/{directory}".mkdir()
  }
  let found = fs.discover(root, ["cache", ".cache-[a-f][0-9]"], skip: [".*", "/Library"], keep: [".work"])?
  assert [row.path for row in found] == [fp"{root}/.cache-a1", fp"{root}/.work/cache", fp"{root}/app/Library/cache"]
}

test test_discover_filtered_walk_preserves_discovery_contract { |ctx|
  let root = test.temp_dir(ctx, name: "discover-ignored")?
  let same_name = root / fp"{root.name()}"
  same_name.mkdir()
  let below = fs.discover(root, [root.name()], ignore_files: true)?
  assert [row.path for row in below] == [same_name]
  fp"{root}/.hidden/match".mkdir()
  fp"{root}/.ignore".write("ignored/\n")
  fp"{root}/ignored/match".mkdir()
  fp"{root}/skip/match".mkdir()
  fp"{root}/level/match/match".mkdir()
  fp"{root}/alias".symlink(to: fp"{root}/level")
  let result = fs.discover(root, ["match"], skip: ["skip"], ignore_files: true, hidden: false)?
  assert [row.path for row in result] == [fp"{root}/level/match"]
  let raw = bytes.concat([root.bytes(), b"/raw-\xff"]) as Path
  let written = raw.write("data")
  if let Err(failure) = written {
    if system.uname()?.sysname == "Darwin" and failure.errno == 92 { test.skip("filesystem rejects non-UTF-8 names with EILSEQ"); return }
  }
  written?
  let bytes_found = fs.discover(root, ["raw-*"], ignore_files: true)?
  assert [row.path for row in bytes_found] == [raw]
  let symbols = fs.discover(root, [], hidden: false, pattern: "^ali")?
  assert symbols.len() == 1 and symbols[0].kind == "symlink"
  assert fs.discover(fp"{root}/alias", ["match"], hidden: false) is Err(_)
  assert fs.discover(root, [], pattern: "[") is Err(_)
}

test test_fs_discover_does_not_follow_symbolic_links { |ctx|
  let root = test.temp_dir(ctx, name: "discover-links")?
  let outside = test.temp_dir(ctx, name: "discover-outside")?
  fp"{outside}/wanted".write("x")
  fp"{root}/link".symlink(to: outside)
  fp"{root}/wanted".symlink(to: outside)
  let found = fs.discover(root, ["wanted"])?
  assert [row.path for row in found] == [fp"{root}/wanted"]
  assert found[0].kind == "symlink"
}

test test_fs_discover_reports_an_unreadable_directory_and_continues { |ctx|
  if unix.id()?.euid == 0 { test.skip("requires an unprivileged user for directory permissions") }
  let root = test.temp_dir(ctx, name: "discover-unreadable")?
  let locked = fp"{root}/locked"
  locked.mkdir()
  fp"{root}/open/wanted".mkdir()
  locked.chmod(0o000)
  defer { locked.chmod(0o700) }
  let found = fs.discover(root, ["wanted"])?
  assert [row.path for row in found] == [locked, fp"{root}/open/wanted"]
  assert found[0].error != null
  assert found[1].error == null
  let filtered = fs.discover(root, ["wanted"], ignore_files: true)?
  assert [row.path for row in filtered] == [locked, fp"{root}/open/wanted"]
  assert filtered[0].error != null
  assert filtered[1].error == null
  let entered = fs.discover(root, ["locked", "wanted"], ignore_files: true, prune: false)?
  assert [row.path for row in entered] == [locked, fp"{root}/open/wanted"]
  assert entered[0].error != null and entered[1].error == null
}

test test_fs_discover_rejects_a_missing_root_and_a_path_as_a_pattern { |ctx|
  let root = test.temp_dir(ctx, name: "discover-invalid")?
  assert fs.discover(fp"{root}/missing", ["wanted"]) is Err(is NotFound)
  assert fs.discover(fp"{root}/missing", ["wanted"], ignore_files: true) is Err(is NotFound)
  let file = fp"{root}/file"
  file.write("content")
  assert fs.discover(file, ["wanted"], ignore_files: true) is Err(_)
  let link = fp"{root}/link"
  link.symlink(to: root)
  assert fs.discover(link, ["wanted"], ignore_files: true) is Err(_)
  for pattern in ["", "a/b", "/wanted"] {
    assert fs.discover(root, [pattern]) is Err(_)
  }
  assert fs.discover(root, ["wanted"], skip: ["/a/b"]) is Err(_)
}

test test_fs_discover_stops_for_a_captured_signal_and_leaves_it_pending { |ctx|
  let root = test.temp_dir(ctx, name: "discover-signal")?
  fp"{root}/a/b".mkdir()
  test.expect(
    ctx,
    f"""unix.signal_setup(["TERM"])?
let pid = process.current_pid()?
run kill -TERM $pid
let stopped = fs.discover(p"{root}", ["b"])
let failed = stopped is Err(_)
let left = unix.take_signals()?.join(",")
print $failed
print $left
""",
    status: 0,
    stdout: ["true", "TERM"],
  )?
}
