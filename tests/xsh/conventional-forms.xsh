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
