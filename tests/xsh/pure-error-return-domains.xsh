error PureReturnProblem = Stopped

pure pure_return_problem() -> Error {
  PureReturnProblem.Stopped()
}

pure pure_return_attempt(flag, value) {
  return Err(pure_return_problem()) when flag
  Ok(value)
}

pure pure_return_string(flag: Bool, value: Int) -> Result[Int, Str] {
  return Err("stop") when flag
  Ok(value)
}

pure propagate_integer(value: Int) -> Result[Int, Int] {
  if value >= 0 { return Err(value)? }
  Ok(value)
}

test direct_propagation_checks_the_declared_error_payload { |ctx|
  assert if let Err(problem) = propagate_integer(7) { problem == 7 } else { false }
  assert if let Ok(value) = propagate_integer(-1) { value == -1 } else { false }
  let source = r"""pure attempt(value: Int) -> Result[Int, Str] {
  return Err(value)?
}
"""
  let output = test.expect(ctx, source, status: 2, stderr: ["[check.try-error]"])?
  assert "compact.indexed-build" not in output.stderr, output.stderr
}

test pure_error_returns_preserve_explicit_payloads_and_nominal_errors {
  let integer: Result[Int] = pure_return_attempt(false, 7)
  let word: Result[Str] = pure_return_attempt(false, "kept")
  assert integer == Ok(7)
  assert word == Ok("kept")
  assert pure_return_attempt(true, 7) is Err(_)
  assert if let Err(problem) = pure_return_string(true, 7) { problem == "stop" } else { false }
}

test pure_error_returns_reject_incompatible_payloads_during_check { |ctx|
  for source in [
    r"""pure attempt(flag, value) {
  if flag { return Err("stop") }
  Ok(value)
}
let result = attempt(true, 7)
""",
    r"""pure attempt(flag, value) {
  if flag { return Err("stop") }
  if !flag { return Err(error.failure("structured")) }
  Ok(value)
}
let result = attempt(true, 7)
""",
    r"""pure attempt(flag: Bool, value: Int) {
  if flag { return Err("stop") }
  Ok(value)
}
let result = attempt(true, 7)
match result { Err(problem) => print $problem.message; Ok(_) => print "unexpected" }
""",
  ] {
    let output = test.expect(ctx, source, status: 2, stderr: ["[check.type-mismatch]"])?
    assert "compact.indexed-build" not in output.stderr, output.stderr
  }
}
