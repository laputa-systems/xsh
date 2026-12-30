# Signal hooks (`on NAME [effects] { ... }`) in scripts that signal themselves:
# a child the script started sends the signal to its parent, so each script
# decides when the signal arrives.

test test_signal_hook_preserves_inherited_ignored_hup { |ctx|
  let root = test.temp_dir(ctx, name: "signal-ignored-hup")?
  let script = fp"{root}/child.xsh"
  let stdout = fp"{root}/stdout"
  script.write(r"""on HUP [process] {
  exit 129
}

process.kill(process.current_pid()?, signal: "HUP")?
print "after"
""")
  let child = process.run(process.command_argv(
    "sh", ["sh", "-c", r"""trap '' HUP; exec "$@" """, "sh", ctx.xsh_bin, script],
    root, {}, b"", stdout,
  ))?
  assert child.shell_code()? == 0
  assert stdout.read_text()? == "after\n"
}

test test_signal_action_set_by_a_hook_applies_to_a_signal_sent_to_itself { |ctx|
  let root = test.temp_dir(ctx, name: "signal-self-action")?
  let script = fp"{root}/child.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for signal in ["INT", "TERM", "USR1"] {
    for action in ["default", "ignore"] {
      script.write(f"""on {signal} [process, error] {{
  process.set_signal_action("{signal}", "{action}")?
  print "hook"
  process.kill(process.current_pid()?, signal: "{signal}")?
  print "ignored"
  exit 7
}}

process.kill(process.current_pid()?, signal: "{signal}")?
print "after"
""")
      let child = process.run(process.command_argv(ctx.xsh_bin, [f"{ctx.xsh_bin}", f"{script}"], root, {}, b"", stdout, stderr))?
      if action == "default" {
        assert child.signal_number()? == process.signal(signal)?.number
        assert stdout.read_text()? == "hook\n"
      } else {
        assert child.exit_code()? == 7
        assert stdout.read_text()? == "hook\nignored\n"
      }
      assert stderr.read_text()? == ""
    }
  }
}

test test_signal_hook_exit_sets_the_script_status { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [process] {
  print "hook"
  exit 0
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
""",
    status: 0,
  )?
  assert output.stdout == "hook\n"
}

test test_signal_hook_exit_sets_the_byte_pipeline_status { |ctx|
  for signal in ["INT", "QUIT"] {
    let command = f"""sh -c r"kill -{signal} $PPID; exec sleep 2" """
    let forms = [
      f"run {command}",
      f"let _ = run.text sleep 2 | run {command}",
      f"run sleep 2 | run {command}",
    ]
    for form in forms {
      let output = test.expect(
        ctx,
        f"""on {signal} [process] {{
  print "hook"
  exit 9
}}
{form}
print "after"
""",
        status: 9,
        name: f"hook-{signal}",
      )?
      assert output.stdout == "hook\n"
      assert output.stderr == ""
    }
  }
}

test test_signal_hook_without_exit_ends_with_the_signal_status { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [] {
  print "hook"
}

run sh -c r"kill -USR1 $PPID; sleep 1"
print "after"
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n"
}

test test_startup_signal_skips_main_before_its_captured_global_is_initialized { |ctx|
  let root = test.temp_dir(ctx, name: "signal-before-main")?
  let ready = fp"{root}/ready"
  let child_script = fp"{root}/child.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  child_script.write(
    """on TERM [process] {
  exit 143
}

let _ = match process.run(process.command_argv(
  "sh",
  ["sh", "-c", "printf ready > \\u{22}$1\\u{22}; while :; do sleep 1; done", "sh", Path(args[0])],
)) {
  Err(is Canceled) => 0
  Err(problem) => {
    test.fail(f"unexpected startup process error: {problem.message}")?
    0
  }
  Ok(_) => 0
}
let late_captured_global = "initialized"

proc main(...argv: List[Str]) [fs, process, env, error, io, time] {
  print $late_captured_global
}
""",
  )

  let xsh = fp"{env.get_or("XSH_TEST_XSH_BIN", ctx.xsh_bin.display())?}"
  let command = process.command_argv(
    xsh,
    [xsh, child_script, ready],
    root,
    {},
    b"",
    stdout,
    stderr,
  )
  let handle = spawn command?
  defer {
    if let Ok(_) = process.kill(handle.pid, signal: "0") {
      handle.cancel(signal: "KILL", kill_after: 0ms)
    }
  }

  let started = time.now()
  while ! ready.exists() {
    if time.now() - started > 2000 {
      let errors = stderr.read_text()?
      test.fail(f"startup barrier was not reached: {errors}")
    }
    time.sleep(10ms)
  }

  process.kill(handle.pid, signal: "TERM")
  let finished = process.wait_timeout([handle], 2s)?
  let output = stdout.read_text()?
  let errors = stderr.read_text()?
  if let child = finished {
    let status = child.status.shell_code()?
    assert status == 143, f"expected TERM status 143, got {status}: stdout={output}, stderr={errors}"
  } else {
    test.fail("startup-signal child did not stop")
  }

  assert output == ""
  assert ! ("unknown captured name" in errors), errors
}

test test_signal_hook_trace_records_the_shutdown_path { |ctx|
  let traced = test.run_xsht_trace(
    ctx,
    r"""on USR1 [process] {
  exit 0
}

run sh -c r"kill -USR1 $PPID; sleep 1"
""",
    ["--trace", "--raw"],
  )?
  assert traced.status == 0, traced.stderr
  for kind in ["kind=signal.received", "kind=signal.hook.enter", "kind=signal.hook.exit", "kind=signal.forward"] {
    assert kind in traced.stderr, traced.stderr
  }
}

test test_signal_repeated_during_its_hook_escalates_once { |ctx|
  let traced = test.run_xsht_trace(
    ctx,
    r"""on USR1 [process, time, error] {
  let _hook_sender = process.spawn(process.command_argv("sh", ["sh", "-c", r"sleep 0.05; kill -USR1 $PPID"]))?
  time.sleep(1s)?
  exit 0
}

let _outer_sender = process.spawn(process.command_argv("sh", ["sh", "-c", r"sleep 0.05; kill -USR1 $PPID"]))?
time.sleep(5s)?
""",
    ["--trace", "--raw"],
  )?
  assert traced.status == 128 + process.signal("USR1")?.number, traced.stderr
  assert "kind=signal.received" in traced.stderr, traced.stderr
  assert "kind=signal.escalate" in traced.stderr, traced.stderr
  assert traced.stderr.split("kind=signal.hook.enter").len() == 2, traced.stderr
  assert traced.stderr.split("signal USR1 escalated cleanup after USR1").len() == 2, traced.stderr
}

test test_signal_hook_interrupts_time_sleep_promptly { |ctx|
  let started = time.now()
  let output = test.expect(
    ctx,
    r"""on USR1 [process] {
  print "hook"
  exit 0
}

let _sender = process.spawn(process.command_argv("sh", ["sh", "-c", r"sleep 0.05; kill -USR1 $PPID"]))?
time.sleep(5s)?
print "after"
""",
    status: 0,
  )?
  assert time.now() - started < 2000, "sleep did not observe the signal promptly"
  assert output.stdout == "hook\n"
}

test test_signal_hook_can_write_environment_from_a_parallel_stream_parent_checkpoint { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [env, process] {
  e"XSH_HOOK_TEST" = "handled"
  print "hook"
  exit 0
}

let _sender = process.spawn(process.command_argv("sh", ["sh", "-c", r"sleep 0.05; kill -USR1 $PPID"]))?
let values = [1, 2, 3] |> par-map(jobs: 2) { |value|
  time.sleep(1s)?
  value
}
print "after"
""",
    status: 0,
  )?
  assert output.stdout == "hook\n"
}

test test_signal_hook_local_defers_run_at_hook_exit { |ctx|
  let root = test.temp_dir(ctx, name: "hook-defer")?
  let marker = fp"{root}/marker"
  test.expect(
    ctx,
    r"""let marker = Path(args[0])

on USR1 [process, fs, error] {
  defer marker.write("defer")?
  exit 0
}

run sh -c r"kill -USR1 $PPID; sleep 1"
""",
    status: 0,
    args: [marker],
  )?
  assert marker.read_text()? == "defer"
}

test test_signal_hook_runs_during_an_outer_defer_and_cleanup_resumes { |ctx|
  let root = test.temp_dir(ctx, name: "hook-outer-defer")?
  let hook_marker = fp"{root}/hook"
  let cleanup_marker = fp"{root}/cleanup"
  test.expect(
    ctx,
    r"""let hook_marker = Path(args[0])
let cleanup_marker = Path(args[1])

on USR1 [process, fs, error] {
  hook_marker.write("hook")?
  exit 0
}

defer cleanup_marker.write("cleanup")?
defer {
  var waits = 0
  while !hook_marker.exists() and waits < 2000 {
    time.sleep(10ms)?
    waits += 1
  }
}
let _sender = process.spawn(process.command_argv("sh", ["sh", "-c", r"sleep 0.05; kill -USR1 $PPID"]))?
""",
    status: 0,
    args: [hook_marker, cleanup_marker],
  )?
  assert hook_marker.read_text()? == "hook"
  assert cleanup_marker.read_text()? == "cleanup"
}

test test_nonforced_signal_exit_runs_outer_cleanup_without_abort_error { |ctx|
  let root = test.temp_dir(ctx, name: "hook-nonforced-exit-cleanup")?
  let marker = fp"{root}/cleanup"
  let output = test.expect(
    ctx,
    r"""let marker = Path(args[0])

on USR1 [process] {
  exit 130
}

defer {
  if true {
    marker.write("cleanup")?
  }
}
run sh -c r"kill -USR1 $PPID; sleep 1"
""",
    status: 130,
    args: [marker],
  )?
  assert marker.read_text()? == "cleanup"
  assert output.stderr.is_empty(), output.stderr
}

test test_signal_hook_process_work_ignores_the_primary_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [process, error] {
  run sh -c "printf hook"
  exit 0
}

run sh -c r"kill -USR1 $PPID; sleep 1"
""",
    status: 0,
  )?
  assert output.stdout == "hook"
}

test test_signal_hook_pre_cancel_forwards_to_the_active_child_before_the_hook_finishes { |ctx|
  let root = test.temp_dir(ctx, name: "hook-pre-cancel")?
  let marker = fp"{root}/forwarded"
  test.expect(
    ctx,
    r"""let marker = Path(args[0])

on USR1 --pre-cancel=0ms [process, time, error] {
  time.sleep(300ms)?
  exit 0
}

let command = process.command_argv("sh", ["sh", "-c", r"trap 'printf forwarded > $1; exit 0' USR1; kill -USR1 $PPID; while :; do sleep 1; done", "sh", marker.display()])
let _ = process.run(command)?
""",
    status: 0,
    args: [marker],
  )?
  assert marker.read_text()? == "forwarded"
}

test test_signal_hook_exit_status_survives_time_measure_child_cancellation { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [process] {
  exit 0
}

let command = process.command_argv("sh", ["sh", "-c", r"kill -USR1 $PPID; sleep 1"])
let _ = time.measure(command)?
print "after"
""",
    status: 0,
  )?
  assert output.stdout == ""
}

test test_signal_hook_failure_does_not_orphan_active_child_processes { |ctx|
  let root = test.temp_dir(ctx, name: "hook-failure")?
  let leaked = fp"{root}/leaked"
  test.expect(
    ctx,
    r"""let leaked = Path(args[0])

error HookFailed = failed(message: Str)

on USR1 [error] {
  Err(HookFailed.failed(message: "boom"))?
}

run sh -c r"trap '' USR1; (sleep 2; printf leaked > $1) & kill -USR1 $PPID; wait" sh (leaked.display())
""",
    status: 3,
    args: [leaked],
  )?
  # The grandchild would write the marker two seconds after the signal.
  time.sleep(2300ms)
  assert ! leaked.exists()?
}

# A hook that fails ends the script with 3 and a traceback, also when the
# statement it interrupted takes the error as a value instead of failing.
test test_signal_hook_failure_kept_as_a_value_still_ends_the_script { |ctx|
  let fails = """on TERM [fs, error] {
  print "hook"
  let _ = p"/nonexistent/hook".read_text()?
}
"""
  let fails_in_its_defer = """on TERM [fs, error] {
  defer { let _ = p"/nonexistent/hook".read_text()? }
  print "hook"
}
"""
  let outlasts_the_deadline = """on TERM [time, error] {
  print "hook"
  time.sleep(10s)
  print "hook end"
}
"""
  let sender = r"""let h = spawn run sh -c r"sleep 0.2; kill -TERM $PPID; exec sleep 5" ?
"""
  let signal_self = """process.kill(process.current_pid()?, signal: "TERM")?"""
  let cases = [
    {name: "wait", hook: fails, setup: sender, statement: "let r = wait h", message: "/nonexistent/hook"},
    {name: "wait-defer", hook: fails_in_its_defer, setup: sender, statement: "let r = wait h", message: "/nonexistent/hook"},
    {
      name: "within", hook: outlasts_the_deadline, setup: "",
      statement: f"let r = within 300ms {{\n  {signal_self}\n  time.sleep(10s)\n}}",
      message: "within",
    },
    {
      name: "try-defer", hook: fails_in_its_defer, setup: "",
      statement: f"let r = try {{\n  {signal_self}\n  time.sleep(10s)\n}}",
      message: "/nonexistent/hook",
    },
  ]
  for case in cases {
    let {name, hook, setup, statement, message} = case
    let forms = [
      {place: "top", script: f"""{setup}{statement}
print "after"
"""},
      {place: "proc", script: f"""proc stage() [process, fs, error, io, time] -> Result[Int] {{
{setup}{statement}
print "after"
Ok(1)
}}
let staged = stage()
print "after"
"""},
      {place: "main", script: f"""proc main() [process, fs, error, io, time] {{
{setup}{statement}
print "after"
}}
"""},
    ]
    for form in forms {
      let output = test.expect(
        ctx,
        f"""{hook}
errdefer {{ print "cleanup" }}
{form.script}""",
        status: 3,
        name: f"hook-failure-{name}-{form.place}",
      )?
      assert output.stdout == "hook\ncleanup\n", f"{name} {form.place}: {output.stdout}"
      assert message in output.stderr, f"{name} {form.place}: {output.stderr}"
    }
  }
}

# After a decided success the same failure makes the script a failed one: it
# ends with 3, and the errdefer actions cleanup has not passed yet run.
test test_signal_hook_failure_kept_as_a_value_in_cleanup_fails_the_script { |ctx|
  let hook = """on TERM [time, error] {
  print "hook"
  time.sleep(10s)
}
"""
  let action = """defer {
  let r = within 300ms {
    process.kill(process.current_pid()?, signal: "TERM")?
    time.sleep(10s)
  }
}
"""
  let forms = [
    {place: "top", script: f"""{hook}
errdefer {{ print "undo" }}
{action}
print "body"
"""},
    {place: "exit", script: f"""{hook}
errdefer {{ print "undo" }}
{action}
print "body"
exit 0
"""},
    {place: "main", script: f"""{hook}
proc main() [process, error, io, time] {{
  errdefer {{ print "undo" }}
  {action}
  print "body"
}}
"""},
    {place: "exit-in-main", script: f"""{hook}
proc main() [process, error, io, time] {{
  errdefer {{ print "undo" }}
  if true {{
    {action}
    print "body"
    exit 0
  }}
}}
"""},
  ]
  for form in forms {
    let output = test.expect(ctx, form.script, status: 3, name: f"hook-failure-cleanup-{form.place}")?
    assert output.stdout == "body\nhook\nundo\n", f"{form.place}: {output.stdout}"
    assert "300ms" in output.stderr, f"{form.place}: {output.stderr}"
  }
}

# The report names the hook's own failure, not an `Err` the hook handled before,
# and appears once when cleanup has already reported it.
test test_signal_hook_failure_is_reported_once_and_as_itself { |ctx|
  let handled = test.expect(
    ctx,
    r"""error Early = Handled(message: Str)
pure other() -> Result[Int] {
  Err(Early.Handled(message: "handled earlier"))
}
on TERM [error] {
  let items = [1]
  let _ = {first: other(), second: items[5]}
}

let h = spawn run sh -c r"sleep 0.2; kill -TERM $PPID; exec sleep 5" ?
let r = wait h
""",
    status: 3,
    name: "hook-failure-after-handled",
  )?
  assert "list index" in handled.stderr, handled.stderr
  assert "handled earlier" not in handled.stderr, handled.stderr

  let reported = test.expect(
    ctx,
    """on TERM [fs, error] {
  let _ = p"/nonexistent/hook".read_text()?
}

proc main() [process, error, io, time] {
  let r = try {
    defer {
      process.kill(process.current_pid()?, signal: "TERM")?
      time.sleep(10s)
    }
    run false
  }
  print "after"
}
""",
    status: 3,
    name: "hook-failure-reported-by-cleanup",
  )?
  assert reported.stderr.split("os error 2").len() == 2, reported.stderr
}

# A shell without job control starts a background command that ignores INT and
# QUIT, so the forwarded signal ends the shell and leaves its child. `run_xsh`
# waits until the captured output closes, so the child gives up its share of it:
# a survivor is then seen here and does not end on its own first.
test test_an_interrupted_command_leaves_no_child_that_ignores_the_signal { |ctx|
  let root = test.temp_dir(ctx, name: "interrupted-command")?
  let pid_file = fp"{root}/pid"
  let command = r"""run sh -c r"sleep 60 >/dev/null 2>&1 & echo $! > $1; kill -$2 $PPID; wait" sh (pid_file) (signal)"""
  let piped = r"""run sh -c r"sleep 60 2>/dev/null & echo $! > $1; kill -$2 $PPID; wait" sh (pid_file) (signal) | run cat"""
  let cases = [
    {signal: "INT", hooked: false},
    {signal: "INT", hooked: true},
    {signal: "QUIT", hooked: true},
  ]
  for form in [command, piped] {
    for item in cases {
      for round in range(3) {
        let label = f"{item.signal} hooked={item.hooked} round {round}: {form}"
        let hook = if item.hooked { f"on {item.signal} [process] {{\n  exit 9\n}}\n" } else { "" }
        let values = f"let pid_file = \"{pid_file}\"\nlet signal = \"{item.signal}\"\n"
        let ran = test.run_xsh(ctx, source: f"{values}{hook}{form}\n")?
        assert ran.status != 0, label
        let child = pid_file.read_text()?.trim() as Int
        # The kernel lists a killed process as running for a moment more.
        var survived = true
        for _ in range(200) {
          survived = (process.list()? |> where .pid == child and .status != "Z" |> count()) > 0
          break unless survived
          time.sleep(10ms)
        }
        if survived { let _ = process.kill(child, signal: "KILL") }
        assert ! survived, label
      }
    }
  }
}

test test_signal_recorded_while_its_hook_is_armed_takes_the_unhooked_path { |ctx|
  let root = test.temp_dir(ctx, name: "hook-arming")?
  let hook_marker = fp"{root}/hook"
  let continued = fp"{root}/continued"
  let gate = fp"{root}/gate"
  gate.mkdir()
  # The native-test seam holds arming after the TERM handler is installed and
  # writes `gate/ready`; the helper signals only then, so the signal is always
  # recorded inside the window instead of racing a wall-clock delay.
  let output = test.expect(
    ctx,
    f"""let hook_marker = Path(args[0])
let continued = Path(args[1])
let gate = Path(args[2])

let me = process.current_pid()?
let helper = ["sh", "-c", f"(until test -e {{gate.display()}}/ready; do test -d {{gate.display()}} || exit; sleep 0.01; done; kill -TERM {{me}}; touch {{gate.display()}}/release) >/dev/null 2>&1 &", "helper"]
let _origin = process.spawn(process.command_argv("sh", helper))?
on TERM [process, fs, error] {{
  hook_marker.touch()?
  exit 143
}}
continued.touch()?
time.sleep(300ms)
""",
    status: 3,
    args: [hook_marker, continued, gate],
    env: {XSH_INTERNAL_TEST_SIGNAL_HOOK_ARMING: gate},
    name: "armed-in-flight",
  )?
  assert ! hook_marker.exists()?, "the hook ran for a signal recorded before it was armed"
  assert ! continued.exists()?, "the signal recorded during arming was dropped"
  assert output.stdout == ""
}


proc wait_for_deferred_sleep_marker(marker: Path) {
  let started = time.now()
  while ! marker.exists() {
    if time.now() - started > 5000 {
      test.fail(f"deferred sleep barrier was not reached: {marker}")
    }
    time.sleep(10ms)
  }
}

test test_deferred_sleep_continues_after_one_signal_but_not_two { |ctx|
  for signals in range(3) {
    let root = test.temp_dir(ctx, name: f"deferred-sleep-{signals}")?
    let ready = fp"{root}/ready"
    let acknowledged = fp"{root}/acknowledged"
    let script = fp"{root}/child.xsh"
    let stdout = fp"{root}/stdout"
    let stderr = fp"{root}/stderr"
    script.write(r"""let ready = Path(args[0])
let acknowledged = Path(args[1])
on TERM [fs, error] {
  acknowledged.write("handled")
}
defer {
  ready.write("ready")
  time.sleep(2s)
  print "slept"
}
print "decided"
""")
    let command = process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script, ready, acknowledged],
      root,
      {},
      b"",
      stdout,
      stderr,
    )
    let handle = spawn command?
    defer {
      if let Ok(_) = process.kill(handle.pid, signal: "0") {
        handle.cancel(signal: "KILL", kill_after: 0ms)
      }
    }
    wait_for_deferred_sleep_marker(ready)
    if signals > 0 {
      process.kill(handle.pid, signal: "TERM")
      wait_for_deferred_sleep_marker(acknowledged)
      if signals == 2 { process.kill(handle.pid, signal: "TERM") }
    }
    guard let child = process.wait_timeout([handle], 5s)? else {
      return Err(error.failure("deferred sleep child did not exit"))
    }
    let output = stdout.read_text()?
    let errors = stderr.read_text()?
    let status = child.status.shell_code()?
    if signals == 2 {
      assert status == 3, f"expected escalation status 3, got {status}: stdout={output}, stderr={errors}"
      assert output == "decided\n", output
      assert errors == "signal TERM escalated cleanup after TERM\n", errors
    } else {
      assert status == 0, f"expected success, got {status}: {errors}"
      assert output == "decided\nslept\n", output
      assert errors == "", errors
    }
  }
}

test test_failure_cleanup_waits_for_one_signal_but_not_two { |ctx|
  let fixture = fp"{ctx.core_dir.parent()}/formal/Xsh/Host/SignalShutdown.lean".read_text()?
  let opening = fixture.split("r#\"")
  assert opening.len() == 2
  let closing = opening[1].split("\"#")
  assert closing.len() == 2
  let rows = closing[0].split("\n")
  assert rows.len() == 9 and rows[8] == ""
  for signal in ["INT", "TERM"] {
    for in_main in [false, true] {
      for ending_kind in ["success", "runtime", "propagated"] {
        let failure = ending_kind != "success"
        let trigger = if failure { "errdefer" } else { "defer" }
        let ending = match ending_kind {
          "success" => "print \"decided\"\n"
          "runtime" => "run false\n"
          else => if in_main { "return Err(error.failure(\"primary-failure\"))\n" } else { "let failed: Result[Unit] = Err(error.failure(\"primary-failure\"))\nfailed?\n" }
        }
        for count in [1, 2] {
          # The foreground command delivers the signals while its parent is
          # waiting for it. With one signal it must be allowed to finish.
          let wait_source = r"""run sh -c r"kill -$1 $PPID; sleep 0.3; if [ $2 = 2 ]; then kill -$1 $PPID; fi; sleep 0.3" sh SIGNAL COUNT
"""
          let body = trigger + " {\n" + wait_source.replace("SIGNAL", with: signal).replace("COUNT", with: f"{count}")
            + "print \"wait-complete\"\n}\n" + ending
          let signature = if ending_kind == "propagated" { "proc main() [process, error] -> Result[Unit] {\n" } else { "proc main() [process, error] {\n" }
          let source = if in_main { signature + body + "}\n" } else { body }
          for frames in [false, true] {
            let label = f"signal={signal} main={in_main} ending={ending_kind} count={count} frames={frames}"
            let xsh = ctx.xsh_bin
            let script = test.temp_file(ctx, name: "cleanup.xsh", contents: bytes.from_text(source))?
            let ran = if frames {
              run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
            } else {
              run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
            }
            let status = ran.status.shell_code()?
            let continued = ran.stdout.ends_with("wait-complete\n")
            let expected = (if failure { "" } else { "decided\n" })
              + (if continued { "wait-complete\n" } else { "" })
            assert ran.stdout == expected, f"{label}: stdout={ran.stdout} stderr={ran.stderr}"
            let model_ending = if failure { "failure" } else { "success" }
            let model_wait = if continued { "continued" } else { "interrupted" }
            assert f"{signal} {model_ending} {count} {model_wait} {status}" in rows, label
            if ending_kind == "runtime" {
              assert "`false` exited 1" in ran.stderr, f"{label}: {ran.stderr}"
            } else if ending_kind == "propagated" {
              if in_main and count == 2 {
                assert "canceled" in ran.stderr, f"{label}: {ran.stderr}"
              } else {
                assert "primary-failure" in ran.stderr, f"{label}: {ran.stderr}"
              }
            }
            if count == 1 {
              if failure {
                assert ! ("cleanup error" in ran.stderr), f"{label}: {ran.stderr}"
              } else {
                assert ran.stderr == "", f"{label}: {ran.stderr}"
              }
            }
          }
        }
      }
    }
  }
}

test test_failure_cleanup_preserves_earlier_signal_and_armed_hook { |ctx|
  for signal in ["INT", "TERM"] {
    let prior = r"""errdefer {
  run sleep 0.05
  print "errcleanup"
}
run sh -c r"kill -SIGNAL $PPID; sleep 2"
run false
""".replace("SIGNAL", with: signal)
    let hooked = r"""on SIGNAL [io] { print "hook" }
errdefer {
  run sh -c r"kill -SIGNAL $PPID; sleep 0.3"
  print "wait-complete"
}
run false
""".replace("SIGNAL", with: signal)
    for frames in [false, true] {
      for before in [false, true] {
        let source = if before { prior } else { hooked }
        let script = test.temp_file(ctx, name: "signal-cleanup.xsh", contents: bytes.from_text(source))?
        let xsh = ctx.xsh_bin
        let ran = if frames {
          run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
        } else {
          run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
        }
        assert ran.status.shell_code()? == 3, ran.stderr
        assert ! ("cleanup error" in ran.stderr), ran.stderr
        if before {
          assert ran.stdout == "errcleanup\n", ran.stdout
          assert "canceled" in ran.stderr, ran.stderr
          assert ! ("`false` exited 1" in ran.stderr), ran.stderr
        } else {
          assert ran.stdout == "hook\nwait-complete\n", ran.stdout
          assert "`false` exited 1" in ran.stderr, ran.stderr
        }
      }
    }
  }
}
