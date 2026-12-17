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
