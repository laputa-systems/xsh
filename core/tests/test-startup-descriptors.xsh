enum ClosedStdio { Input, Output, ErrorOutput, BothOutputs }
type Captured = {status: Status, stdout: Bytes, stderr: Bytes}

proc reference_directory() -> Result[Path?] {
  for entry in env.entries()? {
    return Ok(entry.value as Path) when entry.name == b"XSH_CORE_COMPAT_REFERENCE_DIR"
  }
  Ok(null)
}

proc applet_argv(ctx: TestContext, name: Str, args: List[Str]) -> Result[List[Path]] {
  let tail = [fp"{arg}" for arg in args]
  if let reference = reference_directory()? {
    let applet = if reference.bytes() == b"" { fp"{name}" } else { fp"{reference}/{name}" }
    return Ok([applet].extend(tail))
  }
  Ok([ctx.xsh_bin, fp"{ctx.core_dir}/{name}.xsh", p"--"].extend(tail))
}

proc run_with_absent_stdio(root: Path, closed: ClosedStdio, argv: List[Path]) -> Result[Captured] {
  # Only the child command loses descriptors. The fixed sh fixture closes
  # real descriptors before exec; redirecting to /dev/null is not equivalent.
  let fixture = match closed {
    Input => p"""exec "$@" 0<&-"""
    Output => p"""exec "$@" 1>&-"""
    ErrorOutput => p"""exec "$@" 2>&-"""
    BothOutputs => p"""exec "$@" 1>&- 2>&-"""
  }
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(
    p"/bin/sh", [p"/bin/sh", p"-c", fixture, p"closed-stdio", @argv], cwd: root,
    env: {LC_ALL: "C"}, stdin: p"/dev/null", stdout:, stderr:, timeout: 5s,
  )
  let status = process.run(command)?
  Ok({status, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

test test_gnu_misc_close_stdout_preserves_initial_absence { |ctx|
  let root = test.temp_dir(ctx)?
  for row in [
    {name: "true", args: [], status: 0},
    {name: "false", args: [], status: 1},
    {name: "echo", args: ["output"], status: 1},
    {name: "dd", args: ["--help"], status: 1},
  ] {
    let actual = run_with_absent_stdio(root, Output, applet_argv(ctx, row.name, row.args)?)?
    assert actual.status.exited_with(row.status), row.name
    assert actual.stdout.is_empty(), row.name
  }
}

test test_gnu_dd_misc_preserves_initial_stderr_absence { |ctx|
  let root = test.temp_dir(ctx)?
  for row in [{args: ["--help"], status: 0}, {args: [], status: 1}] {
    let actual = run_with_absent_stdio(root, ErrorOutput, applet_argv(ctx, "dd", row.args)?)?
    assert actual.status.exited_with(row.status), row.args.join(" ")
    assert actual.stderr.is_empty(), row.args.join(" ")
  }
}

test test_gnu_touch_dash_closed_stdout { |ctx|
  let root = test.temp_dir(ctx)?
  for row in [
    {flag: "-c", status: 0}, {flag: "-cm", status: 0},
    {flag: "-ca", status: 0}, {flag: "-h", status: 1}, {flag: "-ch", status: 0},
  ] {
    let actual = run_with_absent_stdio(root, Output, applet_argv(ctx, "touch", [row.flag, "-"])?)?
    assert actual.status.exited_with(row.status), row.flag
  }
}

test test_absent_stdin_does_not_alias_loaded_source_and_can_be_reopened { |ctx|
  guard reference_directory()? == null else {
    test.skip("stdin reopening tests XSH startup, not a reference applet")
    return
  }
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/stdin.xsh"
  let input = fp"{root}/input"
  input.write(b"reopened")
  script.write(r"""assert io.stdin_bytes() is Err(is HostIo)
unix.redirect_fd(0, Path(args[0]))?
io.write_stdout_bytes(io.stdin_bytes()?)?
io.flush_stdout()?
""")
  let actual = run_with_absent_stdio(root, Input, [ctx.xsh_bin, script, p"--", input])?
  assert actual.status.exited_with(0), actual.stderr.decode_lossy()
  assert actual.stdout == b"reopened"
}

test test_absent_stdout_can_be_redirected_and_inherited_by_exec { |ctx|
  guard reference_directory()? == null else {
    test.skip("stdio redirection tests XSH startup, not a reference applet")
    return
  }
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/stdout.xsh"
  let output = fp"{root}/output"
  script.write(r"""unix.redirect_fd(1, Path(args[0]), write: true)?
unix.dup_fd(1, 2)?
unix.exec(process.command_argv("sh", ["sh", "-c", "printf output; printf error >&2"]))?
""")
  let actual = run_with_absent_stdio(root, BothOutputs, [ctx.xsh_bin, script, p"--", output])?
  assert actual.status.exited_with(0), actual.stderr.decode_lossy()
  assert output.read_bytes()? == b"outputerror"
}

# A pipe has no path of its own: /dev/stdin and a shell's `<(COMMAND)` name it by descriptor alone.
test test_file_operands_may_name_a_pipe { |ctx|
  let root = test.temp_dir(ctx)?
  for case in [
    {applet: "cat", args: ["-n", "/dev/stdin"], out: "     1\ta\n     2\tb\n"},
    {applet: "head", args: ["-n", "1", "/dev/stdin"], out: "a\n"},
    {applet: "tail", args: ["-n", "1", "/dev/stdin"], out: "b\n"},
    {applet: "tac", args: ["/dev/stdin"], out: "b\na\n"},
    {applet: "paste", args: ["-s", "/dev/stdin"], out: "a\tb\n"},
    {applet: "comm", args: ["-3", "/dev/stdin", "/dev/null"], out: "a\nb\n"},
    {applet: "od", args: ["-An", "-c", "/dev/stdin"], out: "   a  \\n   b  \\n\n"},
    {applet: "dd", args: ["if=/dev/stdin", "status=none"], out: "a\nb\n"},
  ] {
    let argv = applet_argv(ctx, case.applet, case.args)?
    let stdout = fp"{root}/stdout"
    let stderr = fp"{root}/stderr"
    let script = p"""printf 'a\nb\n' | "$@" || exit 1"""
    let status = process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", script, p"pipe", @argv], cwd: root, stdout:, stderr:, timeout: 5s))?
    assert status.ok, f"{case.applet}: {stderr.read_text()?}"
    assert stdout.read_text()? == case.out, case.applet
  }
  # A pipe is compared to its end, also past the size of one read.
  let large = fp"{root}/large"
  large.write("0123456789abcde\n".repeat(20000)?)
  for case in [{tail: "", status: 0, err: ""}, {tail: "; echo x", status: 1, err: "cmp: EOF on 'large' after byte 320000, line 20000\n"}, {tail: " | tail -c +2", status: 1, err: ""}] {
    let compared = applet_argv(ctx, "cmp", ["/dev/stdin", "large"])?
    let feed = fp"{{ cat large{case.tail}; }} | {{ \"$@\"; }}"
    let stderr = fp"{root}/stderr"
    let status = process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", feed, p"pipe", @compared], cwd: root, stdout: fp"{root}/stdout", stderr:, timeout: 5s))?
    assert status.exit_code()? == case.status, stderr.read_text()?
    assert stderr.read_text()? == case.err
  }

  let program = applet_argv(ctx, "awk", ["-f", "/dev/stdin", "/dev/null"])?
  let script = p"""printf 'BEGIN { print 1 + 2 }' | "$@" || exit 1"""
  let status = process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", script, p"pipe", @program], cwd: root, stdout: fp"{root}/stdout", timeout: 5s))?
  assert status.ok and fp"{root}/stdout".read_text()? == "3\n"
}
