const dialogue = r"""IFS= read -r first && [ "$first" = hello ] || exit 11
token="ticket-$$"
printf '%s\n' "$token"
printf 'diagnostic\n' >&2
IFS= read -r response && [ "$response" = "reply:$token" ] || exit 12
if IFS= read -r unexpected; then exit 13; fi
printf 'finished\n'
"""

proc read_pipe_line(child: ProcessHandle, stderr: Bool) [process, error] -> Result[Bytes] {
  var line = b""
  for _ in range(64) {
    let next = if stderr { child.read_stderr(1)? } else { child.read_stdout(1)? }
    let part = next ?? b""
    if part == b"" { fail "EOF before newline" }
    if part == b"\n" { return Ok(line) }
    line = bytes.concat([line, part])
  }
  fail "line exceeds test bound"
}

proc assert_direct_child_reaped(pid: Int) [env, fs, error] {
  if system.uname()?.sysname == "Linux" {
    assert !fp"/proc/{pid}".exists()?
  }
}

test test_duplex_reply_depends_on_same_child_token_before_half_close {
  let child = process.spawn_duplex(process.command_argv("sh", ["sh", "-c", dialogue]), 5s)?
  let pid = child.pid
  assert child.group_id == pid
  assert process.group_id(pid)? == pid
  assert child.read_stdout(0) is Err(_)
  assert child.read_stdout(65537) is Err(_)
  assert child.write_stdin(b"")? == 0
  assert child.write_stdin(b"hello\n")? == 6
  let token = read_pipe_line(child, false)?
  assert token == bytes.from_text(f"ticket-{pid}")
  assert read_pipe_line(child, true)? == b"diagnostic"
  let response = bytes.concat([b"reply:", token, b"\n"])
  assert child.write_stdin(response)? == response.len()
  assert child.read_stdout(1, timeout: 0ms) is Err(_)
  child.close_stdin()
  child.close_stdin()
  assert read_pipe_line(child, false)? == b"finished"
  assert child.read_stdout(1)? == null
  assert child.read_stderr(1)? == null
  let status = wait child?
  assert status.exited_with(0)
  assert_direct_child_reaped(pid)
}

test test_duplex_early_exit_keeps_errors_separate_from_eof {
  let command = process.command_argv("sh", ["sh", "-c", "exec 0<&-; printf o; printf e >&2; exit 19"])
  let child = process.spawn_duplex(command, 5s)?
  let pid = child.pid
  assert child.read_stdout(64)? == b"o"
  assert child.write_stdin(b"not read") is Err(_)
  assert child.read_stderr(64)? == b"e"
  assert child.read_stdout(64)? == null
  assert child.read_stderr(64)? == null
  let status = wait child?
  assert status.exited_with(19)
  assert_direct_child_reaped(pid)
}

test test_duplex_timeout_reaps_blocked_reader_and_writer {
  let command = process.command_argv("sleep", ["sleep", "20"])
  let read_child = process.spawn_duplex(command, 1s)?
  let read_pid = read_child.pid
  assert read_child.read_stdout(1, timeout: 0ms) is Err(_)
  match read_child.read_stdout(1) {
    Err(failure) => assert failure.kind == "timeout"
    Ok(_) => fail "blocked read should time out"
  }
  assert_direct_child_reaped(read_pid)

  let write_child = process.spawn_duplex(command, 1s)?
  let write_pid = write_child.pid
  let payload = bytes.zero(65536)?
  var was_full = false
  for _ in range(16) {
    match write_child.write_stdin(payload, timeout: 0ms) {
      Ok(n) => assert n > 0 and n <= payload.len()
      Err(_) => { was_full = true; break }
    }
  }
  assert was_full
  match write_child.write_stdin(payload) {
    Err(failure) => assert failure.kind == "timeout"
    Ok(_) => fail "blocked write should time out"
  }
  assert_direct_child_reaped(write_pid)
}

test test_duplex_wait_discards_large_output_and_other_wait_modes_refuse_it {
  let fill = r"""printf x >&2; head -c 262144 /dev/zero; head -c 262144 /dev/zero >&2"""
  let child = process.spawn_duplex(process.command_argv("sh", ["sh", "-c", fill]), 3s)?
  let pid = child.pid
  let status = wait child?
  assert status.exited_with(0)
  assert_direct_child_reaped(pid)

  let command = process.command_argv("sleep", ["sleep", "20"])
  let multi = process.spawn_duplex(command, 5s)?
  assert process.wait_any([multi]) is Err(_)
  let ready = process.spawn_duplex(command, 5s)?
  assert process.wait_ready([ready]) is Err(_)
  let timeout = process.spawn_duplex(command, 5s)?
  assert process.wait_timeout([timeout], 0ms) is Err(_)
}

test test_duplex_rejects_implicit_stdio_and_does_not_change_ordinary_handles {
  let input = process.command_argv("cat", ["cat"], stdin: b"before spawn")
  assert process.spawn_duplex(input, 4s) is Err(_)
  let command = process.command_argv("true", ["true"])
  assert process.spawn_duplex(command, 0ms) is Err(_)
  let normal = spawn process.command_argv("true", ["true"])?
  assert normal.read_stdout(8) is Err(_)
  assert normal.close_stdin() is Err(_)
  let status = wait normal?
  assert status.exited_with(0)
}

proc fail_with_duplex_child(pid_file: Path) [fs, process, error] -> Result[Unit] {
  let command = process.command_argv("sleep", ["sleep", "20"])
  let child = process.spawn_duplex(command, 5s)?
  pid_file.write(f"{child.pid}")
  fail "deliberate scope exit"
}

test test_duplex_error_unwind_reaps_owned_child { |ctx|
  let pid_file = fp"{test.temp_dir(ctx, name: "duplex-scope")?}/pid"
  assert fail_with_duplex_child(pid_file) is Err(_)
  assert_direct_child_reaped(pid_file.read_text()? as Int)
}

test test_duplex_cancel_consumes_handle_closes_pipes_and_reaps {
  let command = process.command_argv("sleep", ["sleep", "20"])
  let child = process.spawn_duplex(command, 5s)?
  let alias = child
  let pid = child.pid
  child.cancel()
  assert_direct_child_reaped(pid)
  assert alias.read_stdout(1) is Err(_)
  assert alias.read_stderr(1) is Err(_)
  assert alias.write_stdin(b"late") is Err(_)
  assert alias.close_stdin() is Err(_)
}

test test_duplex_lifetime_is_checked_at_an_operation_not_by_a_background_timer {
  let command = process.command_argv("sleep", ["sleep", "20"])
  let child = process.spawn_duplex(command, 100ms)?
  let pid = child.pid
  time.sleep(250ms)
  assert process.group_id(pid)? == pid
  match child.read_stdout(1) {
    Err(failure) => assert failure.kind == "timeout"
    Ok(_) => fail "expired child lifetime must be enforced when the pipe is used"
  }
  assert_direct_child_reaped(pid)
}
