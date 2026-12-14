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

test test_slash_joins_a_path_with_a_name { |ctx|
  let source = r"""let root = p"/opt"
let name = "bin"
let sub = p"tools"
let a = root / name
let b = root / sub / "x"
pure under(dir: Path, leaf: Str) -> Path { dir / leaf }
let c = under(root, "share")
let same = fp"{root}/{name}" == root / name
print $a $b $c $same
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "/opt/bin /opt/tools/x /opt/share true\n", ran.stdout
  check_clean(ctx, "path_join", source)
  # Text stays text: `/` on two Strs is still an error, as is a non-name.
  let text = test.run_script(ctx, "let a = \"x\"\nlet b = a / \"y\"\n")?
  assert text.status == 2, text.stderr
  assert "`/` is not defined for Str" in text.stderr, text.stderr
  let number = test.run_script(ctx, "let c = p\"/opt\" / 3\n")?
  assert number.status == 2, number.stderr
  assert "`/` joins a Path with a Str or Path, found Int" in number.stderr, number.stderr
}

test test_if_after_a_control_statement_is_its_guard { |ctx|
  let source = r"""proc sign(n: Int) -> Int {
  return -1 if n < 0
  return if n > 10 { 2 } else { 1 } if n > 0
  0
}
print ${sign(-4)} ${sign(3)} ${sign(30)} ${sign(0)}
for i in [1, 2, 3, 4, 5] {
  continue if i == 2
  break when i == 4
  print $i
}
let found = loop {
  break if true { "value" } else { "other" }
}
print $found
proc half(n: Int) -> Result[Int] {
  fail "odd" if n % 2 == 1
  Ok(n / 2)
}
print ${half(8)?} ${half(3) ?? -1}
exit 3 if sign(5) == 1
print unreachable
"""
  let ran = test.expect(ctx, source, status: 3)?
  assert ran.stdout == "-1 1 2 0\n1\n3\nvalue\n4 -1\n", ran.stdout
  check_clean(ctx, "if_guard", source)
  # After a bare `return`, `if` begins the value: the guard is `when`.
  let bare = test.run_script(ctx, "let ready = true\nproc f() { return if ready }\nf()\n")?
  assert bare.status == 2, bare.stderr
}
