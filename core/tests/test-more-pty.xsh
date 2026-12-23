type TerminalRun = {status: Int, stdout: Bytes, stderr: Bytes}
type TerminalWire = {status: Int, stdout: Str, stderr: Str}

proc more_pty(
  ctx: TestContext, args: List[Union[Str, Path]], files: Map[Bytes] = {},
  controlling = false, delay_ms = 0, input: Bytes? = null,
) -> Result[TerminalRun] {
  let root = test.temp_dir(ctx, name: "more-pty")?
  for name in files.keys() {
    let path = fp"{root}/{name}"
    if name.ends_with("/") { path.mkdir() } else { path.write(files[name]) }
  }
  let xsh = ctx.xsh_bin
  let driver = fp"{ctx.core_dir}/tests/support/more_pty_driver.xsh"
  let reference = env.get_or("XSH_CORE_COMPAT_REFERENCE_DIR", "")?
  let target: List[Union[Str, Path]] = if reference == "" {
    [xsh, xsh, fp"{ctx.core_dir}/more.xsh", "--", @args]
  } else {
    [fp"{reference}/more", "more", @args]
  }
  let mode = if controlling { "controlling" } else { "attached" }
  let input_mode = if input == null { "none" } else { "input" }
  let payload = input ?? b""
  let captured = run.capture --text --timeout=30s $xsh $driver -- drive $xsh $driver $root $mode $delay_ms $input_mode (payload as Path) @target
  assert captured.status.exited_with(0), captured.stdout + captured.stderr
  let result = json.decode(captured.stdout)?.require(TerminalWire)?
  Ok({status: result.status, stdout: result.stdout.base64_decode()?, stderr: result.stderr.base64_decode()?})
}

# origin: uutils test_more::test_basic_display
test test_more_pty_basic_display_with_and_without_control { |ctx|
  for controlling in [false, true] {
    let result = more_pty(ctx, ["test.txt"], {"test.txt": b"line1\nline2\nline3\n"}, controlling:, delay_ms: 200)?
    assert result == {status: 0, stdout: b"line1\r\nline2\r\nline3\r\n", stderr: b""}, f"controlling={controlling}"
  }
}

# origin: uutils test_more::test_file_arg
test test_more_pty_file_errors { |ctx|
  for item in [
    {args: ["."], stderr: b"more: read error: Is a directory\n"},
    {args: ["folder"], stderr: b"more: read error: Is a directory\n"},
    {args: ["nonexistent_file"], stderr: b"more: can't open 'nonexistent_file': No such file or directory\n"},
    {args: ["file2", "file3"], stderr: b"more: can't open 'file2': No such file or directory\nmore: can't open 'file3': No such file or directory\n"},
  ] {
    let result = more_pty(ctx, [arg for arg in item.args], {"folder/": b""})?
    assert result == {status: 1, stdout: b"", stderr: item.stderr}
  }
}

# origin: uutils test_more::test_more_non_utf8_paths
test test_more_pty_missing_raw_filename_is_not_lossy_filename { |ctx|
  let raw = b"test_\xff\xfe.txt" as Path
  let result = more_pty(ctx, [raw], {"test_��.txt": b"test content for non-UTF-8 file"})?
  assert result == {status: 1, stdout: b"", stderr: b"more: can't open 'test_\xff\xfe.txt': No such file or directory\n"}
}

# origin: uutils test_more::test_no_arg
test test_more_pty_no_arguments_wait_for_terminal_input { |ctx|
  let result = more_pty(ctx, [], delay_ms: 100, input: b"stdin line\n")?
  assert result == {status: 0, stdout: b"stdin line\r\n", stderr: b""}
}

# origin: uutils test_more::test_invalid_arg
test test_more_pty_invalid_arguments_fail { |ctx|
  for args in [["--invalid"], ["--lines", "-10"], ["--from-line", "-10"]] {
    let result = more_pty(ctx, [arg for arg in args])?
    assert result.status == 1 and result.stdout == b"" and ! result.stderr.is_empty()
  }
}

# Pinned BusyBox 1.36.1 shares -s/-u/-f/-l (getopt32 spec "deflsu").
# This mixed origin omits unsupported -c, --clean-print, -p, --print-over,
# --squeeze, --plain, -n 10, --lines 0, --number 0, -F 10, --from-line 0,
# -P something, --pattern -1, --logical, and --no-pause. XSH extensions
# remain covered by core/tests/test-more.xsh.
# origin: uutils test_more::test_valid_arg
test test_more_pty_documented_flags_exit_at_short_file_eof { |ctx|
  for flag in ["-s", "-u", "-f", "-l"] {
    let result = more_pty(ctx, [flag, "test_file"], {test_file: b"test content"}, delay_ms: 100)?
    assert result == {status: 0, stdout: b"test content", stderr: b""}, flag
  }
}

# origin: uutils test_more::test_squeeze_blank_lines
test test_more_pty_squeeze_displays_original_first_line { |ctx|
  let result = more_pty(ctx, ["-s", "test.txt"], {"test.txt": b"line1\n\n\n\nline2\n"}, delay_ms: 200)?
  assert result.status == 0 and b"line1" in result.stdout and result.stderr == b""
}
