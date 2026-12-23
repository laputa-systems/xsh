test test_generic_calls_accept_ordinary_driver_block_locals { |ctx|
  for fixture in [
    {body: "if true { var value = 1; value = 2; print (identity(value)) }", output: ["2"]},
    {body: "if true { var value = 10; print (identity(value)); value = 20; print (identity(value)); value = 30; print (identity(value)) }", output: ["10", "20", "30"]},
    {body: "if true { var value: Int = 1; value = 2; print (identity(value)) }", output: ["2"]},
    {body: "if true { let value = 2; print (identity(value)) }", output: ["2"]},
    {body: "if true { var value = 1; if false { value = 2 } else { value = 3 }; print (identity(value)) }", output: ["3"]},
    {body: "if true { var value = 1; value = 2; if true { var value = 3; value = 4; print (identity(value)) }; print (identity(value)) }", output: ["4", "2"]},
    {body: "for item in [3, 4] { var value = 1; value = value + item; print (identity(value)) }", output: ["4", "5"]},
    {body: "if true { var value = \"one\"; value = \"two\"; print (identity(value)) }", output: ["two"]},
    {body: "if true { var value = false; value = true; print (identity(value)) }", output: ["true"]},
  ] {
    let result = test.expect(ctx, "pure identity(value) { value }\n" + fixture.body + "\n", status: 0)?
    assert result.stdout == fixture.output.join("\n") + "\n", result.stdout
    assert result.stderr == "", result.stderr
  }
}

test test_generic_driver_local_argument_preserves_existing_boundaries { |ctx|
  let accepted = test.expect(ctx, """
pure identity(value) { value }
var value = 1
value = 2
print (identity(value))
proc local() [io] { var value = 3; value = 4; print (identity(value)) }
local()
let present: Int? = 5
if let n = present { print (identity(n)) }
""", status: 0)?
  assert accepted.stdout == "2\n4\n5\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr

  let rejected = test.expect(ctx, """
pure identity(value) { value }
if true { var value: Int = 1; value = "wrong"; print (identity(value)) }
""", status: 2, stderr: ["check.type-mismatch", "expected Int, found Str"])?
  assert rejected.stdout == "", rejected.stdout
}

test test_generic_calls_accept_hoisted_driver_block_locals { |ctx|
  for fixture in [
    {body: "print (pair(value, b: 2))", output: "5\n"},
    {body: "print (pair(b: 2, a: value))", output: "5\n"},
    {body: "print (pair(7, b: value))", output: "7\n"},
    {body: "print (value |> identity(_))", output: "5\n"},
    {body: "print (identity(identity(value)))", output: "5\n"},
    {body: "print (identity(value + 1))", output: "6\n"},
    {body: "print (identity(if value > 1 { value } else { 0 }))", output: "5\n"},
  ] {
    for declaration in ["let value = 5", "var value = 1; value = 5"] {
      let source = "pure identity(value) { value }\npure pair(a, b) { a }\nif true { " + declaration + "; " + fixture.body + " }\n"
      let result = test.expect(ctx, source, status: 0)?
      assert result.stdout == fixture.output, source + result.stdout
      assert result.stderr == "", result.stderr
    }
  }
}

test test_generic_calls_accept_reads_through_driver_locals { |ctx|
  let body = """print (identity(rows[1]).len())
print (identity(rows[1][0]))
print (identity(rows[-1][-1]))
print (identity(rows[0..1]).len())
print (identity(rows.len()))
print (identity(word.upper()))
print ([identity(row) for row in rows].len())
print ([identity(row.len()) for row in rows][1])
print ([identity(item) for row in rows for item in row][2])
"""
  for declarations in [
    "let rows = [[3], [4, 5]]\nlet word = \"b\"\n",
    "var rows = [[1], [2]]\nrows = [[3], [4, 5]]\nvar word = \"a\"\nword = \"b\"\n",
  ] {
    for source in [declarations + body, "if true {\n" + declarations + body + "}\n"] {
      let result = test.expect(ctx, "pure identity(value) { value }\n" + source, status: 0)?
      assert result.stdout == "2\n4\n5\n1\n2\nB\n2\n2\n5\n", source + result.stdout
      assert result.stderr == "", result.stderr
    }
  }
}
