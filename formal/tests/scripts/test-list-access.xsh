# Generated from Xsh.Semantics.ListAccess; do not edit the observations by hand.
test test_lean_list_access_literal_positive { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nprint \"before\"\nprint (values[1])\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n20\nafter\n", output.stdout
}

test test_lean_list_access_literal_negative { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nprint \"before\"\nprint (values[-1])\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n30\nafter\n", output.stdout
}

test test_lean_list_access_literal_negative_length { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nprint \"before\"\nprint (values[-3])\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n10\nafter\n", output.stdout
}

test test_lean_list_access_literal_zero { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nprint \"before\"\nprint (values[0])\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n10\nafter\n", output.stdout
}

test test_lean_list_access_computed_positive { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nlet offset = 1\nprint \"before\"\nprint (values[offset])\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n20\nafter\n", output.stdout
}

test test_lean_list_access_computed_negative { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nlet offset = -1\nprint \"before\"\nprint (values[offset])\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_literal_too_negative { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nprint \"before\"\nprint (values[-4])\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_computed_too_large { |ctx|
  let output = test.expect(ctx, "let values: List[Int] = [10, 20].push(30)\nlet offset = 3\nprint \"before\"\nprint (values[offset])\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_assignment_positive { |ctx|
  let output = test.expect(ctx, "var values: List[Int] = [10, 20].push(30)\nprint \"before\"\nvalues[1] = 99\nprint (json.encode(values)?)\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n[10,99,30]\nafter\n", output.stdout
}

test test_lean_list_access_assignment_computed { |ctx|
  let output = test.expect(ctx, "var values: List[Int] = [10, 20].push(30)\nlet offset = 2\nprint \"before\"\nvalues[offset] = 98\nprint (json.encode(values)?)\nprint \"after\"\n", status: 0)?
  assert output.stdout == "before\n[10,20,98]\nafter\n", output.stdout
}

test test_lean_list_access_assignment_negative_literal { |ctx|
  let output = test.expect(ctx, "var values: List[Int] = [10, 20].push(30)\nprint \"before\"\nvalues[-1] = 97\nprint (json.encode(values)?)\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_assignment_negative_computed { |ctx|
  let output = test.expect(ctx, "var values: List[Int] = [10, 20].push(30)\nlet offset = -1\nprint \"before\"\nvalues[offset] = 96\nprint (json.encode(values)?)\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_assignment_too_large { |ctx|
  let output = test.expect(ctx, "var values: List[Int] = [10, 20].push(30)\nlet offset = 3\nprint \"before\"\nvalues[offset] = 95\nprint (json.encode(values)?)\nprint \"after\"\n", status: 3)?
  assert output.stdout == "before\n", output.stdout
  assert "index-out-of-range" in output.stderr, output.stderr
}

test test_lean_list_access_slice_clamped {
  let values = [10, 20, 30]
  let expected = [10, 20, 30]
  assert values[-8..12] == expected
}

test test_lean_list_access_slice_negative {
  let values = [10, 20, 30, 40]
  let expected = [20, 30]
  assert values[-3..-1] == expected
}

test test_lean_list_access_slice_reversed {
  let values = [10, 20, 30]
  let expected: List[Int] = []
  assert values[2..1] == expected
}

test test_lean_list_access_slice_omitted_start {
  let values = [10, 20, 30]
  let expected = [10, 20]
  assert values[..-1] == expected
}

test test_lean_list_access_slice_omitted_stop {
  let values = [10, 20, 30]
  let expected = [20, 30]
  assert values[1..] == expected
}

test test_lean_list_access_slice_empty {
  let values: List[Int] = []
  let expected: List[Int] = []
  assert values[-2..4] == expected
}
