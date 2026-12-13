# Spellings habitual in other languages that XSH accepts with one meaning:
# each test runs the form, checks its output, and checks that `xsht check`
# accepts the source.

proc check_clean(ctx: TestContext, name: Str, source: Str) [fs, process, error] {
  let file = test.temp_file(ctx, name: name + ".xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), name + ":\n" + checked.stderr
}

proc lint_output(ctx: TestContext, name: Str, source: Str) [fs, process, error] -> Str {
  let file = test.temp_file(ctx, name: name + ".xsh", contents: bytes.from_text(source))?
  let linted = run.capture --text --accept=[0, 1] "xsht" lint $file
  linted.stderr
}

test test_else_may_start_the_line_after_the_closing_brace { |ctx|
  let source = r"""let a = 2
if a == 1 {
  print one
}
else if a == 2 {
  print two
}
# a comment between the branches
else {
  print other
}
let size = if a > 5 { "big" }

else { "small" }
print $size
let label = match a {
  2 => if a > 0 { "positive" } else { "other" }
  else => "no"
}
print $label
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "two\nsmall\npositive\n", ran.stdout
  check_clean(ctx, "detached_else", source)
}

test test_a_quoted_identifier_label_names_the_bare_field { |ctx|
  let source = r"""let row = {"file": "x.txt", "n": 1, "type": "t", r"in": 2}
let same = {file: "x.txt", n: 1, type: "t", in: 2}
assert row == same
print ${row.file} ${row.n} ${row.type} ${row.in}
type Entry = {file: Str, size: Int}
let entry: Entry = {"file": "a", "size": 3}
print ${entry.file} ${entry.size}
let counts: Map[Int] = {"a": 1, "b-c": 2, "type": 3}
print ${counts["a"]} ${counts["b-c"]} ${counts["type"]} ${counts.len()}
let keyed = {"a.b": 3, "x-y": 4}
print ${keyed["a.b"]} ${keyed["x-y"]}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "x.txt 1 t 2\na 3\n1 2 3 3\n3 4\n", ran.stdout
  check_clean(ctx, "quoted_labels", source)
}

test test_and_binds_tighter_than_or_and_mixing_them_is_a_lint_warning { |ctx|
  let source = r"""let t = true
let f = false
print ${f and f or t} ${t or f and f} ${f and t or t and f}
print ${(f and f) or t} ${f and (f or t)}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "true true false\ntrue false\n", ran.stdout
  check_clean(ctx, "mixed_logical", source)
  let linted = lint_output(ctx, "mixed_logical_lint", source)
  assert linted.split("warn[check.mixed-logical]").len() - 1 == 4, linted
  # `??` shares the loosest level with `or`, so mixing it stays an error.
  let fallback = test.run_script(ctx, r"""let flag: Bool? = null
print ${flag ?? false or true}
""")?
  assert ! fallback.success, fallback.stderr
  assert "err[check.mixed-logical]" in fallback.stderr, fallback.stderr
}

test test_redundant_parentheses_are_a_lint_warning { |ctx|
  let source = r"""let total = (1 + 2)
let width = try { ("4" as Int) }
print $total ${width ?? 0}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "3 4\n", ran.stdout
  check_clean(ctx, "redundant_parens", source)
  let linted = lint_output(ctx, "redundant_parens_lint", source)
  assert linted.split("warn[check.redundant-parens]").len() - 1 == 2, linted
}
