# Habits from other languages that XSH accepts with one meaning: each test
# runs the form, checks its output, and checks that `xsht check` accepts the
# source.

proc check_clean(ctx: TestContext, name: Str, source: Str) [fs, process, error] {
  let file = test.temp_file(ctx, name: name + ".xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), name + ":\n" + checked.stderr
}

test test_empty_parentheses_are_the_unit_value { |ctx|
  let source = r"""let r: Result[Int] = Err(error.failure("no"))
match r {
  Ok(_) => ()
  Err(e) => print ${e.message}
}
let done: Unit = ()
proc nothing() -> Unit { () }
nothing()
let results = [Ok(1), Err(error.failure("x"))]
for item in results {
  match item {
    Ok(v) => print $v
    Err(_) => ()
  }
}
print ${done == ()}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "no\n1\ntrue\n", ran.stdout
  check_clean(ctx, "unit_value", source)
}
