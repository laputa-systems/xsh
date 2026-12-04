test deep_scalar_arithmetic_and_short_circuit { |ctx|
  let output = test.run_xsh(ctx, r"""
pure calculate(a: Int) -> Int { a + (a + (a + (a + (a + (a + (a + (a + (a + a)))))))) }
pure safe(a: Int, b: Int) -> Bool { a == 0 or (b / a > 1 and a > 0) }
assert calculate(3) == 30
assert safe(0, 9)
assert safe(2, 8)
assert ! safe(3, 3)
""")?
  assert output.status == 0, output.stderr
  assert output.stderr == ""
}

test scalar_overflow_keeps_the_failing_expression { |ctx|
  let output = test.expect(ctx, r"""
pure calculate(a: Int) -> Int { a + (a + (a + (a + (a + (a + (a + (a + (a + a)))))))) }
calculate(9223372036854775807)
""", status: 3, stderr: ["integer-overflow", "a + a"])?
  assert output.stdout == ""
}
