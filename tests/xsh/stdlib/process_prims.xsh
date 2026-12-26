test test_signal_table_is_ordered_and_named {
  let table = process.signals()
  assert table[0].name == "EXIT"
  assert table[0].number == 0
  var previous = -1
  for signal in table {
    assert signal.number > previous, f"{signal.name} is out of order"
    previous = signal.number
  }

  assert [s.number for s in table if s.name == "HUP"] == [1]
  assert [s.number for s in table if s.name == "KILL"] == [9]
  assert [s.number for s in table if s.name == "TERM"] == [15]

  assert process.signal("kill")?.number == 9
  assert process.signal("SIGterm")?.number == 15
  assert process.signal("9")?.name == "KILL"
  assert process.signal("0")?.name == "EXIT"
  assert process.signal("exit")?.number == 0
  assert process.signal("POLL")?.name == "IO"
  assert process.signal("SIGIO")?.number == process.signal("IO")?.number
  assert process.signal("CLD")?.number == process.signal("CHLD")?.number
  assert process.signal("IOT")?.name == "ABRT"
  assert process.signal("WINCH")?.number == 28
  test.error_kind(process.signal("NOSUCH"), "invalid-signal")
  test.error_kind(process.signal("129"), "invalid-signal")
  test.error_kind(process.signal(""), "invalid-signal")
}

test test_realtime_signals_are_named_by_offset {
  let table = process.signals()
  let last = table[-1]
  if last.name != "RTMAX" {
    test.skip("the host has no real-time signals")
  }

  let rtmin = process.signal("RTMIN")?
  assert last.number > rtmin.number
  assert process.signal("SIGRTMIN")?.number == rtmin.number
  assert process.signal("rtmax")?.number == last.number
  assert process.signal("SIGRTMIN+3")?.number == rtmin.number + 3
  assert process.signal("RTMIN+3")?.name == "RTMIN+3"
  assert process.signal("RTMAX-2")?.number == last.number - 2
  assert process.signal(f"{rtmin.number + 1}")?.name == "RTMIN+1"
  test.error_kind(process.signal("RTMAX+1"), "invalid-signal")
  test.error_kind(process.signal("RTMIN-1"), "invalid-signal")
  test.error_kind(process.signal("RTMIN+999"), "invalid-signal")
  test.error_kind(process.signal("RTMIN+"), "invalid-signal")
  # Numbers the table leaves unnamed keep their number as the name.
  assert process.signal("32")?.name == "32"
}

test test_process_identity_reads {
  let pid = process.current_pid()?
  assert process.parent_pid()? >= 0
  assert process.parent_pid()? != pid
  assert process.group_id()? >= 0
  assert process.group_id(pid)? == process.group_id()?
  assert process.session_id()? >= 0
  assert process.session_id(pid)? == process.session_id()?

  let missing = process.group_id(2000000000)
  test.error_kind(missing, "process-group-id")
  if let Err(failure) = missing {
    assert failure.errno == 3
  }

  test.error_kind(process.session_id(-5), "pid-range")
}

test test_children_lead_their_own_process_group_and_can_be_signaled_as_a_group { |ctx|
  let ready = fp"{test.temp_dir(ctx, name: "group-exec")?}/ready"
  fs.mkfifo(ready, 0o600)
  let handle = spawn run sh -c "echo > \"$1\"; exec sleep 30" sh $ready ?
  # The child writes after it has exec'd, so setpgid below cannot beat its exec.
  assert ready.read_bytes()? == b"\n"
  assert process.group_id(handle.pid)? == handle.pid
  assert process.session_id(handle.pid)? == process.session_id()?
  process.kill_group(handle.pid, "0")

  # An exec'd child can no longer be moved into another group (EACCES).
  let moved = process.set_group_id(handle.pid, process.group_id()?)
  if moved is Ok(_) {
    process.kill(handle.pid, signal: "KILL")
    let _ = wait handle
  }
  test.error_kind(moved, "process-set-group-id")
  if let Err(failure) = moved {
    assert failure.errno == 13
  }

  process.kill_group(handle.pid)
  let status = wait handle?
  assert status.signaled()
  assert status.signal_number()? == 15
  assert status.shell_code()? == 143
}

test test_kill_group_reports_a_missing_group_and_a_bad_signal {
  let missing = process.kill_group(2000000000, "TERM")
  test.error_kind(missing, "process-missing")
  if let Err(failure) = missing {
    assert failure.errno == 3
  }

  test.error_kind(process.kill_group(0), "pid-range")
  test.error_kind(process.kill_group(-3), "pid-range")
  test.error_kind(process.kill_group(1, "NOSUCH"), "invalid-signal")
}

test test_new_sessions_report_their_leader {
  let plan = process.command_argv("sleep", ["sleep", "30"], new_session: true)
  let child = process.spawn(plan)?
  assert process.session_id(child.pid)? == child.pid
  assert process.group_id(child.pid)? == child.pid
  process.kill(child.pid, signal: "KILL")
}

test test_a_group_leader_cannot_start_a_session { |ctx|
  let output = test.run_xsh(
    ctx,
    """
match process.new_session() {
  Err(failure) => print f"errno={failure.errno ?? -1}"
  Ok(_) => print "started"
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "errno=1\n"
}

test test_shell_code_reports_exits_and_signal_deaths {
  let ok = spawn run sh -c "exit 7" ?
  assert (wait ok?).shell_code()? == 7
  let fine = spawn run true ?
  assert (wait fine?).shell_code()? == 0
  let killed = spawn run sh -c "kill -KILL $$" ?
  let status = wait killed?
  assert status.signaled()
  assert status.shell_code()? == 137
}

test test_wait_timeout_returns_null_until_a_child_finishes {
  let handle = spawn run sleep 30 ?
  let early = process.wait_timeout([handle], 50ms)?
  assert early == null
  let again = process.wait_timeout([handle], 0ms)?
  assert again == null

  process.kill(handle.pid, signal: "TERM")
  let done = process.wait_timeout([handle], 10s)?
  if let finished = done {
    assert finished.index == 0
    assert finished.pid == handle.pid
    assert finished.status.signaled()
    assert finished.status.signal_number()? == 15
  } else {
    test.fail("the terminated child was not reported")
  }

  let quick = spawn run true ?
  let completed = process.wait_timeout([quick], 10s)?
  if let finished = completed {
    assert finished.status.exited_with(0)
  } else {
    test.fail("the finished child was not reported")
  }
}

test test_priority_and_nice_change_only_the_calling_process { |ctx|
  let output = test.run_xsh(
    ctx,
    """
let before = process.priority()?
assert process.priority(0, "process")? == before
assert process.priority(process.current_pid()?)? == before
assert process.priority(0, "group")? == before
assert process.priority(0, "user")? <= before
let want = if before + 3 > 19 { 19 } else { before + 3 }
assert process.nice(3)? == want
assert process.priority()? == want
let target = if want < 19 { want + 1 } else { want }
process.set_priority(0, target)?
assert process.priority()? == target
process.set_priority(process.current_pid()?, target, which: "process")?
match process.priority(0, "bogus") {
  Err(failure) => print f"which={failure.errno ?? -1}"
  Ok(_) => print "accepted"
}
match process.priority(2000000000) {
  Err(failure) => print f"missing={failure.errno ?? -1}"
  Ok(_) => print "found"
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "which=-1\nmissing=3\n"
  assert process.priority()? == process.priority(0, "process")?
}

test test_rlimits_are_read_and_lowered_by_name { |ctx|
  let all = process.rlimits()?
  for name in ["cpu", "fsize", "data", "stack", "core", "nofile", "as"] {
    assert [l.resource for l in all if l.resource == name] == [name]
  }

  let nofile = process.rlimit("nofile")?
  assert nofile.resource == "nofile"
  assert (nofile.soft ?? 1000000000) <= (nofile.hard ?? 1000000000) or nofile.hard == null
  test.error_kind(process.rlimit("nosuch"), "invalid-argument")

  let output = test.run_xsh(
    ctx,
    """
process.set_rlimit("fsize", soft: 4096, hard: 8192)?
let both = process.rlimit("fsize")?
assert both.soft == 4096 and both.hard == 8192
process.set_rlimit("fsize", hard: 2048)?
let clamped = process.rlimit("fsize")?
assert clamped.hard == 2048 and clamped.soft == 2048
process.set_rlimit("fsize", soft: 1024)?
assert process.rlimit("fsize")?.soft == 1024
assert process.rlimit("fsize")?.hard == 2048
match process.set_rlimit("fsize", soft: 999999) {
  Err(failure) => print f"soft-above-hard={failure.errno ?? -1}"
  Ok(_) => print "accepted"
}
match process.set_rlimit("fsize", soft: -1) {
  Err(failure) => print f"negative={failure.errno ?? -1}"
  Ok(_) => print "accepted"
}
process.set_rlimit("core", soft: null)?
assert process.rlimit("core")?.soft == process.rlimit("core")?.hard
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "soft-above-hard=22\nnegative=-1\n"
}

test test_a_failed_exec_leaves_the_script_able_to_write_to_a_closed_pipe { |ctx|
  # macOS runs a file of an unknown format with sh, so the program is one whose interpreter is missing.
  let unusable = fp"{test.temp_dir(ctx, name: "unusable")?}/program"
  unusable.write("#!/no/such/interpreter\n", mode: 0o755)
  let output = test.run_xsh(
    ctx,
    """
let unusable = process.command_argv(env.get("UNUSABLE")?, ["program"])
let environment: Map[Str, Str] = {PATH: "/bin"}
assert unix.exec(unusable) is Err(_)
assert unix.exec_env(unusable, environment) is Err(_)
let unread = bytes.concat([b"0123456789abcdef" for _ in range(0, 65536)])
let _ = process.capture(process.command_argv("true", ["true"], stdin: unread))
print "survived"
""",
    env: {UNUSABLE: unusable},
  )?
  assert output.stdout == "survived\n", output.stderr
}

test test_signal_actions_survive_exec { |ctx|
  let output = test.run_xsh(
    ctx,
    """
assert process.signal_action("USR1")? == "default"
process.set_signal_action("USR1", "ignore")?
assert process.signal_action("USR1")? == "ignore"
process.set_signal_action("USR1", "default")?
assert process.signal_action("USR1")? == "default"
test_invalid_action()
process.set_signal_action("USR2", "ignore")?
unix.exec(process.command_argv("sh", ["sh", "-c", "kill -USR2 $$; echo survived"]))?

proc test_invalid_action() [io] {
  match process.set_signal_action("USR1", "catch") {
    Err(failure) => print f"action={failure.errno ?? -1}"
    Ok(_) => print "accepted"
  }
  match process.set_signal_action("KILL", "ignore") {
    Err(failure) => print f"kill={failure.errno ?? -1}"
    Ok(_) => print "accepted"
  }
}
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "action=-1\nkill=22\nsurvived\n"
}

test test_flush_stdout_reports_a_closed_pipe_unless_sigpipe_is_default { |ctx|
  let root = test.temp_dir(ctx, name: "flush")?
  let body = """io.write_stdout_bytes(bytes.zero(1000000)?)
match io.flush_stdout() {
  Err(failure) => {
    if failure.errno == 32 { exit 41 }
    exit 40
  }
  Ok(_) => { exit 0 }
}
"""
  fp"{root}/plain.xsh".write(body)
  fp"{root}/default.xsh".write("process.set_signal_action(\"PIPE\", \"default\")?\n" + body)
  let pipeline = """{ "$0" "$1"; echo "status=$?" >&2; } | head -c1 >/dev/null"""
  let output = test.run_xsh(
    ctx,
    r"""
let dir = e"WRITER_DIR"?
let pipeline = e"PIPELINE"?
let xsh = applet.current_exe()?
for name in ["plain", "default"] {
  let script = fp"{dir}/{name}.xsh"
  let captured = run.capture --text sh -c $pipeline $xsh $script ?
  print f"{name} {captured.stderr.trim()}"
}
""",
    env: {WRITER_DIR: root, PIPELINE: pipeline},
  )?
  assert output.success, output.stderr
  assert output.stdout == "plain status=41\ndefault status=141\n"
}

# The runtime ignores SIGPIPE for its own writes, so the real disposition says
# nothing about the caller. signal_action reports the one the process was
# started with, and run and exec hand exactly that to their children.
test test_sigpipe_action_is_the_one_the_process_started_with { |ctx|
  let root = test.temp_dir(ctx, name: "sigpipe-action")?
  fp"{root}/report.xsh".write("print process.signal_action(\"PIPE\")?\n")
  fp"{root}/exec.xsh".write("""let xsh = applet.current_exe()?
unix.exec(process.command_argv(xsh, [xsh.display(), e"REPORT"?]))?
""")
  let output = test.run_xsh(
    ctx,
    r"""
let dir = e"REPORT_DIR"?
let xsh = applet.current_exe()?
let report = fp"{dir}/report.xsh"
let exec_report = fp"{dir}/exec.xsh"
for action in ["default", "ignore"] {
  process.set_signal_action("PIPE", action)?
  assert process.signal_action("PIPE")? == action
  let ran = run.capture --text $xsh $report ?
  let execed = run.capture --text $xsh $exec_report ?
  print f"{action} run={ran.stdout.trim()} exec={execed.stdout.trim()}"
}
""",
    env: {REPORT_DIR: root, REPORT: f"{root}/report.xsh"},
  )?
  assert output.success, output.stderr
  assert output.stdout == "default run=default exec=default\nignore run=ignore exec=ignore\n"
}

test test_flush_stdout_is_a_no_op_for_captured_output {
  io.write_stdout("captured")
  io.flush_stdout()
}

test test_unix_exec_env_passes_bytes_values_through { |ctx|
  let result = test.expect(ctx, r"""let command = process.command_argv(p"/bin/sh", ["sh", "-c", "printf %s \"$RAW\" | od -An -tx1"])
let environment: Map[Str, Bytes] = {RAW: b"a\x80b"}
unix.exec_env(command, environment)?
""", status: 0)?
  assert result.stdout.fields() == ["61", "80", "62"]
}

test test_unix_exec_env_blocks_the_named_signals { |ctx|
  if ! p"/proc/self/status".exists() {
    test.skip("the host has no /proc/self/status")
  }

  let result = test.expect(ctx, r"""let command = process.command_argv(p"/bin/sh", ["sh", "-c", "grep SigBlk /proc/self/status"])
let environment: Map[Str, Str] = {}
unix.exec_env(command, environment, block_signals: ["USR1", "SIGTERM"])?
""", status: 0)?
  # USR1 is signal 10 and TERM is 15: bits 9 and 14 of the mask.
  assert result.stdout.trim() == "SigBlk:\t0000000000004200", result.stdout

  let unnamed = test.expect(ctx, r"""let command = process.command_argv(p"/bin/sh", ["sh", "-c", "grep SigBlk /proc/self/status"])
let environment: Map[Str, Str] = {}
unix.exec_env(command, environment)?
""", status: 0)?
  assert unnamed.stdout.trim() == "SigBlk:\t0000000000000000", unnamed.stdout
}

test test_spawn_places_a_child_in_the_requested_session_and_group {
  let own_session = process.session_id()?
  let own_group = process.group_id()?

  let shared = spawn process.command_argv("sleep", ["sleep", "30"], same_group: true)?
  assert process.session_id(shared.pid)? == own_session
  assert process.group_id(shared.pid)? == own_group
  shared.cancel(signal: "KILL", kill_after: 0ms)

  let grouped = spawn process.command_argv("sleep", ["sleep", "30"])?
  assert process.session_id(grouped.pid)? == own_session
  assert process.group_id(grouped.pid)? == grouped.pid
  assert grouped.pid != own_group
  grouped.cancel(signal: "KILL", kill_after: 0ms)

  let leader = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
  assert process.session_id(leader.pid)? == leader.pid
  assert process.group_id(leader.pid)? == leader.pid
  assert leader.pid != own_session and leader.pid != own_group
  leader.cancel(signal: "KILL", kill_after: 0ms)
}

test test_kill_group_on_a_new_session_reaches_its_descendants { |ctx|
  let root = test.temp_dir(ctx, name: "session-descendants")?
  let held = fp"{root}/held"
  let ready = fp"{root}/ready"
  fs.mkfifo(held, 0o600)
  fs.mkfifo(ready, 0o600)
  let reader = unix.open_fd(held, nonblock: true)?
  defer { let _ = unix.close_fd(reader) }
  # The shell and the sleep it starts both hold the write end, so end of file
  # means neither is left.
  let script = "exec 3>\"$1\"; sleep 30 & echo > \"$2\"; wait"
  let leader = spawn process.command_argv("sh", ["sh", "-c", script, "sh", held, ready], new_session: true)?
  assert ready.read_bytes()? == b"\n"

  process.kill_group(leader.pid, "TERM")
  let status = wait leader?
  assert status.signal_number()? == 15
  assert ! unix.poll_fds([{fd: reader, events: ["readable"]}], timeout: 10s)?.is_empty()
  assert unix.read_fd(reader, 16)?.is_empty()
}

test test_a_new_session_child_is_owned_by_its_handle_and_scope { |ctx|
  let leader = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
  assert leader.detached == false
  let pid = leader.pid
  leader.cancel(kill_after: 0ms)
  test.error_kind(process.kill(pid, signal: "0"), "process-missing")

  let root = test.temp_dir(ctx, name: "session-owner")?
  let source = r"""proc scoped(pid_file: Path) [process, fs, error] -> Result[Unit] {
  let child = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
  pid_file.write(f"{child.pid}")
  Ok()
}

on USR1 [process, fs, error] {
  exit 7
}

let dropped = fp"ROOT/dropped"
scoped(dropped)?
let gone = process.kill(dropped.read_text()?.parse_int()?, signal: "0")
print ${gone is Err(_)}

let held = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
fp"ROOT/hook".write(f"{held.pid}")
process.kill(process.current_pid()?, signal: "USR1")
time.sleep(10s)?
"""
  test.expect(ctx, source.replace("ROOT", with: root.display()), status: 7, stdout: ["true\n"])?
  let hooked = fp"{root}/hook".read_text()?.parse_int()?
  test.error_kind(process.kill(hooked, signal: "0"), "process-missing")
}

# A child starts with these signals at their default actions even when the
# script ignores them. `ignore_hup` keeps a hangup from reaching it, and SIGPIPE
# follows the action the script holds.
test test_spawned_children_start_with_default_dispositions { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""
process.set_rlimit("core", soft: 0)?
for name in ["HUP", "INT", "QUIT", "TERM", "PIPE"] {
  process.set_signal_action(name, "ignore")?
}

# `sleep` is signaled itself because a shell may ignore SIGQUIT on its own. A
# spawn returns once the child has exec'd, so the signal meets its final actions.
for name in ["HUP", "INT", "QUIT", "TERM"] {
  let child = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
  process.kill(child.pid, signal: name)
  let status = wait child?
  print f"ignored {name} {status.shell_code()?}"
}

let piped = spawn process.command_argv("sleep", ["sleep", "0.3"])?
process.kill(piped.pid, signal: "PIPE")
let kept = wait piped?
print f"ignored PIPE {kept.shell_code()?}"

let nohup = spawn process.command_argv("sleep", ["sleep", "0.3"], ignore_hup: true)?
process.kill(nohup.pid, signal: "HUP")
let survived = wait nohup?
print f"ignore_hup HUP {survived.shell_code()?}"

process.set_signal_action("PIPE", "default")?
let reset = spawn process.command_argv("sleep", ["sleep", "30"])?
process.kill(reset.pid, signal: "PIPE")
let broken = wait reset?
print f"default PIPE {broken.shell_code()?}"

let hangup = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
process.kill_group(hangup.pid, "HUP")
let hung_up = wait hangup?
print f"group HUP {hung_up.shell_code()?}"
""",
  )?
  assert output.success, output.stderr
  assert output.stdout == "ignored HUP 129\nignored INT 130\nignored QUIT 131\nignored TERM 143\nignored PIPE 0\nignore_hup HUP 0\ndefault PIPE 141\ngroup HUP 129\n"
}
