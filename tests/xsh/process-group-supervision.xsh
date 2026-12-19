# A supervisor starts a child in its own group, keeps its output and status, and
# ends the whole group with cancel even after the leader has exited.

proc alive(pid: Int) [process, error] -> Bool {
  return (process.list()? |> where .pid == pid and .status != "Z" |> count()) > 0
}

proc leader_script(root: Path) [fs, error] -> Path {
  let script = fp"{root}/leader.sh"
  script.write(r"""echo leader-started
(trap '' TERM; : > "$1/member.ready"; exec sleep 30) &
echo $! > "$1/member.pid"
trap 'exit 0' TERM
sleep 30 &
: > "$1/leader.ready"
wait
""")
  return script
}

test test_cancel_ends_a_term_ignoring_group_member_after_the_leader_exits { |ctx|
  let root = test.temp_dir(ctx, name: "group-straggler")?
  let script = leader_script(root)?
  let out = fp"{root}/out"
  let handle = spawn process.command_argv(
    "sh",
    ["sh", script.display(), root.display()],
    stdout: out,
    new_session: true,
  )?
  defer handle.cancel(signal: "KILL", kill_after: 0ms)
  wait until fp"{root}/leader.ready".exists() and fp"{root}/member.ready".exists() within 10s every 10ms
  let member = fp"{root}/member.pid".read_text()?.trim().parse_int()?
  defer { let _ = process.kill(member, signal: "KILL") }
  assert alive(member)?, "the member must be running before cancel"

  let started = time.now()
  handle.cancel(signal: "TERM", kill_after: 1s)?
  assert ! alive(member)?, "cancel must end a member that ignores TERM"
  assert time.now() - started < 8000, "cancel must return soon after kill_after"
  assert out.read_text()? == "leader-started\n"
}

test test_cancel_does_not_wait_for_kill_after_when_the_group_exits_on_term { |ctx|
  let root = test.temp_dir(ctx, name: "group-prompt")?
  let ready = fp"{root}/ready"
  let handle = spawn process.command_argv(
    "sh",
    ["sh", "-c", r"sleep 30 & : > $1; wait", "sh", ready.display()],
    new_session: true,
  )?
  defer handle.cancel(signal: "KILL", kill_after: 0ms)
  wait until ready.exists() within 10s every 10ms

  let started = time.now()
  handle.cancel(signal: "TERM", kill_after: 20s)?
  assert time.now() - started < 5000, "a group that exits on TERM must not wait for kill_after"
}

test test_a_supervisor_keeps_child_output_and_the_exit_status { |ctx|
  let source = r"""let child = spawn process.command_argv("sh", ["sh", "-c", "echo from-child; echo from-stderr >&2; exit 4"], new_session: true)?
let status = wait child?
print f"status={status.shell_code()?}"
"""
  let output = test.expect(ctx, source, status: 0, stdout: ["from-child\n", "status=4"], stderr: ["from-stderr"])?
  assert output.stdout == "from-child\nstatus=4\n", output.stdout
}

test test_group_id_names_the_group_a_handle_leads {
  let leader = spawn process.command_argv("sleep", ["sleep", "30"], new_session: true)?
  defer leader.cancel(signal: "KILL", kill_after: 0ms)
  assert leader.group_id == leader.pid
  assert process.group_id(leader.pid)? == leader.group_id.require(Int)?

  let shared = spawn process.command_argv("sleep", ["sleep", "30"], same_group: true)?
  defer shared.cancel(signal: "KILL", kill_after: 0ms)
  assert shared.group_id == null
}

test test_cancelling_a_handle_without_its_own_group_leaves_the_caller_group_alone { |ctx|
  let root = test.temp_dir(ctx, name: "group-shared")?
  let program = fp"{root}/shared.xsh"
  program.write(r"""let bystander = spawn process.command_argv("sleep", ["sleep", "30"], same_group: true)?
let shared = spawn process.command_argv("sleep", ["sleep", "30"], same_group: true)?
shared.cancel(signal: "TERM", kill_after: 100ms)?
print f"bystander_alive={process.kill(bystander.pid, signal: "0") is Ok(_)}"
bystander.cancel(signal: "KILL", kill_after: 0ms)?
print "finished"
""")
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let runner = spawn process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, program],
    stdout: out,
    stderr: err,
    new_session: true,
  )?
  defer runner.cancel(signal: "KILL", kill_after: 0ms)
  let finished = process.wait_timeout([runner], 30s)?
  if let done = finished {
    assert done.status.shell_code()? == 0, err.read_text()?
  } else {
    test.fail("the supervisor program did not finish")
  }

  assert out.read_text()? == "bystander_alive=true\nfinished\n", out.read_text()?
}
