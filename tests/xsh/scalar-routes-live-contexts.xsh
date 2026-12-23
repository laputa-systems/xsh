# Scalar helper calls and integer pipeline stages keep their fast routes while a
# deadline or an owned child is live, so each case here checks that the context
# still acts while such work runs, on the default route and with forced frames.
# Work that has to be interrupted never ends by itself: a missed checkpoint is a
# test that times out, not a slow host.

type Case = {name: Str, source: Str}

type Outcome = {route: Str, status: Status, stdout: Str, stderr: Str}

const HELPERS = r"""pure step(value: Int) -> Int { value * 2 + 1 }
pure outer(value: Int) -> Int { step(step(value) % 1000) }
pure leaf(value: Int) -> Int {
  let next = step(value)
  if next % 2 == 0 { next } else { next + 1 }
}
pure divide(value: Int, by: Int) -> Int { value / by }
pure nested(value: Int, by: Int) -> Int { divide(step(value), by) }
let me = process.current_pid()?
let zero = args.len()
"""

const HOOK = """on USR1 [io] {
  print "hook"
  exit 7
}
"""

# Yields 0, 1, 2 and so on, and signals this process while it computes the item
# "at", so the stage that takes the item is the next work to run.
const SIGNALLING = """stream inputs(pid: Int, at: Int, count: Int) [process] -> Stream[Int] {
  for i in range(count) {
    if i == at {
      yield match process.kill(pid, signal: "USR1") {
        Ok(_) => i
        Err(_) => -1
      }
    } else {
      yield i
    }
  }
}
"""

# Work that ends only when something interrupts it.
const ENDLESS: List[Case] = [
  {name: "helper loop", source: "var total = 0\nwhile total >= 0 { total = step(total) % 1000 }\n"},
  {name: "counted helper loop", source: "var total = 0\nfor i in range(1000000000000) { total += step(i) % 3 }\n"},
  {name: "empty loop", source: "for i in range(1000000000000) { }\n"},
  {name: "continuing loop", source: "for i in range(1000000000000) { continue }\n"},
  {name: "nested call", source: "var total = 0\nwhile total >= 0 { total = outer(total) }\n"},
  {name: "leaf call", source: "var total = 0\nwhile total >= 0 { total = leaf(total) % 1000 }\n"},
  {name: "reduce", source: "let total = range(1000000000000) |> reduce(0) { |sum, i| sum + i % 3 }\n"},
  {name: "map, where, reduce", source: "let total = range(1000000000000) |> map { |i| i % 1000 + 1 } |> where { |i| i % 3 != 0 } |> reduce(0) { |sum, i| sum + i }\n"},
  {name: "map, where, count", source: "let total = range(1000000000000) |> map { |i| i * 2 + 1 } |> where { |i| i % 3 != 0 } |> count()\n"},
  {name: "pipeline calling a helper", source: "let total = range(1000000000000) |> map { |i| step(i) } |> count()\n"},
]

# Every signal here arrives at an exact item, and each program would end with a
# division error if the hook had to wait.
const EXACT: List[Case] = [
  {name: "helper loop", source: "var total = 0\nfor i in range(2000) {\n  if i == 1000 { process.kill(me, signal: \"USR1\")? }\n  total += step(i)\n  total += 8 / (i - 1000)\n}\n"},
  {name: "nested call", source: "var total = 0\nfor i in range(2000) {\n  if i == 1000 { process.kill(me, signal: \"USR1\")? }\n  total += nested(i, i - 1000)\n}\n"},
  {name: "map", source: "let total = inputs(me, 100, 1000) |> map { |i| 8 / (i - 100) } |> count()\n"},
  {name: "map at the edge of a burst", source: "let total = inputs(me, 256, 1000) |> map { |i| 8 / (i - 256) } |> count()\n"},
  {name: "where after map", source: "let total = inputs(me, 100, 1000) |> map { |i| i + 1 } |> where { |i| 8 / (i - 101) > 0 } |> count()\n"},
  {name: "reduce", source: "let total = inputs(me, 100, 1000) |> reduce(0) { |sum, i| sum + 8 / (i - 100) }\n"},
  {name: "reduce at the edge of a burst", source: "let total = inputs(me, 256, 1000) |> reduce(0) { |sum, i| sum + 8 / (i - 256) }\n"},
  {name: "count before a later operand", source: "let row = {value: inputs(me, 19, 20) |> map { |i| i + 1 } |> count(), fault: 8 / zero}\n"},
  {name: "reduce before a later operand", source: "let row = {value: inputs(me, 19, 20) |> reduce(0) { |sum, i| sum + i }, fault: 8 / zero}\n"},
]

# Failures of the program itself, whose report must not depend on the context.
const FAULTS: List[Case] = [
  {name: "helper", source: "var total = 0\nfor i in range(2000) { total += divide(i, i - 1000) }\n"},
  {name: "nested helper", source: "var total = 0\nfor i in range(2000) { total += nested(i, i - 1000) }\n"},
  {name: "map", source: "let total = range(2000) |> map { |i| 8 / (i - 1000) } |> count()\n"},
  {name: "where", source: "let total = range(2000) |> where { |i| 8 / (i - 1000) > 0 } |> count()\n"},
  {name: "reduce", source: "let total = range(2000) |> reduce(0) { |sum, i| sum + 8 / (i - 1000) }\n"},
  {name: "overflow", source: "let total = range(9223372036854775000, 9223372036854775800) |> reduce(0) { |sum, i| sum + i }\n"},
]

const CHILD = "let sleeper = spawn run sleep 600 ?\nprint (sleeper.pid)\n"

proc both_routes(ctx: TestContext, source: Str, name: Str) [fs, process, error] -> Result[List[Outcome], Error] {
  let xsh = ctx.xsh_bin
  let script = test.temp_file(ctx, name: "context.xsh", contents: bytes.from_text(source))?
  let direct = run.capture --text --timeout=30s XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  let frames = run.capture --text --timeout=30s XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  [
    {route: f"{name}, default route", status: direct.status, stdout: direct.stdout, stderr: direct.stderr.replace(f"{script}", with: "context.xsh")},
    {route: f"{name}, forced frames", status: frames.status, stdout: frames.stdout, stderr: frames.stderr.replace(f"{script}", with: "context.xsh")},
  ]
}

pure shown(output: Outcome) -> Str { f"{output.route}: {output.stdout}{output.stderr}" }

test test_a_deadline_ends_scalar_work { |ctx|
  let failures = collect {
    for context in ["", CHILD] {
      for item in ENDLESS {
        let source = HELPERS + context + f"let result = within 50ms {{\n{item.source}}}\n" + "print (if result is Err(is Timeout) { \"timed out\" } else { \"reached its end\" })\n"
        for output in both_routes(ctx, source, item.name)? {
          yield shown(output) unless output.stdout.ends_with("timed out\n") and output.stderr.is_empty()
        }
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

# The computation can only be interrupted after the child has read all its
# input, which this process writes while it computes.
test test_an_owned_child_is_fed_and_its_signal_is_served_during_scalar_work { |ctx|
  let feed = "let input = bytes.zero(4194304)?\nlet reader = spawn run sh -c r\"test $(wc -c) -eq 4194304 && kill -USR1 $1\" sh $me < $input ?\n"
  let failures = collect {
    for item in ENDLESS {
      for output in both_routes(ctx, HOOK + HELPERS + feed + item.source, item.name)? {
        yield shown(output) unless output.status.exited_with(7) and output.stdout == "hook\n" and output.stderr.is_empty()
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_an_unhooked_interrupt_during_scalar_work_ends_the_owned_child { |ctx|
  let interrupt = "run sh -c r\"(sleep 0.05; kill -INT $1) > /dev/null 2>&1 &\" sh $me\n"
  let failures = collect {
    for item in ENDLESS {
      let outputs = both_routes(ctx, HELPERS + CHILD + interrupt + item.source, item.name)?
      for output in outputs {
        let sleeper = output.stdout.trim() as Int
        yield f"{shown(output)}: its child still runs" when process.kill(sleeper, signal: "0") is Ok(_)
        yield shown(output) when output.status.ok or "division" in output.stderr
        yield f"{shown(output)}: status differs" when output.status.exit_code() != outputs[1].status.exit_code()
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_a_stopped_worker_leaves_scalar_work { |ctx|
  let failures = collect {
    for item in ENDLESS {
      let source = HELPERS + f"let done = [0, 1] |> par-map(jobs: 2) {{ |worker|\n  if worker == 0 {{\n    time.sleep(50ms)\n    error.fail(\"first worker failed\")\n  }}\n{item.source}  worker\n}} |> count()\n"
      for output in both_routes(ctx, source, item.name)? {
        yield shown(output) unless output.status.exited_with(3) and "first worker failed" in output.stderr
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_a_signal_is_served_before_the_next_scalar_fault { |ctx|
  let failures = collect {
    for context in ["", CHILD, "deadline"] {
      for item in EXACT {
        let body = if context == "deadline" { f"within 1h {{\n{item.source}}}?\n" } else { context + item.source }
        for output in both_routes(ctx, HOOK + SIGNALLING + HELPERS + body, item.name)? {
          yield shown(output) unless output.status.exited_with(7) and output.stdout.ends_with("hook\n") and output.stderr.is_empty()
        }
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_a_scalar_fault_reports_the_same_failure_in_every_context { |ctx|
  let failures = collect {
    for item in FAULTS {
      # Each context opens on the same line and column.
      let reports = [
        output
        for context in ["let context = 1\n{", "let _ = spawn run sleep 600 ?\n{", "let context = 2\nwithin 1h {"]
        for output in both_routes(ctx, HELPERS + context + "\n" + item.source + "}\n", item.name)?
      ]
      for output in reports {
        yield shown(output) unless output.status.exited_with(3) and output.stderr.replace("within 1h {", with: "{") == reports[0].stderr
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

# "process.run" reports the child the deadline stopped as its own "Err", and a
# scalar call or pipeline that handles it is the next checkpoint.
test test_a_deadline_handled_as_a_value_still_ends_the_body { |ctx|
  let failures = collect {
    for expr in ["step(3)", "outer(3)", "leaf(3)", "range(3000) |> map { |i| step(i) } |> count()"] {
      let source = HELPERS + f"let plan = process.command_argv(\"sleep\", [\"sleep\", \"30\"])\nlet result = within 50ms {{\n  match process.run(plan) {{\n    Ok(_) => 0\n    Err(_) => {expr}\n  }}\n}}\nprint (if result is Err(is Timeout) {{ \"timed out\" }} else {{ \"went on\" }})\n"
      for output in both_routes(ctx, source, expr)? {
        yield shown(output) when output.stdout != "timed out\n"
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

# The deadline passes inside the first operand, one long call that nothing
# interrupts. The scalar call after it is the next checkpoint.
test test_a_deadline_that_passed_in_an_earlier_operand_is_seen_by_the_next_call { |ctx|
  let setup = HELPERS + "let digits = [\"0123456789\"] |> repeat(2000000)\nlet text = digits.join(\"\")\nproc long(text: Str) -> Int { text.replace(\"5\", with: \"55\").byte_len() }\n"
  let failures = collect {
    for expr in [
      "{long: text.replace(\"5\", with: \"55\").byte_len(), next: step(3)}.next",
      "{long: long(text), next: step(3)}.next",
      "text.replace(\"5\", with: \"55\").byte_len() + step(3)",
    ] {
      let source = setup + f"let result = within 1ms {{\n  {expr}\n}}\nprint (if result is Err(is Timeout) {{ \"timed out\" }} else {{ \"went on\" }})\n"
      for output in both_routes(ctx, source, expr)? {
        yield shown(output) when output.stdout != "timed out\n"
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_children_cancelled_or_exiting_during_a_helper_loop_are_observed { |ctx|
  let source = HELPERS + r"""let sleeper = spawn run sleep 600 ?
let sleeper_pid = sleeper.pid
let quick = spawn run sh -c "exit 3" ?
var total = 0
for i in range(2000) {
  if i == 1000 { sleeper.cancel(signal: "TERM") }
  total += step(i)
}
assert total == 4000000
let exited = process.wait_any([quick])?
assert exited.index == 0
assert exited.status.exited_with(3)
assert process.kill(sleeper_pid, signal: "0") is Err(_)
print "observed"
"""
  for output in both_routes(ctx, source, "helper loop")? {
    assert output.stdout == "observed\n", shown(output)
  }
}
