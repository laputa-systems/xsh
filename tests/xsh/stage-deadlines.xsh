# A deadline or a signal ends a long stage or comprehension while it runs. Every
# expression here would run for at least ten times the deadline, and for several
# times the delay before a signal, so a stage that reaches its end instead
# is a missed checkpoint and not a slow host.

type Long = {name: Str, setup: Str, expr: Str, limit: Str}

const INTS = "let xs = range(1000000) |> map { |i| i * 7919 % 1000003 } |> collect()\n"

const ROWS = "let xs = range(400000) |> map { |i| {key: i * 7919 % 400009, name: \"n\"} } |> collect()\n"

const TEXTS = "let xs = range(400000) |> map { |i| f\"a common prefix {i * 7919 % 400009}\" } |> collect()\n"

const DEADLINES: List[Long] = [
  {name: "collect", setup: "", expr: "range(30000000) |> collect()", limit: "5ms"},
  {name: "count", setup: "", expr: "range(100000000) |> count()", limit: "5ms"},
  {name: "drop", setup: "", expr: "range(100000000) |> drop(99999999) |> count()", limit: "5ms"},
  {name: "enumerate", setup: "", expr: "range(5000000) |> enumerate() |> count()", limit: "5ms"},
  {name: "batch", setup: "", expr: "range(5000000) |> batch(count: 3)", limit: "5ms"},
  {name: "zip", setup: "", expr: "range(1000000) |> zip(range(1000000))", limit: "5ms"},
  {name: "sort of a live source", setup: "", expr: "range(5000000) |> sort()", limit: "5ms"},
  {name: "sort of a list", setup: TEXTS, expr: "xs |> sort()", limit: "10ms"},
  {name: "sort-by of a field", setup: TEXTS + "let rows = xs |> map { |x| {key: x} } |> collect()\n", expr: "rows |> sort-by .key", limit: "10ms"},
  {name: "where of a field", setup: ROWS, expr: "xs |> where .name == \"q\" |> count()", limit: "2ms"},
  {name: "map of a field", setup: ROWS, expr: "xs |> map .key |> collect()", limit: "2ms"},
  {name: "a flat-map row", setup: "let xs = range(2000000) |> collect()\n", expr: "[0] |> flat-map xs |> count()", limit: "2ms"},
  {name: "comprehension", setup: INTS, expr: "[x + 1 for x in xs]", limit: "10ms"},
  {name: "filtering comprehension", setup: INTS, expr: "[x for x in xs if x < 0]", limit: "10ms"},
  {name: "nested comprehension", setup: "let xs = [[i] for i in range(300000)]\n", expr: "[x for ys in xs for x in ys]", limit: "10ms"},
]

const SIGNALS: List[Long] = [
  {name: "sum", setup: "", expr: "range(100000000) |> sum()", limit: ""},
  {name: "max", setup: "", expr: "range(100000000) |> max()", limit: ""},
  {name: "count", setup: "", expr: "range(100000000) |> count()", limit: ""},
  {name: "collect", setup: "", expr: "range(20000000) |> collect()", limit: ""},
  {name: "repeat", setup: "", expr: "[0] |> repeat(40000000)", limit: ""},
  {name: "sort of a live source", setup: "", expr: "range(20000000) |> sort()", limit: ""},
  {name: "group-by of a field", setup: "", expr: "range(1000000) |> enumerate() |> group-by .value", limit: ""},
  {name: "comprehension", setup: "let xs = range(5000000) |> collect()\n", expr: "[x + 1 for x in xs]", limit: ""},
  {name: "bytes.chunks", setup: "let digits = [\"0123456789\"] |> repeat(1000000)\nlet raw = bytes.from_text(digits.join(\"\"))\n", expr: "raw |> bytes.chunks(1) |> count()", limit: ""},
]

# What a signalled stage prints when it ended before the signal was sent.
const LATE = "after 0\n"

# The later operand divides by zero: a signal that waits for the stage to end
# would let that failure win. A busy host can also finish the stage before it
# lets the other process send the signal. The marker tells the two apart: it is
# written after the signal is sent, and without it the operand is `0`.
const LATER_FAULT = r"""let me = process.current_pid()?
let zero = args.len()
"""

type Outcome = {route: Str, status: Status, stdout: Str, stderr: Str}

## True when the stage ended before the signal was sent: it printed LATE, or the
## signal landed after the stage ended (the `sent` marker existed when the later
## operand ran) and its division by zero is the only fault.
pure late_signal(outcome: Outcome) -> Bool {
  outcome.stdout == LATE or outcome.stderr.find("division") != null
}

proc both_routes(ctx: TestContext, source: Str, name: Str) [fs, process, error] -> Result[List[Outcome], Error] {
  let xsh = ctx.xsh_bin
  let script = test.temp_file(ctx, name: "stage.xsh", contents: bytes.from_text(source))?
  let direct = run.capture --text --timeout=60s XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  let frames = run.capture --text --timeout=60s XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  [
    {route: f"{name}, default route", status: direct.status, stdout: direct.stdout, stderr: direct.stderr},
    {route: f"{name}, forced frames", status: frames.status, stdout: frames.stdout, stderr: frames.stderr},
  ]
}

test test_a_deadline_ends_a_stage_that_is_still_running { |ctx|
  let failures = collect {
    for item in DEADLINES {
      let source = item.setup + f"let result = within {item.limit} {{\n  {item.expr}\n}}\n" + "print (if result is Err(is Timeout) { \"timed out\" } else { \"reached its end\" })\n"
      for output in both_routes(ctx, source, item.name)? {
        yield f"{output.route}: {output.stdout}{output.stderr}" when output.stdout != "timed out\n"
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

pure signalled(item: Long, signal: Str, sent: Path) -> Str {
  LATER_FAULT + item.setup + f"let sent = p\"{sent}\"\nrun sh -c \"(sleep 0.05; kill -{signal} $1; : > $2) > /dev/null 2>&1 &\" sh (me) (sent)\n" + f"let record = {{value: {item.expr}, fault: if sent.exists()? {{ 8 / zero }} else {{ 0 }}}}\nprint f\"after {{record.fault}}\"\n"
}

proc signalled_once(ctx: TestContext, hook: Str, item: Long, signal: Str, forced: Bool) [fs, process, error] -> Result[Outcome, Error] {
  let xsh = ctx.xsh_bin
  let dir = test.temp_dir(ctx, name: "signalled")?
  let script = fp"{dir}/stage.xsh"
  script.write(hook + signalled(item, signal, fp"{dir}/sent"))
  if forced {
    let frames = run.capture --text --timeout=60s XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
    return {route: f"{item.name}, forced frames", status: frames.status, stdout: frames.stdout, stderr: frames.stderr}
  }

  let direct = run.capture --text --timeout=60s XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  {route: f"{item.name}, default route", status: direct.status, stdout: direct.stdout, stderr: direct.stderr}
}

## Runs a signalled stage on both routes, again while the signal comes after the stage.
proc signalled_outcomes(ctx: TestContext, hook: Str, item: Long, signal: Str) [fs, process, error] -> Result[List[Outcome], Error] {
  collect {
    for forced in [false, true] {
      var outcome = signalled_once(ctx, hook, item, signal, forced)?
      var retries = 4
      while late_signal(outcome) and retries > 0 {
        outcome = signalled_once(ctx, hook, item, signal, forced)?
        retries -= 1
      }

      yield outcome
    }
  }
}

test test_a_signal_from_another_process_ends_a_stage_before_later_operands { |ctx|
  let hook = "on USR1 [io] {\n  print \"hook\"\n  exit 7\n}\n"
  let failures = collect {
    for item in SIGNALS {
      for output in signalled_outcomes(ctx, hook, item, "USR1")? {
        yield f"{output.route}: {output.stdout}{output.stderr}" unless output.status.exited_with(7) and output.stdout == "hook\n" and output.stderr.is_empty()
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_an_unhooked_interrupt_ends_a_stage_before_later_operands { |ctx|
  let failures = collect {
    for item in SIGNALS {
      for output in signalled_outcomes(ctx, "", item, "INT")? {
        yield f"{output.route}: {output.stdout}{output.stderr}" unless output.status.exited_with(3) and output.stdout.is_empty() and "division" not in output.stderr
      }
    }
  }
  assert failures.is_empty(), failures.join("\n")
}

test test_a_sort_longer_than_one_run_is_stable {
  let rows = range(50000) |> map { |i| {key: i * 7919 % 101, index: i} } |> collect()
  for descending in [false, true] {
    let sorted = rows |> sort-by(desc: descending) .key |> collect()
    assert sorted.len() == 50000
    let misplaced = [i for i in range(1, sorted.len()) if !ordered(sorted[i - 1], sorted[i], descending)]
    assert misplaced.is_empty(), f"descending {descending}: {misplaced.len()} rows out of order"
  }
  assert (range(50000, 0) |> sort() |> collect()) == (range(1, 50001) |> collect())
}

type SortedRow = {key: Int, index: Int}

pure ordered(left: SortedRow, right: SortedRow, descending: Bool) -> Bool {
  if left.key == right.key { left.index < right.index } else { (left.key > right.key) == descending }
}
