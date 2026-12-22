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
