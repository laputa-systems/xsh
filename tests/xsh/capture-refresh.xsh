const REFRESH_PRELUDE = """error Stop = Halt
var count = 0
let config = {name: "cfg", step: 2}
let table = [10, 20, 30]

proc bump() {
  count += config.step
}

proc bump_then_fail() -> Result[Int, Stop] {
  count += 1
  return Err(Stop.Halt("halt"))
}
"""

test test_a_caller_that_only_reads_a_var_sees_its_callees_writes { |ctx|
  let output = test.expect(ctx, REFRESH_PRELUDE + r"""proc twice() {
  bump()
  bump()
}

proc report() {
  print f"{config.name} {count}"
  bump()
  print f"{config.name} {count}"
  twice()
  print f"{config.name} {count} {table[2]}"
}

report()
print $count
""", status: 0)?
  assert output.stdout == "cfg 0\ncfg 2\ncfg 6 30\n6\n", output.stdout
}

test test_a_caller_sees_writes_made_before_a_callee_failed { |ctx|
  let output = test.expect(ctx, REFRESH_PRELUDE + r"""proc caught() {
  let first = bump_then_fail() ?? -1
  print f"{config.name} {first} {count}"
  let second = bump_then_fail()
  print f"{second is Err(_)} {count} {table.len()}"
}

caught()
print $count
""", status: 0)?
  assert output.stdout == "cfg -1 1\ntrue 2 3\n2\n", output.stdout
}

test test_a_propagated_failure_leaves_the_callers_defer_the_callees_writes { |ctx|
  let output = test.expect(ctx, REFRESH_PRELUDE + r"""proc propagate() -> Result[Int, Stop] {
  defer { print f"defer {config.name} {count} {table[0]}" }
  bump()
  bump_then_fail()?
}

let result = propagate()
print f"{result is Err(_)} {count}"
""", status: 0)?
  assert output.stdout == "defer cfg 3 10\ntrue 3\n", output.stdout
}

test test_a_caller_sees_a_write_from_a_failed_callees_defer { |ctx|
  let output = test.expect(ctx, REFRESH_PRELUDE + r"""proc deferred_write() -> Result[Int, Stop] {
  defer { count += 10 }
  return Err(Stop.Halt("late"))
}

proc observe() {
  let failed = deferred_write()
  print f"{failed is Err(_)} {count} {config.step}"
  bump()
  print f"{count} {table[1]}"
}

observe()
""", status: 0)?
  assert output.stdout == "true 10 2\n12 20\n", output.stdout
}

test test_a_caller_sees_its_callees_writes_between_calls_into_a_module { |ctx|
  let root = test.temp_dir(ctx, name: "capture-refresh-module")?
  fp"{root}/scaling.xsh".write_atomic(r"""##! Scales values.
let factor = 3

## Scales one value.
export pure scale(x: Int) -> Int {
  x * factor
}
""")
  let output = test.expect(
    ctx,
    r"""use scaling
var hits = 0

proc hit() -> Int {
  hits += 1
  hits
}

proc drive(n: Int) -> Int {
  var last = 0
  for i in range(n) {
    last = scaling.scale(hit())
  }
  last + hits
}

print (drive(4))
print $hits
""",
    status: 0,
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == "16\n4\n", output.stdout
}

test test_a_consumer_sees_its_producers_writes_beside_its_immutable_captures { |ctx|
  let output = test.expect(ctx, r"""var pulled = 0
let base = {offset: 100}
let labels = ["a", "b", "c"]

stream items() -> Stream[Int] {
  for i in range(3) {
    pulled += 1
    yield i
  }
}

proc consume() {
  for item in items() {
    print f"{labels[item]} {base.offset + item} {pulled}"
  }
}

consume()
print $pulled
""", status: 0)?
  assert output.stdout == "a 100 1\nb 101 2\nc 102 3\n3\n", output.stdout
}

test test_a_call_before_an_immutable_captures_declaration_still_fails { |ctx|
  let output = test.expect(ctx, r"""print (outer())
let limit = 5

proc read() -> Int {
  limit * 2
}

proc outer() -> Int {
  let first = read()
  first + 1
}
""", status: 3, stderr: ["unknown captured name `limit`"])?
  assert output.stdout == "", output.stdout
}
