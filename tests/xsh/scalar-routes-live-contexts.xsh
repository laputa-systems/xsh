# Scalar helper calls and integer pipeline stages under live operational
# contexts: a signal hook, a `within` deadline and owned children. The work in
# each case is long enough that the context acts while it runs.

pure step(value: Int) -> Int { value * 2 + 1 }

pure timed_out(result: Result[Int]) -> Bool {
  match result {
    Ok(_) => false
    Err(failure) => failure is Timeout and "did not finish within 50ms" in failure.message
  }
}

test test_signal_hook_runs_during_a_scalar_helper_loop { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
}

pure step(value: Int) -> Int { value * 2 + 1 }

let me = process.current_pid()?
var total = 0
for i in range(200000) {
  if i == 100000 { process.kill(me, signal: "USR1")? }
  total += step(i)
}
print $total
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n", output.stdout
}

test test_deadline_expires_during_a_scalar_helper_loop {
  let result = within 50ms {
    var total = 0
    for i in range(20000000) {
      total += step(i)
    }
    total
  }
  assert timed_out(result)
}

test test_deadline_expires_during_an_integer_pipeline {
  let result = within 50ms {
    range(3000000) |> map { |i| i * 2 + 1 } |> where { |value| value % 3 != 0 } |> reduce(0) { |total, value| total + value }
  }
  assert timed_out(result)
}

test test_owned_children_cancelled_or_exiting_during_computation_are_observed {
  let sleeper = spawn run sleep 30 ?
  let sleeper_pid = sleeper.pid
  let quick = spawn run sh -c "exit 3" ?
  var total = 0
  for i in range(200000) {
    if i == 100000 { sleeper.cancel(signal: "TERM")? }
    total += step(i)
  }
  assert total == 40000000000
  let exited = process.wait_any([quick])?
  assert exited.index == 0
  assert exited.status.exited_with(3)
  test.error_kind(process.kill(sleeper_pid, signal: "0"), "process-missing")
}
