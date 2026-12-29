error TestError = DivisionByZero : InvalidData

proc safe_div(x: Int) [error] -> Result[Int] {
  return Err(TestError.DivisionByZero("division by zero")) when x == 0

  Ok(100 / x)
}

test test_par_map_explicit_propagation_stops_on_error { |ctx|
  let failed = test.run_script(
    ctx,
    """
error TestError = DivisionByZero(message: Str) : InvalidData

proc safe_div(x: Int) [error] -> Result[Int] {
  if x == 0 {
    return Err(TestError.DivisionByZero("division by zero"))
  }

  Ok(100 / x)
}

proc main() [error] -> Result[Unit] {
  let values = [10, 20, 0, 40]
  let results = values |> par-map { |x| safe_div(x)? }
  print $results.len()
}

main()?
""",
  )?

  {
    let assertion_condition = ! failed.success
    let assertion_message = failed.stderr
    assert assertion_condition, assertion_message
  }
  assert failed.status == 3
  assert failed.stdout == ""
  {
    let assertion_condition = "DivisionByZero" in failed.stderr or "division by zero" in failed.stderr
    let assertion_message = failed.stderr
    assert assertion_condition, assertion_message
  }
}

test test_par_map_all_ok {
  let results = [1, 2, 3]
    |> par-map { |x|
      safe_div(x)
    }

  assert results.len() == 3
  assert results[0] == Ok(100)
  assert results[1] == Ok(50)
  assert results[2] == Ok(33)
}

test test_par_map_worker_calls_observe_outer_capture_updates { |ctx|
  let expected = "rows:1,1,1\nchecks:1\n"
  let output = test.expect(
    ctx,
    r"""var checks = 0
pure read() -> Int { checks }
proc observed() -> List[Int] {
  checks += 1
  [1, 2, 3] |> par-map(jobs: 2) { |item| read() } |> collect()
}
let rows = observed()
print f"rows:{rows[0]},{rows[1]},{rows[2]}"
print f"checks:{checks}"
""",
    status: 0,
    stdout: [expected],
  )?
  assert output.stdout == expected, output.stdout
  assert output.stderr == "", output.stderr
}

test test_par_map_collect_all_retains_nominal_error_data_in_order {
  let results = [10, 0, 20]
    |> par-map { |x|
      safe_div(x)
    }
  assert results.len() == 3
  assert results[0]? == 10
  assert results[2]? == 5
  if let Err(failure) = results[1] {
    assert failure is TestError.DivisionByZero
    assert failure.message == "division by zero"
  } else {
    assert false, "expected the middle item's nominal error"
  }
}

proc divide_all(xs: List[Int], parallel: Bool) [error] -> Result[List[Int]] {
  if parallel {
    xs |> par-map(jobs: 4) { |x| safe_div(x)? }
  } else {
    xs |> map { |x| safe_div(x)? }
  }
}

proc divide_total(xs: List[Int]) [error] -> Result[Map[Str, Int]] {
  xs
    |> par-map(jobs: 4) { |x| safe_div(x)? }
    |> reduce-by(sum: true) { |value| {key: "all", value} }
}

test test_par_map_propagation_fails_the_enclosing_function_like_map {
  let items = [10, 20, 0, 40, 50, 0, 25, 5]
  for parallel in [false, true] {
    if let Err(failure) = divide_all(items, parallel) {
      assert failure is TestError.DivisionByZero
    } else {
      assert false, "expected the stage's first failure as the function's Err"
    }
  }

  assert divide_all([10, 20, 25], true)? == [10, 5, 4]
  if let Err(failure) = divide_total(items) {
    assert failure is TestError.DivisionByZero
  } else {
    assert false, "expected the fused stage's first failure as the function's Err"
  }

  assert divide_total([10, 20])?["all"] == 15
}

# A `return Err(...)` written in the callback itself leaves the enclosing
# function with that `Err`. On a worker the callback's expression runs in the
# worker's root scope, which has no enclosing scope to hand the payload to.
proc reject_zero_in_callback(xs: List[Int], jobs: Int) [error] -> Result[List[Int]] {
  xs |> par-map(jobs:) { |x|
    return Err(TestError.DivisionByZero("callback returned")) when x == 0

    100 / x
  }
}

test test_par_map_callback_return_err_fails_the_enclosing_function {
  for jobs in [1, 4] {
    if let Err(failure) = reject_zero_in_callback([10, 20, 0, 40], jobs) {
      assert failure is TestError.DivisionByZero
      assert failure.message == "callback returned"
    } else {
      assert false, "expected the callback's returned Err"
    }
  }

  assert reject_zero_in_callback([10, 20, 25], 4)? == [10, 5, 4]
}

test test_par_map_uncaught_propagation_traces_the_callers { |ctx|
  let failed = test.run_script(
    ctx,
    """
error Stop = Bad(message: Str)

proc check(x: Int) [error] -> Result[Int] {
  return Err(Stop.Bad(message: "bad item")) when x == 2
  Ok(x)
}

proc check_all(xs: List[Int]) [error] -> Result[List[Int]] {
  xs |> par-map(jobs: 4) { |x| check(x)? }
}

let checked = check_all([1, 2, 3, 4])?
print $checked.len()
""",
  )?
  assert ! failed.success, failed.stderr
  assert failed.status == 3, failed.stderr
  assert "err: " in failed.stderr, failed.stderr
  assert "proc check_all at" in failed.stderr, failed.stderr
  assert "stream stage" not in failed.stderr, failed.stderr
}

test test_par_map_rejects_hidden_writes_on_every_route { |ctx|
  let declarations = r"""var shared = 0
var outer = {items: [0]}
proc write_nested(value: Int) -> Int { outer.items[0] = 0; return value }
proc write(value: Int) -> Int { shared += 1; return value }
proc write_env(value: Int) -> Int { e"XSH_PAR_MAP_WRITE" = "changed"; return value }
proc write_path(value: Int) -> Int { env.PATH.append(p"/xsh-par-map")?; return value }
proc writer() -> Proc { return write }
let erased = writer()
"""
  for body in [
    "write(item)",
    "write_nested(item)",
    "let _ = erased.call(item)?; item",
    "write_env(item)",
    "write_path(item)",
  ] {
    for route in [
      {input: "[1]", jobs: "2", suffix: ""},
      {input: "[1, 2]", jobs: "1", suffix: ""},
      {input: "[1, 2]", jobs: "2", suffix: ""},
      {input: "[1, 2]", jobs: "2", suffix: " |> reduce-by(sum: true) { |n| {key: \"all\", value: n} }"},
    ] {
      let source = declarations + "let _ = " + route.input + " |> par-map(jobs: " + route.jobs + ") { |item| " + body + " }" + route.suffix + "\n"
      test.expect(ctx, source, status: 3, stderr: ["par-map-captured-write"])?
    }
  }
}

test test_par_map_only_rejects_writes_that_execute { |ctx|
  test.expect(ctx, r"""
var shared = 4
proc choose(value: Int) -> Int {
  if value < 0 { shared = value }
  return shared + value
}
proc private_env(value: Int) -> Int {
  e"XSH_PAR_MAP_PRIVATE" = "changed"
  return value
}
for jobs in [1, 2] {
  let items = [1, 2] |> par-map(jobs: jobs) { |item|
    var local = choose(item)
    local += 1
    env ({XSH_PAR_MAP_PRIVATE: "inner"}) { private_env(local) }?
  }
  assert items == [6, 7]
}
assert shared == 4
assert env.get_or("XSH_PAR_MAP_PRIVATE", "absent")? == "absent"
shared = 3
assert shared == 3
""", status: 0)?
}

test test_nested_par_map_cannot_write_the_outer_items_private_environment { |ctx|
  test.expect(ctx, r"""
proc store(value: Int) -> Int { e"XSH_PAR_MAP_OUTER" = "changed"; return value }
let result = [1] |> par-map(jobs: 1) { |outer|
  env ({XSH_PAR_MAP_OUTER: "private"}) {
    let items = [outer] |> par-map(jobs: 1) { |item| store(item) }
    items[0]
  }?
}
assert result == [1]
""", status: 3, stderr: ["par-map-captured-write"])?
}

test test_par_map_tracing_rejects_an_erased_write { |ctx|
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/hidden.xsh"
  script.write(r"""
var shared = 0
proc write() { shared = 1 }
proc writer() -> Proc { return write }
let erased = writer()
let _ = [1, 2] |> par-map(jobs: 2) { |item| let _ = erased.call()?; item }
""")
  let traced = run.capture --text "xsht" trace $script
  assert !traced.status.ok
  assert "par-map-captured-write" in traced.stderr, traced.stderr
}

pure same(value) { value }

pure call_each(items) {
  items |> par-map(jobs: 2) { |item| same(item) }
}

pure try_each(items) {
  items |> par-map(jobs: 2) { |item|
    let kept = item
    try { same(kept) }
  }
}

proc queue_each(value) {
  var kept = [value]
  for item in [1, 2].to_queue() |> par-map(jobs: 1) { |_| same(value) } {
    kept += [item]
  }

  Ok(kept)
}

test test_par_map_workers_keep_the_type_bindings_of_a_generic_function {
  assert call_each(["a", "b"]) == ["a", "b"]
  assert call_each([1, 2]) == [1, 2]
  assert try_each(["a", "b"]) == [Ok("a"), Ok("b")]
  assert queue_each("a")? == ["a", "a", "a"]
}
