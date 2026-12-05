pure wide_tail(value: Int, scale: Int) -> Int {
  value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
}

pure wide_return(value: Int, scale: Int) -> Int {
  return value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
}

pure wide_branch(value: Int, scale: Int) -> Int {
  if value >= 0 {
    return value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
  }
  0 - value
}

pure wide_loop(values: List[Int], scale: Int) -> Int {
  for value in values {
    if value != 0 {
      return value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
    }
  }
  0
}

proc wide_proc(value: Int, scale: Int) -> Int {
  value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
}

pure at_limit(value: Int) -> Int {
  value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value
}

pure wide_bool(value: Int) -> Bool {
  (value % 2 == 0 and value * 2 > 0 and value % 3 == 0 and value % 5 == 0 and value % 7 == 0) or value % 11 == 1
}

test test_wide_results_match_direct_arithmetic {
  for value in [0, 1, -3, 7, 1000003] {
    let expected = 16 * value + value * 5
    assert wide_tail(value, 5) == expected, f"tail {value}"
    assert wide_return(value, 5) == expected, f"return {value}"
    assert wide_proc(value, 5) == expected, f"proc {value}"
    assert wide_loop([0, value], 5) == expected, f"loop {value}"
    assert at_limit(value) == 16 * value, f"at limit {value}"
    if value >= 0 {
      assert wide_branch(value, 5) == expected, f"branch {value}"
    } else {
      assert wide_branch(value, 5) == 0 - value, f"branch {value}"
    }
  }
  assert wide_loop([0, 0], 5) == 0
}

test test_wide_bool_results_short_circuit {
  for sample in [
    {value: 0, expected: false},
    {value: 420, expected: true},
    {value: 12, expected: true},
    {value: 9223372036854775807, expected: false},
  ] {
    assert wide_bool(sample.value) == sample.expected, f"{sample.value}"
  }
}

test test_wide_results_report_failures_at_their_operator { |ctx|
  let expression = "value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value"
  let call = "print \${outer(2)}\n"
  let outer = "proc outer(value: Int) -> Int {\n  wide(value, 9223372036854775807) + 1\n}\n"
  for form in [
    {name: "tail", body: "pure wide(value: Int, scale: Int) -> Int {\n  " + expression + "\n}\n", location: ":2:67-2:80"},
    {name: "return", body: "pure wide(value: Int, scale: Int) -> Int {\n  return " + expression + "\n}\n", location: ":2:74-2:87"},
    {name: "branch", body: "pure wide(value: Int, scale: Int) -> Int {\n  if value > 0 {\n    return " + expression + "\n  }\n  0\n}\n", location: ":3:76-3:89"},
    {name: "proc", body: "proc wide(value: Int, scale: Int) -> Int {\n  " + expression + "\n}\n", location: ":2:67-2:80"},
    {name: "binding", body: "pure wide(value: Int, scale: Int) -> Int {\n  let result = " + expression + "\n  result\n}\n", location: ":2:80-2:93"},
  ] {
    let output = test.expect(
      ctx,
      form.body + outer + call,
      status: 3,
      stderr: ["err: integer-overflow: integer overflow", form.location],
    )?
    assert output.stdout == "", f"{form.name}: {output.stdout}"
  }
}

test test_wide_results_evaluate_left_before_right { |ctx|
  let output = test.expect(
    ctx,
    r"""pure wide(value: Int, zero: Int) -> Int {
  value * 4611686018427387904 + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value / zero
}
print ${wide(2, 0)}
""",
    status: 3,
    stderr: ["err: integer-overflow: integer overflow", ":2:3-2:30"],
  )?
  assert output.stdout == "", output.stdout
  let predicate = test.expect(
    ctx,
    r"""pure wide(value: Int) -> Bool {
  (value % 2 == 0 and value * 2 > 0 and value % 3 == 0 and value % 5 == 0 and value % 7 == 0) or value % 11 == 1
}
print ${wide(4611686018427387904)}
""",
    status: 3,
    stderr: ["err: integer-overflow: integer overflow", ":2:23-2:32"],
  )?
  assert predicate.stdout == "", predicate.stdout
  let divided = test.expect(
    ctx,
    r"""pure wide(value: Int, zero: Int) -> Int {
  value * 1 + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value / zero
}
print ${wide(2, 0)}
""",
    status: 3,
    stderr: ["err: division-by-zero: division by zero", ":2:135-2:147"],
  )?
  assert divided.stdout == "", divided.stdout
}
