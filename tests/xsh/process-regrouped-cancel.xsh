const REGROUPED_CANCEL_PRODUCER = r"""let pid = process.current_pid()?
let parent_group = process.group_id(process.parent_pid()?)?
assert process.group_id(pid)? != parent_group
if args[0] == "regroup" {
  process.set_group_id(pid, parent_group)
  assert process.group_id(pid)? == parent_group
}
let handled = fp"{args[3]}.term"
on TERM [fs, process, error] {
  handled.write("TERM\n")
  exit 17
}
if args[1] == "ignore" { process.set_signal_action("TERM", "ignore")? }
fp"{args[2]}".write(f"{pid}\n")
time.sleep(1500ms)
fp"{args[3]}".write("survived cancellation\n")
"""

const REGROUPED_CANCEL_ARGUMENTS = r"""let xsh = args[0]
let producer = args[1]
let mode = args[2]
let behavior = args[3]
let ready = args[4]
let survived = args[5]
"""

const REGROUPED_CANCEL_MANAGED = r"""let xsh = args[0]
let producer = args[1]
let mode = args[2]
let behavior = args[3]
let ready = Path(args[4])
let survived = Path(args[5])
let child = spawn run $xsh $producer -- $mode $behavior $ready $survived ?
wait until ready.exists() within 4s every 10ms
child.cancel(signal: "TERM", kill_after: 300ms)
assert !survived.exists()?, f"{mode}/{behavior} child survived cancellation"
assert fp"{survived}.term".exists()? == (behavior == "default")
"""

test test_managed_cancel_stops_a_regrouped_child { |ctx|
  let root = test.temp_dir(ctx, name: "managed-regrouped-cancel")?
  let producer = fp"{root}/producer.xsh"
  let runner = fp"{root}/runner.xsh"
  producer.write(REGROUPED_CANCEL_PRODUCER)
  runner.write(REGROUPED_CANCEL_MANAGED)
  for mode in ["own-group", "regroup"] {
    for behavior in ["default", "ignore"] {
      let ready = fp"{root}/{mode}-{behavior}-ready"
      let survived = fp"{root}/{mode}-{behavior}-survived"
      let stderr = fp"{root}/{mode}-{behavior}-stderr"
      let xsh = ctx.xsh_bin
      let child = spawn process.command_argv(
        xsh, [xsh, runner, "--", xsh, producer, mode, behavior, ready, survived],
        new_session: true, stderr:,
      )?
      let status = wait child?
      assert status.exited_with(0), stderr.read_text()?
      assert stderr.read_text()? == ""
      let pid = ready.read_text()?.trim() as Int
      test.error_kind(process.kill(pid, signal: "0"), "process-missing")
    }
  }
}

proc assert_cancellation_stops_child(ctx: TestContext, name: Str, form: Str) [fs, process, env, time, error, io] {
  let root = test.temp_dir(ctx, name: f"{name}-regrouped-cancel")?
  let producer = fp"{root}/producer.xsh"
  let runner = fp"{root}/runner.xsh"
  producer.write(REGROUPED_CANCEL_PRODUCER)
  runner.write(f"{REGROUPED_CANCEL_ARGUMENTS}{form}\n")
  for mode in ["own-group", "regroup"] {
    for behavior in ["default", "ignore"] {
      let ready = fp"{root}/{mode}-{behavior}-ready"
      let survived = fp"{root}/{mode}-{behavior}-survived"
      let stderr = fp"{root}/{mode}-{behavior}-stderr"
      let xsh = ctx.xsh_bin
      let child = spawn process.command_argv(
        xsh, [xsh, runner, "--", xsh, producer, mode, behavior, ready, survived],
        new_session: true, stderr:,
      )?
      wait until ready.exists() within 4s every 10ms
      process.kill(child.pid, signal: "TERM")
      assert (wait child?).exited_with(3), stderr.read_text()?
      assert "process work was canceled by signal 15" in stderr.read_text()?
      assert !survived.exists()?, f"{name} {mode}/{behavior} child survived cancellation"
      assert fp"{survived}.term".exists()? == (behavior == "default")
      let pid = ready.read_text()?.trim() as Int
      test.error_kind(process.kill(pid, signal: "0"), "process-missing")
    }
  }
}

test test_foreground_cancellation_stops_a_regrouped_child { |ctx|
  assert_cancellation_stops_child(ctx, "foreground", r"run $xsh $producer -- $mode $behavior $ready $survived")?
}

test test_pipeline_cancellation_stops_a_regrouped_first_stage { |ctx|
  assert_cancellation_stops_child(ctx, "pipeline-first", r"run $xsh $producer -- $mode $behavior $ready $survived | run cat")?
}

test test_pipeline_cancellation_stops_a_regrouped_last_stage { |ctx|
  assert_cancellation_stops_child(ctx, "pipeline-last", r"run sleep 5 | run $xsh $producer -- $mode $behavior $ready $survived")?
}

test test_pipeline_capture_cancellation_stops_a_regrouped_child { |ctx|
  assert_cancellation_stops_child(ctx, "pipeline-capture", r"""let output = run.text $xsh $producer -- $mode $behavior $ready $survived | run cat
print $output""")?
}

test test_stream_cancellation_stops_a_regrouped_child { |ctx|
  assert_cancellation_stops_child(ctx, "stream", r"for row in run.stream --text $xsh $producer -- $mode $behavior $ready $survived { print $row }")?
}

test test_timed_capture_cancellation_stops_a_regrouped_child { |ctx|
  assert_cancellation_stops_child(ctx, "timed-capture", r"""let output = run.text --timeout=10s $xsh $producer -- $mode $behavior $ready $survived
print $output""")?
}

test test_capture_cancellation_stops_a_regrouped_child { |ctx|
  assert_cancellation_stops_child(ctx, "capture", r"""let output = run.text $xsh $producer -- $mode $behavior $ready $survived
print $output""")?
}

test test_managed_wait_after_restoring_sigchld { |ctx|
  let root = test.temp_dir(ctx, name: "restore-sigchld")?
  let producer = fp"{root}/producer.xsh"
  producer.write(r"""let ready = Path(args[0])
let released = Path(args[1])
ready.write("ready\n")
wait until released.exists() within 4s every 10ms
exit 7
""")
  test.expect(ctx, r"""let xsh = args[0]
let source = args[1]
let ready = Path(args[2])
let released = Path(args[3])
let child = spawn run $xsh $source -- $ready $released ?
wait until ready.exists() within 4s every 10ms
process.set_signal_action("CHLD", "ignore")?
assert process.signal_action("CHLD")? == "ignore"
process.set_signal_action("CHLD", "default")?
assert process.signal_action("CHLD")? == "default"
released.write("exit now\n")
assert (wait child?).exited_with(7)
print "reaped-7"
""", status: 0, stdout: ["reaped-7"], args: [
    ctx.xsh_bin, producer, fp"{root}/ready", fp"{root}/released",
  ])?
}

test test_managed_deadline_stops_a_regrouped_child { |ctx|
  let root = test.temp_dir(ctx, name: "deadline-regrouped-cancel")?
  let producer = fp"{root}/producer.xsh"
  producer.write(REGROUPED_CANCEL_PRODUCER)
  for mode in ["own-group", "regroup"] {
    let ready = fp"{root}/{mode}-ready"
    let survived = fp"{root}/{mode}-survived"
    test.expect(ctx, r"""let xsh = args[0]
let source = args[1]
let mode = args[2]
let ready = Path(args[3])
let survived = Path(args[4])
let outcome = try run --timeout=500ms $xsh $source -- $mode default $ready $survived
if let Err(failure) = outcome {
  assert failure is ProcessError.Timeout, failure.message
} else {
  assert false, "expected process timeout"
}
assert ready.exists()?
assert !survived.exists()?, f"{mode} child survived deadline"
print "deadline stopped child"
""", status: 0, stdout: ["deadline stopped child"], args: [
      ctx.xsh_bin, producer, mode, ready, survived,
    ])?
    let pid = ready.read_text()?.trim() as Int
    wait until process.kill(pid, signal: "0") is Err(_) within 4s every 10ms
    test.error_kind(process.kill(pid, signal: "0"), "process-missing")
  }
}

test test_pipeline_deadline_stops_a_regrouped_child { |ctx|
  let root = test.temp_dir(ctx, name: "pipeline-deadline-regrouped-cancel")?
  let producer = fp"{root}/producer.xsh"
  producer.write(REGROUPED_CANCEL_PRODUCER)
  for mode in ["own-group", "regroup"] {
    let ready = fp"{root}/{mode}-ready"
    let survived = fp"{root}/{mode}-survived"
    test.expect(ctx, r"""let xsh = args[0]
let source = args[1]
let mode = args[2]
let ready = Path(args[3])
let survived = Path(args[4])
let outcome = try run --timeout=500ms $xsh $source -- $mode default $ready $survived | run cat
if let Err(failure) = outcome {
  assert failure is ProcessError.Timeout, failure.message
} else {
  assert false, "expected process timeout"
}
assert ready.exists()?
assert !survived.exists()?, f"{mode} child survived deadline"
print "deadline stopped child"
""", status: 0, stdout: ["deadline stopped child"], args: [
      ctx.xsh_bin, producer, mode, ready, survived,
    ])?
    let pid = ready.read_text()?.trim() as Int
    wait until process.kill(pid, signal: "0") is Err(_) within 4s every 10ms
    test.error_kind(process.kill(pid, signal: "0"), "process-missing")
  }
}
