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
