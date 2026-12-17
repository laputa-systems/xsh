test test_generic_call_uses_the_reassigned_driver_local { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(v) { v }
if true {
  var value = 1
  value = 2
  print ${identity(value)}
}
""",
    status: 0,
    stdout: ["2"],
  )?
  assert output.stderr == "", output.stderr
}

test test_generic_call_with_reassigned_top_level_and_proc_bindings { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(v) { v }
var top = 1
top = 3
print ${identity(top)}
proc control() [io] {
  var local = 2
  local = 4
  print ${identity(local)}
}
control()
""",
    status: 0,
    stdout: ["3", "4"],
  )?
  assert output.stderr == "", output.stderr
}
