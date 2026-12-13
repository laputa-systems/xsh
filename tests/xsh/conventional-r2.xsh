# Habits from other languages that XSH accepts with one meaning, second
# round: each test runs the form, checks its output, and checks that
# `xsht check` accepts the source.

proc check_clean(ctx: TestContext, name: Str, source: Str) [fs, process, error] {
  let file = test.temp_file(ctx, name: name + ".xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), name + ":\n" + checked.stderr
}

test test_square_type_arguments_may_close_with_angle_in_a_declared_type { |ctx|
  let source = r"""type Group = {name: Str}
type Groups = List[Group>
var groups: Groups = []
groups += [{name: "a"}]
let counts: Map[Int> = {"x": 2}
let nested: Map[Str, List[Int>> = {"y": [3]}
let mixed: List<List[Int>> = [[5]]
proc count(xs: List[Int>) -> Int { xs.len() }
print ${groups[0].name} ${counts["x"]} ${nested["y"][0]} ${mixed[0][0]} ${count([7])}
# `>` and `>=` outside type arguments stay comparisons.
let n = "3"
print ${2 > 1} ${n as Int > 2} ${3 >= 3} ${[1][0] > 0}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "a 2 3 5 1\ntrue true true true\n", ran.stdout
  check_clean(ctx, "square_angle_close", source)
  # Inside an expression a type's `[` closes with `]` only.
  let in_expression = test.run_script(ctx, "let any: Any = [1]\nlet listed = any is List[Int>\n")?
  assert ! in_expression.success, in_expression.stderr
  assert "opened with `[` close with `]`, not `>`" in in_expression.stderr, in_expression.stderr
  # `]` does not close arguments opened with `<`.
  let wrong = test.run_script(ctx, "let xs: List<Int] = [1]\n")?
  assert ! wrong.success, wrong.stderr
  assert "list type arguments opened with `<` close with `>`, not `]`" in wrong.stderr, wrong.stderr
}
