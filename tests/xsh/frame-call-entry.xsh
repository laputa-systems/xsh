# Calls that run in frames enter and leave them the same way however often the
# same target is called: returns ignore the statements after them, names stay
# exact in call paths, and module-local helpers see the module's bindings.

const WARM_HELPERS = """proc gate(x: Int) -> Int {
  return x * 2 when x > 3
  var local = x
  local += 1
  return local
  local + 100
}

pure fold(x: Int) -> Int {
  return x + 1
  x + 2
}

proc ping(n: Int) -> Int {
  pong(n + 1) + 1
}

proc pong(n: Int) -> Int {
  ping(n + 1) + 1
}

var total = 0
for i in range(8) {
  total += gate(i) + fold(i)
}
"""

test test_a_proc_return_ignores_the_statements_after_it { |ctx|
  let output = test.expect(
    ctx,
    WARM_HELPERS + """print $total
""",
    status: 0,
  )?
  assert output.stdout == "90\n", output.stdout
}

test test_call_paths_name_repeated_targets_exactly { |ctx|
  let output = test.expect(
    ctx,
    WARM_HELPERS + """print $total
print f"{ping(0)}"
""",
    status: 3,
    stderr: ["stack-overflow", "more than 100000 calls are open"],
  )?
  assert output.stdout == "90\n", output.stdout
  assert "the innermost are pong -> ping -> pong -> ping -> pong" in output.stderr, output.stderr
}

const COUNTING_MODULE = """##! Counts through a module-local helper.

let step = 3

proc bump(value: Int) -> Int {
  let stepped = value + step
  return stepped * 2
  value
}

## Sums the helper over a range.
export proc drive(count: Int) -> Int {
  var total = 0
  for i in range(count) {
    total += bump(i)
  }
  return total
}

## Calls the helper once.
export proc once(value: Int) -> Int {
  return bump(value)
}
"""

type Counting = module {
  export proc drive(count: Int) -> Int
  export proc once(value: Int) -> Int
}

test test_module_helpers_repeat_through_one_frame_target { |ctx|
  let root = test.temp_dir(ctx, name: "frame-call-entry")?
  fp"{root}/counting.xsh".write(COUNTING_MODULE)
  let counting = module.load(fp"{root}/counting.xsh")?.require(Counting)?
  assert counting.drive(10) == 150
  var sum = 0
  for i in range(6) {
    sum += counting.once(i)
  }
  assert sum == 66
  assert counting.drive(4) == 36
}
