# Parentheses that change nothing are one more spelling of the expression they
# hold: the checker and the runtime accept them, and the formatter and the
# linter write the canonical form.
type Captured = {status: Status, stdout: Str, stderr: Str}

type Spelling = {written: Str, canonical: Str}

const SPELLINGS: List[Spelling] = [
  {written: "(size + 1) + (2 * size)", canonical: "size + 1 + 2 * size"},
  {written: "(size + 1)", canonical: "size + 1"},
  {written: "((size))", canonical: "size"},
  {written: "(size > 2) and (size < 9)", canonical: "size > 2 and size < 9"},
  {written: "twice((size))", canonical: "twice(size)"},
  {written: "(names.get(9)) ?? names[0]", canonical: "names.get(9) ?? names[0]"},
  {written: "if (size > 2) { size } else { 0 }", canonical: "if size > 2 { size } else { 0 }"},
  {written: "((size + 1) * 2)", canonical: "(size + 1) * 2"},
]

pure program(expression: Str) -> Str {
  r"""const names = ["a", "b"]

pure twice(count: Int) -> Int {
  count * 2
}

let size = names.len() + 1
let shown = """ + expression + r"""

print $shown
"""
}

proc xsht(root: Path, arguments: List[Str]) [process, env, error] -> Result[Captured] {
  cd (root) {
    run.capture --text "xsht" @arguments
  }
}

test test_redundant_parentheses_run_like_their_canonical_form { |ctx|
  for {written, canonical} in SPELLINGS {
    let shown = test.expect(ctx, program(written), status: 0)?
    let expected = test.expect(ctx, program(canonical), status: 0)?
    assert expected.stdout != "", canonical
    assert shown.stdout == expected.stdout, written
    assert shown.stderr == "", shown.stderr
  }
}

test test_redundant_parentheses_have_one_canonical_form { |ctx|
  let root = test.temp_dir(ctx, name: "spellings")?
  let script = fp"{root}/main.xsh"
  for {written, canonical} in SPELLINGS {
    script.write(program(written))
    let checked = xsht(root, ["check", "main.xsh"])?
    assert checked.status.exited_with(0), checked.stderr
    assert "redundant" not in checked.stderr, checked.stderr
    let linted = xsht(root, ["lint", "--only", "lint.redundant-parens", "main.xsh"])?
    assert linted.status.exited_with(1), linted.stderr
    assert "warn[lint.redundant-parens]" in linted.stderr, linted.stderr

    let formatted = xsht(root, ["fmt", "main.xsh"])?
    assert formatted.status.exited_with(0), formatted.stderr
    assert f"let shown = {canonical}\n" in script.read_text()?, script.read_text()?

    script.write(program(written))
    let fixed = xsht(root, ["lint", "--fix", "--only", "lint.redundant-parens", "main.xsh"])?
    assert fixed.status.exited_with(0), fixed.stderr
    assert f"let shown = {canonical}\n" in script.read_text()?, script.read_text()?
  }
}

test test_an_imported_module_may_hold_redundant_parentheses { |ctx|
  let root = test.temp_dir(ctx, name: "modules")?
  let module = r"""##! Doubles numbers.
## Doubles `n`.
export pure twice(n: Int) -> Int {
  (n * 2)
}
"""
  fp"{root}/doubles.xsh".write(module)
  fp"{root}/main.xsh".write("use doubles\nlet shown = doubles.twice(4)\nassert shown == 8\n")
  let checked = xsht(root, ["check", "main.xsh"])?
  assert checked.status.exited_with(0), checked.stderr
  let linted = xsht(root, ["lint", "--only", "lint.redundant-parens"])?
  assert linted.status.exited_with(1), linted.stderr
  assert "doubles.xsh:4:3" in linted.stderr, linted.stderr
  assert "main.xsh:" not in linted.stderr, linted.stderr
}

test test_a_grouping_with_two_readings_is_still_an_error { |ctx|
  for {source, code} in [
    {source: "let a = true\nlet b = false\nassert (a) and b or a\n", code: "check.mixed-logical"},
    {source: "let a: Int? = null\nlet b = (a) ?? 1 == 1\nassert b\n", code: "check.ambiguous-grouping"},
  ] {
    let refused = test.expect(ctx, source, status: 2)?
    assert f"err[{code}]" in refused.stderr, refused.stderr
    assert "redundant" not in refused.stderr, refused.stderr
  }
}
