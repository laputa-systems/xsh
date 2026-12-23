# A hooked signal delivered while a pipeline runs. Each fixture sends the
# script its own USR1 from a stage callback expression when the callback sees
# item `at`; a hooked signal sent to the script itself is recorded before the
# send returns, so it is handled at the first poll after that callback. With no
# statement inside the callback, that poll is the pipeline's own. A par-map
# worker has no hooks, so its send is an ordinary signal the kernel delivers
# to another thread later; that fixture waits in a checkpoint for it. The hook
# starts shutdown (SPEC 12.2): the hook runs once, nothing after it prints, and
# the script exits with the hook's status. With `at` out of range the same
# program prints its exact result.

const HOOKED = r"""on USR1 [io] {
  print "hook"
}

let me = process.current_pid()?
let at = args[0] as Int

pure signal_for(i: Int, at: Int) -> Str {
  if i == at { "USR1" } else { "0" }
}

"""

const PIPELINES = [
  {
    name: "map with a callback, then count",
    body: r"""let n = range(1000) |> map { |i| i * 2 + 1 } |> where { |v| process.kill(me, signal: signal_for(v / 2, at)) is Ok(_) } |> count()
print $n
""",
    exact: "1000",
  },
  {
    name: "map with a callback, then a projection and sum",
    body: r"""let n = range(1000) |> map { |i| {value: i * 2 + 1, sent: process.kill(me, signal: signal_for(i, at)) is Ok(_)} } |> map .value |> sum()
print $n
""",
    exact: "1000000",
  },
  {
    name: "where with a callback, then count",
    body: r"""let n = range(1000) |> where { |i| process.kill(me, signal: signal_for(i, at)) is Ok(_) and i % 3 == 0 } |> count()
print $n
""",
    exact: "334",
  },
  {
    name: "fold with a callback",
    body: r"""let folded = range(1000) |> fold({total: 0, sent: true}) { |acc, i| {total: acc.total + i, sent: process.kill(me, signal: signal_for(i, at)) is Ok(_)} }
print f"{folded.total}"
""",
    exact: "499500",
  },
  {
    name: "where and count without a callback",
    body: r"""let n = range(1000) |> map { |i| {value: i, sent: process.kill(me, signal: signal_for(i, at)) is Ok(_)} } |> where .sent |> count()
print $n
""",
    exact: "1000",
  },
  {
    name: "for loop over a pipeline",
    body: r"""var total = 0
for v in range(1000) |> map { |i| {value: i, sent: process.kill(me, signal: signal_for(i, at)) is Ok(_)} } |> map .value {
  total += v
}
print $total
""",
    exact: "499500",
  },
  {
    name: "nested pipelines",
    body: r"""let n = range(10) |> map { |j| range(100) |> map { |i| {value: i, sent: process.kill(me, signal: signal_for(j * 100 + i, at)) is Ok(_)} } |> map .value |> sum() } |> sum()
print $n
""",
    exact: "49500",
  },
  {
    name: "par-map",
    body: r"""let n = range(1000) |> par-map(jobs: 2) { |i| {value: i, sent: process.kill(me, signal: signal_for(i, at)) is Ok(_)} } |> map .value |> sum()
if at >= 0 {
  time.sleep(30s)?
}
print $n
""",
    exact: "499500",
  },
  {
    name: "a stream producer feeding a pipeline",
    body: r"""stream numbers(me: Int, at: Int) [process] -> Stream[Int] {
  for i in range(1000) {
    yield i * 2 + 1 when process.kill(me, signal: signal_for(i, at)) is Ok(_)
  }
}
let n = numbers(me, at) |> map { |v| v / 2 } |> count()
print $n
""",
    exact: "1000",
  },
]

const SELF_SEND_HOOK = r"""on USR1 [io] {
  print "hook"
  exit 7
}
"""

const SELF_SEND_INPUT = r"""let me = process.current_pid()?
let sig = args[0]
let zero = args[1] as Int
"""

const SELF_ESCALATION = r"""on USR1 [io] {
  print "hook"
}
let me = process.current_pid()?
let zero = args[0] as Int
proc escalate(pid: Int) [process, time, error] {
  process.kill(pid, signal: "TERM")?
  time.sleep(5s)
}
proc interrupted(pid: Int) [process, time, error] {
  process.kill(pid, signal: "USR1")?
  time.sleep(5s)
}
"""

type EscalatedCleanup = {name: Str, body: Str, failures: List[Str]}

const ESCALATED_CLEANUPS: List[EscalatedCleanup] = [
  {
    name: "a statement of a called proc",
    body: r"""defer { escalate(me)? }
interrupted(me)?
""",
    failures: [],
  },
  {
    name: "a later operand of the sending expression",
    body: r"""defer { escalate(me)? }
let record = {sent: process.kill(me, signal: "USR1") is Ok(_), fault: 8 / zero}
print f"after {record.fault}"
""",
    failures: [],
  },
  {
    name: "cleanup owned by the interrupted proc",
    body: r"""proc body(pid: Int) [process, time, error] {
  defer { escalate(pid)? }
  interrupted(pid)?
}
body(me)?
""",
    failures: [],
  },
  {
    name: "two deferred waits after a top-level statement",
    body: r"""defer { time.sleep(5s) }
defer { escalate(me)? }
process.kill(me, signal: "USR1")?
""",
    failures: [],
  },
  {
    name: "a descriptor poll",
    body: r"""defer {
  process.kill(me, signal: "TERM")?
  let _ = unix.poll_fds([], 5s)?
}
interrupted(me)?
""",
    failures: [],
  },
  {
    name: "a deferred exit",
    body: r"""defer { exit 9 }
defer { escalate(me)? }
interrupted(me)?
""",
    failures: ["script aborted with status 9"],
  },
  {
    name: "a deferred failure",
    body: r"""defer { print (8 / zero) }
defer { escalate(me)? }
interrupted(me)?
""",
    failures: ["division by zero"],
  },
  {
    name: "a deferred failure of the interrupted proc",
    body: r"""proc body(pid: Int, zero: Int) [io, process, time, error] {
  defer { print (8 / zero) }
  defer { escalate(pid)? }
  interrupted(pid)?
}
body(me, zero)?
""",
    failures: ["division by zero"],
  },
]

pure fixture(body: Str) -> Str {
  HOOKED + body + "print \"after\"\n"
}

test test_hooked_signal_at_each_pipeline_poll_ends_the_run_once { |ctx|
  let usr1 = 128 + process.signal("USR1")?.number
  let failures = collect {
    for pipeline in PIPELINES {
      for at in ["0", "1", "499", "999"] {
        let output = test.run_script(ctx, fixture(pipeline.body), args: [at])?
        if output.status != usr1 or output.stdout != "hook\n" or "panicked" in output.stderr {
          let panicked = "panicked" in output.stderr
          yield f"{pipeline.name} at {at}: status={output.status} panicked={panicked} stdout={json.encode(output.stdout)?}"
        }
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_pipelines_without_a_signal_keep_their_exact_result { |ctx|
  for pipeline in PIPELINES {
    let output = test.run_script(ctx, fixture(pipeline.body), args: ["-1"])?
    let context = f"{pipeline.name}: status={output.status} stdout={output.stdout} stderr={output.stderr}"
    assert output.status == 0, context
    assert output.stdout == f"{pipeline.exact}\nafter\n", context
  }
}

test test_a_hook_that_exits_during_a_pipeline_commits_its_status { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
  exit 7
}

let me = process.current_pid()?
pure signal_for(i: Int) -> Str {
  if i == 500 { "USR1" } else { "0" }
}
let n = range(1000) |> where { |i| process.kill(me, signal: signal_for(i)) is Ok(_) } |> count()
print $n
""",
    status: 7,
  )?
  assert output.stdout == "hook\n", output.stdout
  assert ! ("panicked" in output.stderr), output.stderr
}

test test_a_hook_that_fails_during_a_pipeline_exits_with_its_traceback { |ctx|
  let output = test.expect(
    ctx,
    r"""error HookError = Refused

on USR1 [io, error] {
  print "hook"
  Err(HookError.Refused("hook refused"))?
}

let me = process.current_pid()?
pure signal_for(i: Int) -> Str {
  if i == 500 { "USR1" } else { "0" }
}
let n = range(1000) |> where { |i| process.kill(me, signal: signal_for(i)) is Ok(_) } |> count()
print $n
""",
    status: 3,
  )?
  assert output.stdout == "hook\n", output.stdout
  assert "hook refused" in output.stderr, output.stderr
  assert ! ("panicked" in output.stderr), output.stderr
}

test test_a_hook_that_runs_a_pipeline_during_a_pipeline { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  let squares = range(100) |> map { |i| i * i } |> sum()
  print f"hook {squares}"
}

let me = process.current_pid()?
pure signal_for(i: Int) -> Str {
  if i == 500 { "USR1" } else { "0" }
}
let n = range(1000) |> where { |i| process.kill(me, signal: signal_for(i)) is Ok(_) } |> count()
print $n
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook 328350\n", output.stdout
}

test test_a_deadline_expiring_inside_a_callback_pipeline_reports_timeout {
  let result = within 20ms {
    range(100000000) |> map { |i| i * 2 + 1 } |> count()
  }
  match result {
    Ok(_) => assert false, "a pipeline of 100000000 callbacks finished within 20ms"
    Err(failure) => assert "did not finish within 20ms" in failure.message, failure.message
  }
}

test test_hooked_self_send_stops_later_operands_in_the_same_expression { |ctx|
  let bodies = [
    r"""let record = {sent: process.kill(me, signal: sig) is Ok(_), fault: 8 / zero}
print f"after {record.fault}"
""",
    r"""let value = [0] |> any process.kill(me, signal: sig) is Ok(_) and 8 / . > 9
print $value
""",
    r"""let value = [0] |> all process.kill(me, signal: sig) is Ok(_) and 8 / . >= 8
print $value
""",
    r"""let value = [0] |> flat-map [process.kill(me, signal: sig) is Ok(_) and 8 / . > 0] |> collect()
print f"after {value.len()}"
""",
  ]
  for body in bodies {
    let source = SELF_SEND_HOOK + SELF_SEND_INPUT + body
    let hooked = test.expect(ctx, source, status: 7, args: ["USR1", "0"])?
    assert hooked.stdout == "hook\n", hooked.stdout
    assert hooked.stderr.is_empty(), hooked.stderr
  }
}

test test_self_send_checkpoint_preserves_effect_trace { |ctx|
  let ordered = SELF_SEND_HOOK + SELF_SEND_INPUT + r"""let record = {sent: process.kill(me, signal: sig) is Ok(_), fault: 8 / zero}
print f"after {record.fault}"
"""
  let traced = test.run_xsht_trace(ctx, ordered, ["--trace", "--raw"], script_args: ["USR1", "0"])?
  assert traced.status == 7, traced.stderr
  assert traced.stdout == "hook\n", traced.stdout
  let signal = traced.stderr.split("kind=signal.received")
  assert signal.len() == 2, traced.stderr
  assert "kind=module.result name=\"process.kill\"" in signal[0], traced.stderr
  assert "division-by-zero" not in traced.stderr, traced.stderr
}

test test_self_send_checkpoint_preserves_ordinary_failures { |ctx|
  let earlier_fault = SELF_SEND_HOOK + SELF_SEND_INPUT + r"""let record = {fault: 8 / zero, sent: process.kill(me, signal: sig) is Ok(_)}
print f"after {record.fault}"
"""
  let earlier = test.expect(ctx, earlier_fault, status: 3, stderr: ["division-by-zero"], args: ["USR1", "0"])?
  assert earlier.stdout.is_empty(), earlier.stdout

  let later_fault = r"""let record = {sent: process.kill(me, signal: sig) is Ok(_), fault: 8 / zero}
print f"after {record.fault}"
"""
  for source in [
    SELF_SEND_HOOK + SELF_SEND_INPUT + later_fault,
    SELF_SEND_INPUT + later_fault + SELF_SEND_HOOK,
  ] {
    let unarmed = test.expect(ctx, source, status: 3, stderr: ["division-by-zero"], args: ["0", "0"])?
    assert unarmed.stdout.is_empty(), unarmed.stdout
  }

  let invalid = test.expect(
    ctx,
    SELF_SEND_HOOK + SELF_SEND_INPUT + r"""let invalid = process.kill(me, signal: sig)
match invalid {
  Ok(_) => print "unexpected success"
  Err(failure) => print f"{failure.message}"
}
""",
    status: 0,
    args: ["not-a-signal", "0"],
  )?
  assert invalid.stdout == "unknown signal\n", invalid.stdout
  assert invalid.stderr.is_empty(), invalid.stderr
}

test test_an_escalated_shutdown_reports_only_the_failures_of_deferred_actions { |ctx|
  let xsh = ctx.xsh_bin
  let status = 128 + process.signal("USR1")?.number
  for {name, body, failures} in ESCALATED_CLEANUPS {
    let script = test.temp_file(ctx, name: "escalated.xsh", contents: bytes.from_text(SELF_ESCALATION + body))?
    let direct = run.capture --text --timeout=20s XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script 0
    let frames = run.capture --text --timeout=20s XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script 0
    for output in [direct, frames] {
      let context = f"{name}: {output.stdout}{output.stderr}"
      assert output.status.exited_with(status), context
      assert output.stdout == "hook\n", context
      let lines = output.stderr.trim_end().split("\n")
      assert lines[0] == "signal TERM escalated cleanup after USR1", context
      assert lines.len() == 1 + failures.len(), context
      for i in range(failures.len()) {
        assert lines[i + 1].starts_with("cleanup error ["), context
        assert lines[i + 1].ends_with(failures[i]), context
      }
    }
  }
}
