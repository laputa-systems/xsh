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
    return Ok(line) when part == b"\n"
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
  if let Err(failure) = read_child.read_stdout(1) {
    assert failure.kind == "timeout"
  } else {
    fail "blocked read should time out"
  }
  assert_direct_child_reaped(read_pid)

  let write_child = process.spawn_duplex(command, 1s)?
  let write_pid = write_child.pid
  let payload = bytes.zero(65536)?
  var was_full = false
  for _ in range(16) {
    if let Ok(n) = write_child.write_stdin(payload, timeout: 0ms) {
      assert n > 0 and n <= payload.len()
    } else {
      was_full = true
      break
    }
  }
  assert was_full
  if let Err(failure) = write_child.write_stdin(payload) {
    assert failure.kind == "timeout"
  } else {
    fail "blocked write should time out"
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

proc fail_with_duplex_child(pid_file: Path) [fs, process, error] {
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
  if let Err(failure) = child.read_stdout(1) {
    assert failure.kind == "timeout"
  } else {
    fail "expired child lifetime must be enforced when the pipe is used"
  }
  assert_direct_child_reaped(pid)
}

proc duplex_shell(script: Str) [process, error] -> Result[ProcessHandle] {
  process.spawn_duplex(process.command_argv("sh", ["sh", "-c", script]), 10s)
}

test test_duplex_lines_split_coalesced_output_and_share_it_with_byte_reads {
  let child = duplex_shell("printf 'one\\n\\ntwo\\r\\nthree\\nrest'; IFS= read -r go; printf ' of it\\nlast\\n'")?
  assert child.read_stdout_line(64)? == b"one"
  assert child.read_stdout_line(64)? == b""
  assert child.read_stdout_line(64)? == b"two\r"
  assert child.read_stdout(2)? == b"th"
  assert child.read_stdout_line(64)? == b"ree"
  assert child.write_stdin(b"go\n")? == 3
  assert child.read_stdout_line(64)? == b"rest of it"
  assert child.read_stdout_line(64)? == b"last"
  assert child.read_stdout_line(64)? == null
  assert child.read_stdout_line(64)? == null
  assert (wait child?).exited_with(0)
}

test test_duplex_line_timeout_keeps_the_part_that_arrived {
  let child = duplex_shell("printf 'half '; printf x >&2; IFS= read -r go; printf 'a line\\n'")?
  assert child.read_stderr(1)? == b"x"
  assert child.read_stdout_line(64, timeout: 0ms) is Err(ProcessError.Timeout {..})
  assert child.read_stdout_line(64, timeout: 20ms) is Err(ProcessError.Timeout {..})
  assert child.write_stdin(b"go\n")? == 3
  assert child.read_stdout_line(64, timeout: 5s)? == b"half a line"
  assert (wait child?).exited_with(0)
}

test test_duplex_line_over_its_limit_fails_and_stays_readable {
  let child = duplex_shell("printf 'abcd\\nabcde\\nnext\\n'")?
  assert child.read_stdout_line(0) is Err(ProcessError.Io {..})
  assert child.read_stdout_line(4)? == b"abcd"
  assert child.read_stdout_line(4) is Err(ProcessError.CaptureLimit {..})
  assert child.read_stdout_line(4) is Err(ProcessError.CaptureLimit {..})
  assert child.read_stdout_line(5)? == b"abcde"
  assert child.read_stdout(64)? == b"next\n"
  assert child.read_stdout_line(64)? == null
  assert (wait child?).exited_with(0)

  let endless = process.spawn_duplex(process.command_argv("cat", ["cat", p"/dev/zero"]), 10s)?
  assert endless.read_stdout_line(100000) is Err(ProcessError.CaptureLimit {..})
  endless.cancel()
}

test test_duplex_end_inside_a_line_is_an_error_not_a_line {
  let child = duplex_shell("printf 'whole\\ncut'")?
  assert child.read_stdout_line(64)? == b"whole"
  assert child.read_stdout_line(64) is Err(ProcessError.Io {..})
  assert child.read_stdout_line(64) is Err(ProcessError.Io {..})
  assert child.read_stdout(64)? == b"cut"
  assert child.read_stdout_line(64)? == null
  assert (wait child?).exited_with(0)
}

test test_duplex_line_longer_than_the_pipe_is_read_whole {
  let child = duplex_shell("head -c 200000 /dev/zero; printf '\\nend\\n'")?
  assert child.read_stdout_line(200000)? == bytes.zero(200000)?
  assert child.read_stdout_line(64)? == b"end"
  assert (wait child?).exited_with(0)
}

test test_duplex_echo_round_trips_do_not_pay_a_poll_sleep {
  let script = "while IFS= read -r line; do printf '%s\\n' \"\$line\"; done"
  for by_line in [true, false] {
    let child = duplex_shell(script)?
    let started = time.monotonic()?
    for _ in range(50) {
      assert child.write_stdin(b"ping\n")? == 5
      if by_line {
        assert child.read_stdout_line(64)? == b"ping"
      } else {
        assert child.read_stdout(5)? == b"ping\n"
      }
    }
    let elapsed = time.monotonic()? - started
    child.cancel()
    assert elapsed < 300 * 1000 * 1000, f"50 echo round-trips took {elapsed} ns"
  }
}
