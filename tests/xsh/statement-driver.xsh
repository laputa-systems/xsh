# Loop bodies the verifier admits for immediate execution, and their
# neighbours that stay on frames. Each program runs on the default route and,
# under XSH_INTERNAL_TEST_FORCE_FRAMES=1, on frames; both must agree.

pure timed_out(result: Result[Int]) -> Bool {
  match result {
    Ok(_) => false
    Err(failure) => failure is Timeout and "did not finish within 50ms" in failure.message
  }
}

test test_admitted_bodies_compute_in_procedures_and_at_top_level { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work(n: Int) [io] {
  var x = 0
  var seen = false
  for i in range(n) { }
  for i in range(n) { x = x + i }
  for i in range(n) {
    let t = i * 2
    let odd = i % 2 == 1
    x += t
    seen = odd
  }
  print $x $seen
}
work(10)
var y = 0
var flag = false
for i in range(5) {
  let doubled = i + i
  y = y + doubled
  flag = doubled > 6
}
print $y $flag
""",
    status: 0,
    stdout: ["135 true", "20 true"],
  )?
}

test test_admitted_body_overflow_reports_the_operator { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 9223372036854775800
  for i in range(10) {
    let t = i
    x = x + t
  }
  print $x
}
work()
""",
    status: 3,
    stderr: ["err: integer-overflow: integer overflow", ":5:9"],
  )?
  assert output.stdout == "", output.stdout
}

test test_admitted_body_failure_runs_enclosing_cleanup_once { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] -> Result[Int] {
  defer { print "cleanup" }
  var x = 9223372036854775800
  for i in range(10) { x += i }
  return Ok(x)
}
match work() {
  Ok(value) => print $value
  Err(failure) => print "failed" $failure.message
}
""",
    status: 3,
    stdout: ["cleanup"],
    stderr: ["err: integer-overflow: integer overflow"],
  )?
}

test test_top_level_admitted_body_publishes_to_callees { |ctx|
  let output = test.expect(
    ctx,
    r"""var total = 0
proc show() [io] { print $total }
for i in range(4) { total = total + i }
show()
for i in range(3) {
  total += 10
}
show()
""",
    status: 0,
    stdout: ["6", "36"],
  )?
}

test test_break_and_continue_leave_an_immediate_body { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  for i in range(10) {
    if i == 3 { continue }
    if i == 7 { break }
    x = x + i
  }
  var y = 0
  for i in range(10) {
    y += i
    if y > 10 { break }
  }
  print $x $y
}
work()
""",
    status: 0,
    stdout: ["18 15"],
  )?
}

test test_immediate_iterations_hand_later_iterations_to_frames { |ctx|
  let output = test.expect(
    ctx,
    r"""stream items() [process, error] -> Stream[Int] {
  for i in range(4) { yield i }
  let child = spawn run sleep 5 ?
  for i in range(4, 8) { yield i }
  child.cancel(signal: "KILL", kill_after: 0ms)
}
proc work() [io, process, error] {
  var total = 0
  var last = 0
  for i in items() {
    let t = i * 10
    total = total + t
    last = i
  }
  print $total $last
}
work()
""",
    status: 0,
    stdout: ["280 7"],
  )?
}

test test_one_procedure_agrees_across_live_contexts { |ctx|
  let output = test.expect(
    ctx,
    r"""pure sum(n: Int) -> Int {
  var x = 0
  for i in range(n) {
    let t = i + 1
    x = x + t
  }
  x
}
print ${sum(100)}
let bounded = within 5s { sum(100) }
match bounded {
  Ok(value) => print $value
  Err(failure) => print $failure.message
}
let child = spawn run sleep 5 ?
print ${sum(100)}
child.cancel(signal: "KILL", kill_after: 0ms)
print ${sum(100)}
""",
    status: 0,
    stdout: ["5050", "5050", "5050", "5050"],
  )?
}

test test_empty_iterations_stop_at_a_deadline {
  let result = within 50ms {
    for i in range(4000000000) { }
    0
  }
  assert timed_out(result)
}

test test_scalar_iterations_stop_at_a_deadline {
  let result = within 50ms {
    var x = 0
    for i in range(4000000000) {
      let t = i % 7
      x = x + t
    }
    x
  }
  assert timed_out(result)
}

test test_deadline_inside_one_long_iteration {
  let result = within 50ms {
    var x = 0
    for round in range(2) {
      for i in range(4000000000) { x = x + 1 }
    }
    x
  }
  assert timed_out(result)
}

test test_empty_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
for i in range(4000000000) { }
print "finished"
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_scalar_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  for i in range(4000000000) {
    let t = i % 3
    x += t
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_signal_hook_runs_inside_one_long_iteration { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
}
proc work() [io] {
  var x = 0
  for round in range(2) {
    for i in range(4000000000) { x = x + 1 }
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -USR1 $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n", output.stdout
}

test test_signal_hook_interrupts_empty_iterations { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
}
run sh -c r"(sleep 0.1; kill -USR1 $PPID) >/dev/null 2>&1 &"
for i in range(4000000000) { }
print "finished"
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n", output.stdout
}

test test_if_and_while_bodies_select_their_arms { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work(n: Int) [io] {
  var x = 0
  var small = 0
  for i in range(n) {
    if i < 3 {
      small += 1
    } else if i % 2 == 0 {
      x = x + i
    } else {
      x = x + 1
      if x > 20 { continue }
      x = x + 100
    }
  }
  var count = 0
  while count < n {
    count += 1
    if count == 7 { break }
  }
  var steps = 0
  while steps < 5 { steps += 1 }
  print $x $small $count $steps
}
work(12)
""",
    status: 0,
    stdout: ["133 3 7 5"],
  )?
}

test test_while_iterations_stop_at_a_deadline {
  let result = within 50ms {
    var x = 0
    while x >= 0 {
      x = (x + 1) % 1000
    }
    x
  }
  assert timed_out(result)
}

test test_while_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  while x >= 0 {
    if x > 100 { x = 0 }
    x += 1
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}
