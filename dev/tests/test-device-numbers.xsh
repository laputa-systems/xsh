# The device number printer that `dev/campaign/dd-block-fixture.sh` runs.

pure printer(ctx: TestContext) -> Path {
  fp"{ctx.file.parent().parent()}/campaign/device_numbers.xsh"
}

test test_prints_the_major_and_minor_of_a_device_node { |ctx|
  let script = printer(ctx)
  let out = run.capture --text $ctx.xsh_bin $script -- /dev/null
  assert out.status.exited_with(0), out.stderr
  let rdev = fs.stat(p"/dev/null", follow_symlinks: true)?.rdev
  assert out.stdout == f"{fs.dev_major(rdev)} {fs.dev_minor(rdev)}\n", out.stdout
  assert out.stderr == "", out.stderr
  # The null device is 1:3 on Linux and 3:2 on macOS.
  let expected = if system.uname()?.sysname == "Linux" { "1 3\n" } else { "3 2\n" }
  assert out.stdout == expected, out.stdout
}

test test_follows_a_symlink_to_the_device { |ctx|
  let root = test.temp_dir(ctx, name: "device-numbers")?
  let link = fp"{root}/null"
  link.symlink(to: p"/dev/null")
  let script = printer(ctx)
  let direct = run.capture --text $ctx.xsh_bin $script -- /dev/null
  let through = run.capture --text $ctx.xsh_bin $script -- $link
  assert through.status.exited_with(0), through.stderr
  assert through.stdout == direct.stdout, through.stdout
}

test test_a_missing_device_fails_and_a_missing_argument_is_a_usage_error { |ctx|
  let root = test.temp_dir(ctx, name: "device-numbers-missing")?
  let script = printer(ctx)
  let absent = fp"{root}/absent"
  let missing = run.capture --text $ctx.xsh_bin $script -- $absent
  assert !missing.status.exited_with(0)
  assert missing.stdout == "", missing.stdout
  assert "absent" in missing.stderr, missing.stderr

  let bare = run.capture --text $ctx.xsh_bin $script
  assert bare.status.exited_with(2), bare.stderr
  assert "usage: device_numbers DEVICE" in bare.stderr, bare.stderr
}
