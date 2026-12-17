pure create_file(target: Path) -> Command {
  process.command_argv("sh", ["sh", "-c", ": > \"$1\"", "sh", target])
}

test test_child_creation_mask_leaves_parent_and_default_launches_unchanged { |ctx|
  let default_before = fp"{ctx.temp_root}/default-before"
  let requested = fp"{ctx.temp_root}/requested"
  let background = fp"{ctx.temp_root}/background"
  let default_after = fp"{ctx.temp_root}/default-after"
  guard system.uname()?.sysname == "Linux" else {
    test.error_kind(process.run(create_file(requested), umask: 0o077), "spawn")
    test.error_kind(process.spawn(create_file(background), umask: 0o077), "spawn")
    assert ! requested.exists()?
    assert ! background.exists()?
    return
  }

  let before = (run.text sh -c "umask").trim()
  assert process.run(create_file(default_before))?.ok
  assert process.run(create_file(requested), umask: 0o077)?.ok
  assert fs.stat(requested)?.mode.bit_and(0o777) == 0o600

  let started = process.spawn(create_file(background), umask: 0o002)?
  assert started.pid > 0
  wait until background.exists() within 5s every 10ms
  assert fs.stat(background)?.mode.bit_and(0o777) == 0o664

  assert process.run(create_file(default_after))?.ok
  assert fs.stat(default_before)?.mode == fs.stat(default_after)?.mode
  assert (run.text sh -c "umask").trim() == before
}

test test_child_creation_mask_rejects_out_of_range_without_launch { |ctx|
  let path = fp"{ctx.temp_root}/should-not-exist"
  let plan = create_file(path)
  for mask in [-1, 0o1000, 65536] {
    test.error_kind(process.run(plan, umask: mask), "spawn")
    test.error_kind(process.spawn(plan, umask: mask), "spawn")
  }
  assert ! path.exists()?
}
