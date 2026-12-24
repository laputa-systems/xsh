##! Transcribed from the uutils coreutils integration suite, tests/by-util/test_mkfifo.rs.

use support.uu

# origin: uutils test_mkfifo::test_invalid_arg
test test_uu_mkfifo_invalid_arg { |ctx|
  let s = uu.scene(ctx)?
  uu.fails_with_code(uu.invoke(s, "mkfifo", ["--definitely-invalid"])?, 1)
}

# origin: uutils test_mkfifo::test_create_fifo_missing_operand
test test_uu_mkfifo_create_fifo_missing_operand { |ctx|
  let s = uu.scene(ctx)?
  uu.fails(uu.invoke(s, "mkfifo", [])?)
}

# origin: uutils test_mkfifo::test_create_one_fifo
test test_uu_mkfifo_create_one_fifo { |ctx|
  let s = uu.scene(ctx)?
  uu.succeeds(uu.invoke(s, "mkfifo", ["abc"])?)
}

# origin: uutils test_mkfifo::test_create_one_fifo_with_invalid_mode
test test_uu_mkfifo_create_one_fifo_with_invalid_mode { |ctx|
  for mode in ["invalid", "0999"] {
    let s = uu.scene(ctx)?
    let r = uu.invoke(s, "mkfifo", ["abcd", "-m", mode])?
    uu.fails(r)
    uu.stderr_contains(r, "invalid mode")
  }
}

# origin: uutils test_mkfifo::test_create_one_fifo_with_non_file_permission_mode
test test_uu_mkfifo_create_one_fifo_with_non_file_permission_mode { |ctx|
  let s = uu.scene(ctx)?
  let special = uu.invoke(s, "mkfifo", ["abcd", "-m", "1777"])?
  uu.fails(special)
  uu.stderr_is(special, "mkfifo: mode must specify only file permission bits\n")
  let invalid = uu.invoke(s, "mkfifo", ["abcd", "-m", "1999"])?
  uu.fails(invalid)
  uu.stderr_contains(invalid, "invalid mode")
}

# origin: uutils test_mkfifo::test_create_multiple_fifos
test test_uu_mkfifo_create_multiple_fifos { |ctx|
  let s = uu.scene(ctx)?
  uu.succeeds(uu.invoke(s, "mkfifo", ["abcde", "def", "sed", "dum"])?)
}

# origin: uutils test_mkfifo::test_create_one_fifo_with_mode
test test_uu_mkfifo_create_one_fifo_with_mode { |ctx|
  let s = uu.scene(ctx)?
  uu.succeeds(uu.invoke(s, "mkfifo", ["abcde", "-m600"])?)
}

# origin: uutils test_mkfifo::test_create_one_fifo_already_exists
test test_uu_mkfifo_create_one_fifo_already_exists { |ctx|
  let s = uu.scene(ctx)?
  let r = uu.invoke(s, "mkfifo", ["abcdef", "abcdef"])?
  uu.fails(r)
  uu.stderr_contains(r, "mkfifo: cannot create fifo 'abcdef': File exists")
}

# origin: uutils test_mkfifo::test_create_fifo_permission_denied
test test_uu_mkfifo_create_fifo_permission_denied { |ctx|
  if unix.id()?.euid == 0 { test.skip("root bypasses permission checks") }
  let s = uu.scene(ctx)?
  uu.mkdir(s, "owner_no_exec_dir")
  uu.set_mode(s, "owner_no_exec_dir", 0o644)
  let r = uu.invoke(s, "mkfifo", ["owner_no_exec_dir/mkfifo_err", "-m", "666"])?
  uu.fails(r)
  uu.stderr_is(r, "mkfifo: cannot create fifo 'owner_no_exec_dir/mkfifo_err': Permission denied\n")
}

# origin: uutils test_mkfifo::test_mkfifo_permission_unchanged_when_failed
test test_uu_mkfifo_mkfifo_permission_unchanged_when_failed { |ctx|
  let s = uu.scene(ctx)?
  uu.write(s, "test_file", "content")
  uu.set_mode(s, "test_file", 0o600)
  let r = uu.invoke(s, "mkfifo", ["test_file", "-m", "666"])?
  uu.fails(r)
  uu.stderr_is(r, "mkfifo: cannot create fifo 'test_file': File exists\n")
  assert fs.stat(uu.at(s, "test_file"))?.kind == "file"
  assert uu.mode(s, "test_file")? == 0o600
}


# The child launcher sets its own mask, leaving the native test runner's mask
# untouched. An explicit mode must override that inherited mask.
proc check_fifo_mode(ctx: TestContext, mode: Str?, mask: Int, expected: Int) {
  let s = uu.scene(ctx)?
  let args = if let value = mode { ["-m", value, "fifo_test"] } else { ["fifo_test"] }
  let result = uu.invoke(s, "mkfifo", args, umask: mask)?
  uu.succeeds(result)
  assert fs.stat(uu.at(s, "fifo_test"))?.kind == "fifo"
  assert uu.mode(s, "fifo_test")? == expected, f"{mode ?? "(default)"}: expected {expected}"
}

# origin: uutils test_mkfifo::test_create_fifo_with_mode_and_umask
test test_uu_mkfifo_create_fifo_with_mode_and_umask { |ctx|
  for case in [
    {mode: "734", mask: 0o077, expected: 0o734},
    {mode: "706", mask: 0o777, expected: 0o706},
    {mode: "a=rwx", mask: 0o022, expected: 0o777},
    {mode: "a=rx", mask: 0o022, expected: 0o555},
    {mode: "a=r", mask: 0o022, expected: 0o444},
    {mode: "=rwx", mask: 0o022, expected: 0o755},
    {mode: "u+w", mask: 0o022, expected: 0o666},
    {mode: "u-w", mask: 0o022, expected: 0o466},
    {mode: "u+x", mask: 0o022, expected: 0o766},
    {mode: "u-r,g-w,o+x", mask: 0o022, expected: 0o247},
    {mode: "a=rwx,o-w", mask: 0o022, expected: 0o775},
    {mode: "=rwx,o-w", mask: 0o022, expected: 0o755},
    {mode: "ug+rw,o+r", mask: 0o022, expected: 0o666},
    {mode: "u=rwx,g=rx,o=", mask: 0o022, expected: 0o750},
  ] {
    check_fifo_mode(ctx, case.mode, case.mask, case.expected)
  }
}

# origin: uutils test_mkfifo::test_create_fifo_with_umask
test test_uu_mkfifo_create_fifo_with_umask { |ctx|
  check_fifo_mode(ctx, null, 0o022, 0o644)
  check_fifo_mode(ctx, null, 0o777, 0o000)
}

# origin: uutils test_mkfifo::diagnostics::test_plain_message_when_stderr_is_a_pipe
test test_uu_mkfifo_diagnostics_plain_message_when_stderr_is_a_pipe { |ctx|
  let s = uu.scene(ctx)?
  let words = uu.argv(s, "mkfifo", [p"-m", p"+rw?", uu.at(s, "some_pipe")])?
  let command = words[0]
  let arguments = words[1..]
  # Capture installs pipes rather than uu.invoke's regular-file redirections.
  let result = run.capture --text $command @arguments
  assert result.status.exited_with(1), result.stderr
  assert result.stderr.starts_with("mkfifo: "), result.stderr
  assert ! (":1:" in result.stderr), result.stderr
}
