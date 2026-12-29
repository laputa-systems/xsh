const MIN_INT = 0 - 9223372036854775807 - 1
const MAX_INT = 9223372036854775807
const FOLDED_QUOTIENT = (0 - 7) / 2
const FOLDED_REMAINDER = (0 - 7) % 2
const FOLDED_MIRROR = 7 % (0 - 2)

pure typed_route(op: Str, left: Int, right: Int) -> Int {
  if op == "+" {
    let result = left + right
    return result
  } else if op == "-" {
    let result = left - right
    return result
  } else if op == "*" {
    let result = left * right
    return result
  } else if op == "/" {
    let result = left / right
    return result
  }
  let result = left % right
  result
}

pure returned_route(op: Str, left: Int, right: Int) -> Int {
  if op == "+" {
    return left + right
  } else if op == "-" {
    return left - right
  } else if op == "*" {
    return left * right
  } else if op == "/" {
    return left / right
  }
  left % right
}

pure compound_route(op: Str, left: Int, right: Int) -> Int {
  var value = left
  if op == "+" {
    value += right
  } else if op == "-" {
    value -= right
  } else if op == "*" {
    value *= right
  } else if op == "/" {
    value /= right
  } else {
    value %= right
  }
  value
}

test test_int_routes_truncate_toward_zero {
  for route in ["typed", "returned", "compound"] {
    for sample in [
      {op: "/", left: -7, right: 2, expected: -3},
      {op: "%", left: -7, right: 2, expected: -1},
      {op: "/", left: 7, right: -2, expected: -3},
      {op: "%", left: 7, right: -2, expected: 1},
      {op: "/", left: MIN_INT, right: 2, expected: -4611686018427387904},
      {op: "%", left: MIN_INT, right: 1, expected: 0},
      {op: "%", left: MAX_INT, right: -1, expected: 0},
      {op: "+", left: MAX_INT, right: MIN_INT, expected: -1},
      {op: "*", left: MIN_INT, right: 1, expected: MIN_INT},
    ] {
      let actual = if route == "typed" {
        typed_route(sample.op, sample.left, sample.right)
      } else if route == "returned" {
        returned_route(sample.op, sample.left, sample.right)
      } else {
        compound_route(sample.op, sample.left, sample.right)
      }
      assert actual == sample.expected, f"{route} {sample.left} {sample.op} {sample.right} = {actual}"
    }
  }
}

test test_top_level_compound_assignment_truncates_toward_zero { |ctx|
  # A top-level `name OP= value` is a driver assignment; its failures are the
  # compound cases of test_int_routes_report_each_failure_at_its_operator.
  let output = test.expect(
    ctx,
    "var sum = 9223372036854775807\nsum += -9223372036854775807 - 1\nvar difference = 5\ndifference -= 7\nvar product = -9223372036854775807 - 1\nproduct *= 1\nvar quotient = -7\nquotient /= 2\nvar remainder = -7\nremainder %= 2\nvar mirrored = 7\nmirrored %= -2\nprint f\"{sum} {difference} {product} {quotient} {remainder} {mirrored}\"\n",
    status: 0,
  )?
  assert output.stdout == "-1 -2 -9223372036854775808 -3 -1 1\n", output.stdout
}

test test_int_constants_fold_truncating_division {
  assert FOLDED_QUOTIENT == -3
  assert FOLDED_REMAINDER == -1
  assert FOLDED_MIRROR == 1
  assert (0 - 7) / 2 == -3 and 7 / (0 - 2) == -3
}

pure literal_operand(op: Str, operand: Str) -> Str {
  return "(" + operand + ")" when op in ["*", "/", "%"] and " " in operand
  operand
}

test test_int_return_evaluates_left_before_right { |ctx|
  let output = test.expect(
    ctx,
    r"""pure compute(left: Int, right: Int) -> Int {
  left * 2 + 1 / right
}
print ${compute(9223372036854775807, 0)}
""",
    status: 3,
    stderr: ["err: integer-overflow: integer overflow", ":2:3"],
  )?
  assert output.stdout == "", output.stdout
}

test test_int_routes_report_each_failure_at_its_operator { |ctx|
  for failure in [
    {op: "+", left: "9223372036854775807", right: "1", code: "integer-overflow", message: "integer overflow"},
    {op: "-", left: "0 - 9223372036854775807", right: "2", code: "integer-overflow", message: "integer overflow"},
    {op: "*", left: "9223372036854775807", right: "2", code: "integer-overflow", message: "integer overflow"},
    {op: "/", left: "7", right: "0", code: "division-by-zero", message: "division by zero"},
    {op: "%", left: "7", right: "0", code: "division-by-zero", message: "division by zero"},
    {op: "/", left: "0 - 9223372036854775807 - 1", right: "0 - 1", code: "integer-overflow", message: "integer overflow"},
    {op: "%", left: "0 - 9223372036854775807 - 1", right: "0 - 1", code: "integer-overflow", message: "integer overflow"},
  ] {
    let diagnostic = "err: " + failure.code + ": " + failure.message
    let call = r"print ${apply(" + failure.left + ", " + failure.right + ")}\n"
    let typed = test.expect(
      ctx,
      "pure apply(left: Int, right: Int) -> Int {\n  let result = left " + failure.op + " right\n  return result\n}\n" + call,
      status: 3,
      stderr: [diagnostic, ":2:16"],
    )?
    assert typed.stdout == "", typed.stdout
    let annotated = test.expect(
      ctx,
      "pure apply(left: Int, right: Int) -> Int {\n  let result: Int = left " + failure.op + " right\n  return result\n}\n" + call,
      status: 3,
      stderr: [diagnostic, ":2:21"],
    )?
    assert annotated.stdout == "", annotated.stdout
    let returned = test.expect(
      ctx,
      "pure apply(left: Int, right: Int) -> Int {\n  left " + failure.op + " right\n}\n" + call,
      status: 3,
      stderr: [diagnostic, ":2:3"],
    )?
    assert returned.stdout == "", returned.stdout
    let compound = test.expect(
      ctx,
      "var value = " + failure.left + "\nvalue " + failure.op + "= " + failure.right + "\nprint \$value\n",
      status: 3,
      stderr: [diagnostic, ":2:1"],
    )?
    assert compound.stdout == "", compound.stdout
    let expression = literal_operand(failure.op, failure.left) + " " + failure.op + " " + literal_operand(failure.op, failure.right)
    let literal = test.expect(
      ctx,
      "print \"before\"\n" + r"print ${" + expression + "}\n",
      status: 3,
      stderr: [diagnostic, ":2:9"],
    )?
    assert literal.stdout == "before\n", literal.stdout
    let constant = test.expect(
      ctx,
      "const BAD = " + expression + "\nprint \"ran\"\n",
      status: 2,
      stderr: ["err[check.const]: invalid constant operation or arithmetic overflow", ":1:13"],
    )?
    assert constant.stdout == "", constant.stdout
  }
}

test test_rem_pow2_zero_strength_reduction { |ctx|
  let script = r"""
pure even2(x: Int) -> Bool { x % 2 == 0 }
pure odd2(x: Int) -> Bool { x % 2 != 0 }
pure sym_even4(x: Int) -> Bool { 0 == x % 4 }
pure sym_odd8(x: Int) -> Bool { 0 != x % 8 }
pure neg_eq1(x: Int) -> Bool { x % 2 == 1 }
pure mod3(x: Int) -> Bool { x % 3 == 0 }
pure pow2_62(x: Int) -> Bool { x % 4611686018427387904 == 0 }
let min_i64 = -9223372036854775807 - 1
let vals = [min_i64, min_i64 + 1, -1024, -9, -8, -7, -4, -3, -2, -1, 0, 1, 2, 3, 4, 7, 8, 9, 1024, 4611686018427387904, 9223372036854775807]
for v in vals {
  assert (v % 2 == 0) == even2(v)
  assert (v % 2 != 0) == odd2(v)
  assert (0 == v % 4) == sym_even4(v)
  assert (0 != v % 8) == sym_odd8(v)
  assert (v % 2 == 1) == neg_eq1(v)
  assert (v % 3 == 0) == mod3(v)
  assert (v % 4611686018427387904 == 0) == pow2_62(v)
}
let evens = vals |> where { |v| v % 2 == 0 } |> collect
let odds = vals |> where { |v| 0 != v % 2 } |> collect
assert evens == [min_i64, -1024, -8, -4, -2, 0, 2, 4, 8, 1024, 4611686018427387904]
assert odds == [min_i64 + 1, -9, -7, -3, -1, 1, 3, 7, 9, 9223372036854775807]
assert !neg_eq1(-1)
assert !(-1 % 2 == 1)
assert even2(min_i64)
assert pow2_62(min_i64)
assert !odd2(min_i64)
var calls = 0
proc bump(v: Int) -> Result[Int] { calls += 1; Ok(v) }
assert (bump(4)? % 2 == 0)
assert calls == 1
assert (0 != bump(-3)? % 2)
assert calls == 2
print "ok"
"""
  let default_run = test.expect(ctx, script, status: 0, stdout: ["ok"])?
  assert default_run.stderr == "", default_run.stderr
  let failing = test.expect(ctx, "let _ = (1 / 0) % 2 == 0\n", status: 3, stderr: ["division by zero", ":1:10"])?
  assert failing.stdout == "", failing.stdout
  let overflow = test.expect(ctx, "let m = -9223372036854775807 - 1\nlet _ = (m % -1) == 0\n", status: 3, stderr: ["integer overflow", ":2:10"])?
  assert overflow.stdout == "", overflow.stdout
}
