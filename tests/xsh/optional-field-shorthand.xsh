type ShorthandVerdict = {verdict: Str?}

pure field_shorthand(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> any .verdict != null and .verdict != "a"
}

pure field_block(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> any { |node| node.verdict != null and node.verdict != "a" }
}

pure field_all_shorthand(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> all .verdict != null and .verdict != "a"
}

pure field_all_block(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> all { |node| node.verdict != null and node.verdict != "a" }
}

pure field_where_shorthand(nodes: List[ShorthandVerdict]) -> Int {
  nodes |> where .verdict != null and .verdict != "a" |> count()
}

pure field_where_block(nodes: List[ShorthandVerdict]) -> Int {
  nodes |> where { |node| node.verdict != null and node.verdict != "a" } |> count()
}

pure field_null_or_shorthand(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> any .verdict == null or .verdict == "a"
}

pure field_null_or_block(nodes: List[ShorthandVerdict]) -> Bool {
  nodes |> any { |node| node.verdict == null or node.verdict == "a" }
}

pure item_shorthand(items: List[Str?]) -> Bool {
  items |> any . != null and . != "a"
}

pure item_block(items: List[Str?]) -> Bool {
  items |> any { |item| item != null and item != "a" }
}

pure item_implicit_block(items: List[Str?]) -> Bool {
  items |> any { . != null and . != "a" }
}

pure handler_shorthand(value: Result[Bool, ShorthandVerdict]) -> Bool {
  value ?? { .verdict != null and .verdict != "a" }
}

pure handler_block(value: Result[Bool, ShorthandVerdict]) -> Bool {
  value ?? { |failure| failure.verdict != null and failure.verdict != "a" }
}

test test_optional_field_shorthand_lowers_like_the_block {
  let cases: List[List[ShorthandVerdict]] = [
    [],
    [ShorthandVerdict(null)],
    [ShorthandVerdict("a")],
    [ShorthandVerdict("b")],
    [ShorthandVerdict(null), ShorthandVerdict("a")],
    [ShorthandVerdict("a"), ShorthandVerdict("b")],
  ]
  for nodes in cases {
    assert field_shorthand(nodes) == field_block(nodes)
    assert field_all_shorthand(nodes) == field_all_block(nodes)
    assert field_where_shorthand(nodes) == field_where_block(nodes)
    assert field_null_or_shorthand(nodes) == field_null_or_block(nodes)
  }
  assert ! field_shorthand([ShorthandVerdict(null)])
  assert ! field_shorthand([ShorthandVerdict("a")])
  assert field_shorthand([ShorthandVerdict("a"), ShorthandVerdict("b")])

  let item_cases: List[List[Str?]] = [
    [],
    [null],
    ["a"],
    ["b"],
    [null, "a"],
    ["a", "b"],
  ]
  for items in item_cases {
    assert item_shorthand(items) == item_block(items)
    assert item_shorthand(items) == item_implicit_block(items)
  }
  assert ! item_shorthand([null])
  assert ! item_shorthand(["a"])
  assert item_shorthand(["a", "b"])

  let handler_cases: List[Result[Bool, ShorthandVerdict]] = [
    Ok(true),
    Ok(false),
    Err(ShorthandVerdict(null)),
    Err(ShorthandVerdict("a")),
    Err(ShorthandVerdict("b")),
  ]
  for value in handler_cases {
    assert handler_shorthand(value) == handler_block(value)
  }
  assert handler_shorthand(Ok(false)) == false
  assert handler_shorthand(Err(ShorthandVerdict(null))) == false
  assert handler_shorthand(Err(ShorthandVerdict("a"))) == false
  assert handler_shorthand(Err(ShorthandVerdict("b"))) == true
}

test test_lint_item_shorthand_fix_still_checks_and_runs { |ctx|
  let source = r"""type LintVerdict = {verdict: Str?}

pure lint_any(nodes: List[LintVerdict]) -> Bool {
  nodes |> any { |node| node.verdict != null and node.verdict != "a" }
}

pure lint_where(nodes: List[LintVerdict]) -> Int {
  nodes |> where { |node| node.verdict != null and node.verdict != "a" } |> count()
}

pure lint_handler(value: Result[Bool, LintVerdict]) -> Bool {
  value ?? { |failure| failure.verdict != null and failure.verdict != "a" }
}

let nodes = [LintVerdict(null), LintVerdict("a"), LintVerdict("b")]
print ${lint_any(nodes)} ${lint_where(nodes)} ${lint_handler(Err(LintVerdict("b")))}
"""
  let candidate = test.temp_file(ctx, name: "item-shorthand-null-compare.xsh", contents: bytes.from_text(source))?
  let fixed = run.capture --text "xsht" lint --fix --only lint.prefer-item-shorthand $candidate
  assert fixed.status.exited_with(0), fixed.stderr
  let rewritten = candidate.read_text()?
  assert "|node|" not in rewritten, rewritten
  assert "|failure|" not in rewritten, rewritten
  assert "any .verdict != null and .verdict != \"a\"" in rewritten, rewritten
  assert "where .verdict != null and .verdict != \"a\"" in rewritten, rewritten
  assert "?? { .verdict != null and .verdict != \"a\" }" in rewritten, rewritten
  let checked = run.capture --text "xsht" check $candidate
  assert checked.status.exited_with(0), checked.stderr
  let executed = run.capture --text "xsh" $candidate
  assert executed.status.exited_with(0), executed.stderr
  assert executed.stdout == "true 1 true\n", executed.stdout
}
