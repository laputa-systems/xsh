# Xsh.Results.Diagnostics.comparison_assertion_message_observations
test test_comparison_assertion_renders_optional_message_and_operands { |ctx|
  for row in [
    {source: "assert 1 + 1 == 3", message: "assertion failed: 1 + 1 == 3"},
    {source: "assert 1 + 1 == 3, \"entrée\"", message: "assertion failed: 1 + 1 == 3: entrée"},
    {source: "assert 1 + 1 == 3, \"\"", message: "assertion failed: 1 + 1 == 3: "},
  ] {
    let output = test.expect(ctx, row.source, status: 3)?
    assert output.stdout == ""
    assert output.stderr.starts_with(f"err: AssertionError.Failed: {row.message}\nleft: 2\nright: 3\n"), output.stderr
  }
}

# Xsh.Results.Diagnostics.captured_integer_comparison_assertion_messages
test test_captured_integer_comparison_assertion_keeps_rendered_operands { |ctx|
  for row in [
    {condition: "assert 1 + 1 == 3", heading: "assertion failed: 1 + 1 == 3"},
    {condition: "assert 1 + 1 == 3, \"entrée\"", heading: "assertion failed: 1 + 1 == 3: entrée"},
    {condition: "assert 1 + 1 == 3, \"\"", heading: "assertion failed: 1 + 1 == 3: "},
  ] {
    let source = f"pure fail() -> Result[Unit, AssertionError] {{ {row.condition} }}\n"
    let output = test.expect(ctx, source + """match fail() {
  Err(AssertionError.Failed {message: message}) => print $message
  Ok(_) => print "unexpected"
}
""", status: 0)?
    assert output.stdout == f"{row.heading}\nleft: 2\nright: 3\n", output.stdout
    assert output.stderr == "", output.stderr
  }
}

test test_comparison_assertion_prints_what_a_result_error_or_variant_holds { |ctx|
  let declarations = """error Fault = Missing(path: Str) | Slow
enum Shape { Dot, Line(Int, Str) }
pure found(n: Int) -> Result[Int, Fault] { if n > 0 { Ok(n) } else { Err(Fault.Missing(path: "/a")) } }
pure shape(n: Int) -> Shape { if n > 0 { .Line(n, "x") } else { .Dot } }
pure plain() -> Result[Unit, Error] { error.fail("no luck") }
"""
  for row in [
    {source: "assert found(1) == Ok(2)", left: "Ok(1)", right: "Ok(2)"},
    {source: "assert found(0) == Ok(2)", left: "Err(Fault.Missing(path: \"/a\"))", right: "Ok(2)"},
    {source: "assert found(1) == Err(Fault.Slow())", left: "Ok(1)", right: "Err(Fault.Slow)"},
    {source: "assert shape(3) == .Dot", left: "Line(3, \"x\")", right: "Dot"},
    {source: "assert [shape(0)] == [Line(1, \"y\")]", left: "[Dot]", right: "[Line(1, \"y\")]"},
    {source: "assert plain() == Ok(())", left: "Err(Error.validation(message: \"no luck\"))", right: "Ok(())"},
  ] {
    let output = test.expect(ctx, declarations + row.source, status: 3)?
    assert f"\nleft: {row.left}\nright: {row.right}\n" in output.stderr, output.stderr
  }
}
