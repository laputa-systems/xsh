const ALWAYS = 9223372036854775807

test test_fs_tree_is_stale_needs_every_entry_to_be_older { |ctx|
  let root = test.temp_dir(ctx, name: "stale-age")?
  let uid = unix.id()?.euid
  fp"{root}/a/b".mkdir()
  let newest = fp"{root}/a/b/file"
  newest.write("x")
  fp"{root}/link".symlink(to: p"/missing")
  let written = fs.stat(newest)?.mtime_ns
  assert fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid)?
  assert !fs.tree_is_stale(root, before_ns: written, uid: uid)?
  assert !fs.tree_is_stale(root, before_ns: 0, uid: uid)?
}

test test_fs_tree_is_stale_refuses_another_owner_and_rejected_names { |ctx|
  let root = test.temp_dir(ctx, name: "stale-names")?
  let uid = unix.id()?.euid
  fp"{root}/vendor/.git".mkdir()
  assert !fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid + 1)?
  assert !fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid, without: [".git"])?
  assert !fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid, without: [".g*"])?
  assert fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid, without: ["git"])?
  assert fs.tree_is_stale(fp"{root}/vendor/.git", before_ns: ALWAYS, uid: uid, without: [".git"])?
}

test test_fs_tree_is_stale_reports_what_it_cannot_read { |ctx|
  if unix.id()?.euid == 0 { test.skip("requires an unprivileged user for directory permissions") }
  let root = test.temp_dir(ctx, name: "stale-unreadable")?
  let uid = unix.id()?.euid
  let locked = fp"{root}/locked"
  locked.mkdir()
  locked.chmod(0o000)
  defer { locked.chmod(0o700) }
  assert fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid) is Err(is PermissionDenied)
}

test test_fs_tree_is_stale_rejects_invalid_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "stale-invalid")?
  let uid = unix.id()?.euid
  fp"{root}/link".symlink(to: root)
  assert fs.tree_is_stale(fp"{root}/missing", before_ns: ALWAYS, uid: uid) is Err(is NotFound)
  assert fs.tree_is_stale(fp"{root}/link", before_ns: ALWAYS, uid: uid) is Err(_)
  assert fs.tree_is_stale(root, before_ns: ALWAYS, uid: -1) is Err(_)
  assert fs.tree_is_stale(root, before_ns: ALWAYS, uid: uid, without: ["a/b"]) is Err(_)
}
