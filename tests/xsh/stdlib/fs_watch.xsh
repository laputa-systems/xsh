test test_watch_recursive_registration_and_child_writes { |ctx|
  let root = test.temp_dir(ctx, name: "tree")?
  let nested = fp"{root}/a/b"
  nested.mkdir()
  let existing = fp"{nested}/file"
  existing.write("before")
  let events = fs.watch([root], [], 200ms)?
  run sh -c "printf changed > \"$1\"" sh $existing
  var step = 0
  for changed in events {
    assert changed
    step += 1
    if step == 1 {
      fp"{root}/new/deep".mkdir()
    } else if step == 2 {
      fp"{root}/new/deep/child".write("created")
    } else {
      break
    }
  }
  assert step == 3
}

test test_watch_selected_name_and_atomic_save { |ctx|
  let root = test.temp_dir(ctx, name: "parent")?
  let selected = fp"{root}/build.rs"
  let other = fp"{root}/other"
  let events = fs.watch([], [selected], 100ms)?
  other.write("unrelated")
  var step = 0
  for changed in events {
    assert changed == (step != 0)
    step += 1
    if step == 1 {
      selected.write("created")
    } else if step == 2 {
      other.rename(to: selected, overwrite: true)
    } else if step == 3 {
      selected.write("edited")
    } else {
      break
    }
  }
  assert step == 4
}

test test_watch_vanished_root [fs, error] { |ctx|
  let root = test.temp_dir(ctx, name: "vanishing")?
  let events = fs.watch([root], [], 100ms)?
  root.rename(to: test.temp_path(ctx, name: "moved"))
  let result: Result[Bool] = try { events |> first()? }
  test.error_kind(result, "fs-watch")
  assert fs.watch([root], [], 100ms) is Err(is NotFound)
  test.error_kind(fs.watch([], [], 100ms), "fs-watch")
  test.error_kind(fs.watch([root], [], 0ms), "fs-watch")
}

test test_watch_permission_denied { |ctx|
  if unix.id()?.euid == 0 {
    test.skip("root bypasses directory permissions")
    return
  }
  let root = test.temp_dir(ctx, name: "denied")?
  let locked = fp"{root}/locked"
  locked.mkdir()
  defer locked.chmod(0o700)
  locked.chmod(0o000)
  if let Err(e) = fs.watch([root], [], 100ms) {
    assert e.errno == 13
  } else {
    test.fail("watched an unreadable directory")
  }
}

test test_watch_scope_releases_descriptors { |ctx|
  let root = test.temp_dir(ctx, name: "cleanup")?
  test.expect(ctx, """
  let root = Path(args[0])
  let descriptors = if system.uname()?.sysname == "Linux" { p"/proc/self/fd" } else { p"/dev/fd" }
  let before = fs.children(descriptors, stat: false)? |> count()
  let tasks = p"/proc/self/task"
  let threads = if tasks.exists() { fs.children(tasks)? |> count() } else { 0 }
  for _ in range(16) {
    let events = fs.watch([root], [], 1ms)?
    for changed in events {
      assert !changed
      break
    }
  }
  let after = fs.children(descriptors, stat: false)? |> count()
  assert after == before
  if tasks.exists() {
    assert (fs.children(tasks)? |> count()) == threads
  }
""", args: [root], status: 0)?
}
