pure create_file(target: Path, output: Path? = null) -> Command {
  let argv: List[Union[Str, Path]] = ["sh", "-c", ": > \"$1\"", "sh", target]
  if let redirected = output {
    process.command_argv("sh", argv, stdout: redirected)
  } else {
    process.command_argv("sh", argv)
  }
}

test test_child_creation_mask_leaves_parent_and_default_launches_unchanged { |ctx|
  let default_before = fp"{ctx.temp_root}/default-before"
  let default_stdout = fp"{ctx.temp_root}/default-stdout"
  let requested = fp"{ctx.temp_root}/requested"
  let masked_stdout = fp"{ctx.temp_root}/masked-stdout"
  let background = fp"{ctx.temp_root}/background"
  let default_after = fp"{ctx.temp_root}/default-after"

  let before = (run.text sh -c "umask").trim()
  assert process.run(create_file(default_before, default_stdout))?.ok
  let inherited = fs.stat(default_before)?.mode.bit_and(0o777)
  let foreground_mask = if inherited == 0o600 { 0o027 } else { 0o077 }
  let background_mask = if inherited == 0o664 { 0o022 } else { 0o002 }

  assert process.run(create_file(requested, masked_stdout), umask: foreground_mask)?.ok
  assert fs.stat(requested)?.mode.bit_and(0o777) == 0o666.clear_bits(foreground_mask)
  assert fs.stat(masked_stdout)?.mode == fs.stat(default_stdout)?.mode

  let started = process.spawn(create_file(background), umask: background_mask)?
  assert started.pid > 0
  wait until background.exists() within 5s every 10ms
  assert fs.stat(background)?.mode.bit_and(0o777) == 0o666.clear_bits(background_mask)

  assert process.run(create_file(default_after))?.ok
  assert fs.stat(default_before)?.mode == fs.stat(default_after)?.mode
  assert (run.text sh -c "umask").trim() == before
}

test test_child_creation_mask_combines_with_a_detached_launch { |ctx|
  let created = fp"{ctx.temp_root}/detached"
  let plan = process.command_argv(
    "sh",
    ["sh", "-c", ": > \"$1\"", "sh", created],
    detach: true,
    new_session: true,
    ignore_hup: true,
  )
  let started = process.spawn(plan, umask: 0o027)?
  assert started.pid > 0
  wait until created.exists() within 5s every 10ms
  assert fs.stat(created)?.mode.bit_and(0o777) == 0o640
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
