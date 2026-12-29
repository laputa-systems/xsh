# Forms the parser accepts, and how it groups them: where a line break
# continues an expression, where it ends a statement, and which spellings stay
# ordinary names.

# What `xsht check` printed about a script holding `source`.
proc check_output(ctx: TestContext, source: Str) [fs, process, error] -> Result[Str] {
  let file = test.temp_file(ctx, name: "form.xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  Ok(checked.stderr)
}

# Requires `source` to parse and check with no diagnostic of any severity.
proc expect_checks(ctx: TestContext, source: Str) [fs, process, error] {
  let stderr = check_output(ctx, source)?
  assert rx"(?m)^(err|warn|note)\[".captures(stderr).is_empty(), f"{source}: {stderr}"
}

# Requires `source` to get past the lexer and the parser. The checker may
# still reject it: these scripts name things they do not declare.
proc expect_parses(ctx: TestContext, source: Str) [fs, process, error] {
  let stderr = check_output(ctx, source)?
  assert "[parse." not in stderr, f"{source}: {stderr}"
  assert "[lex." not in stderr, f"{source}: {stderr}"
}

test test_language_fixture_parses_with_comments_procs_and_pures { |ctx|
  let source = p"tests/fixtures/syntax/valid/language.xsh".read_text()?
  for fragment in ["# ", "proc ", "pure "] {
    assert fragment in source, fragment
  }

  expect_checks(ctx, source)
}

test test_markdown_headings_in_a_string_are_not_doc_comments { |ctx|
  expect_checks(ctx, "\nlet report = \"# Manager\\n\\n## North-star impact\\n\\nfixture\\n\\n## task-tags\\n\"\n")
}

test test_keywords_are_schema_and_record_field_labels { |ctx|
  expect_checks(ctx, "type Accum = {run: Int, lines: List[Str]}\nlet rec: Accum = {run: 0, lines: []}\n")
}

test test_reserved_words_are_record_fields { |ctx|
  expect_parses(ctx, "let rec = {run: 0, lines: []}\n")
}

# A brace or quote inside a nested raw, block, or formatted string does not
# end the interpolation that holds it.
test test_nested_interpolation_boundaries { |ctx|
  expect_parses(
    ctx,
    "\nlet label = f\"{ {raw: r\"}\", triple: \"\"\"}\"\"\", nested: f\"{ {brace: \"}\"} .brace }\"}.nested }\"\nrun echo \"\${{name: f\"{1}\", text: \"}\"} .name}\"\n",
  )
}

test test_pipeline_value_calls_take_plain_receivers_result_tails_and_named_blocks { |ctx|
  expect_checks(
    ctx,
    """
let parts = "a,b" |> split(",")
let selected = [{value: "b"}] |> where { |entry| entry.value == "b" } |> first()?
let first = ["a", "b"] |> get(0)?
""",
  )
}

test test_leading_operator_continues_the_previous_line { |ctx|
  test.expect(ctx, "let x = 1\n+ 2\nprint \$x\n", status: 0, stdout: ["3"])?
}

test test_trailing_operator_continues_onto_the_next_line { |ctx|
  test.expect(ctx, "let x = 1 +\n2\nprint \$x\n", status: 0, stdout: ["3"])?
}

test test_chained_comparisons_continue_across_newlines { |ctx|
  test.expect(
    ctx,
    "let x = 5\nlet y = 1\nlet ok = x > 0\nand x < 10\nand y != 0\nprint \$ok\n",
    status: 0,
    stdout: ["true"],
  )?
}

test test_newline_without_an_operator_ends_the_statement { |ctx|
  test.expect(ctx, "let x = 1\nlet y = 2\nprint \$x \$y\n", status: 0, stdout: ["1 2"])?
}

# A line that begins with a token that can start a statement is its own
# statement, never an operand of the line above: the checker reports exactly
# that line as an unused value.
test test_line_starting_with_a_statement_token_starts_a_new_statement { |ctx|
  let cases = [
    {line: "-1", carets: "^^", code: "check.ignored-result"},
    {line: "is_ok(1)", carets: "^^^^^^^^", code: "check.bool-statement"},
  ]
  for {line, carets, code} in cases {
    let stderr = check_output(
      ctx,
      f"pure is_ok(n: Int) -> Bool {{ n == 1 }}\nlet value = 1\n{line}\nlet same: Int = value\n",
    )?
    assert "[parse." not in stderr, f"{line}: {stderr}"
    assert f"err[{code}]" in stderr, f"{line}: {stderr}"
    assert f":3:1\n  {line}\n  {carets} " in stderr, f"{line}: {stderr}"
    assert stderr.split("err[").len() == 2, f"{line}: {stderr}"
  }
  for {line, carets} in [{line: "/tmp/x", carets: "^^^^^^"}, {line: "./x", carets: "^^^"}] {
    let stderr = check_output(ctx, f"let value = 1\n{line}\nlet same: Int = value\n")?
    assert stderr.split("err[").len() == 2, f"{line}: {stderr}"
    assert "err[parse.bare-path-literal]" in stderr, f"{line}: {stderr}"
    assert f":2:1\n  {line}\n  {carets} " in stderr, f"{line}: {stderr}"
  }
}

test test_parenthesized_expression_spans_lines { |ctx|
  expect_parses(ctx, "let x = (1 +\n2)\n")
  test.expect(ctx, "let x = (1 +\n2) * 2\nprint \$x\n", status: 0, stdout: ["6"])?
}

test test_expression_suffixes_after_stages_allow_spaces { |ctx|
  for source in ["xs |> first .name\n", "let selected = xs |> first [0]\n", "let item = xs[(f()) ?]\n", "let part = xs[y is a .. ]\n"] {
    expect_parses(ctx, source)
  }
}

test test_calls_in_value_context_can_use_spaces { |ctx|
  for source in ["f(1, 2)\n", "let value = f (1, 2)\n", "print (f(1, 2))\n", "f().field (1, 2)\n", "f.field(1, 2)\n", "f.field (1)\n", "let value = f ?.name\n", "f.field when ready\n", "f -1\n", "f - 1\n"] {
    expect_parses(ctx, source)
  }
  test.expect(ctx, "pure sum(left: Int, right: Int) -> Int { left + right }\nlet total = sum (1, 2)\nprint \$total\n", status: 0, stdout: ["3"])?
}

test test_command_names_and_core_dot_arguments_preserve_spacing { |ctx|
  expect_parses(ctx, "f .name\nf . name\nf.field .name\nprint. name\n")
  let stderr = check_output(ctx, "proc show(value: Str) { print \$value }\nshow .name\n")?
  assert "unresolved proc command `show.name`" in stderr, stderr
  let print_stderr = check_output(ctx, "print .name .field\n")?
  assert "[check.bare-print-ident]" in print_stderr, print_stderr
  assert "[check.unresolved-proc-command]" not in print_stderr, print_stderr
}

test test_env_without_a_block_uses_proc_command_rules { |ctx|
  expect_parses(ctx, "env foo\nenv . name\n")
}

test test_context_scope_calls_end_before_a_trailing_operator { |ctx|
  expect_parses(ctx, "cd (x) { } < []\n")
  expect_parses(ctx, "env (x) { } < []\n")
}

test test_stage_arguments_can_precede_grouped_inline_expressions { |ctx|
  expect_parses(ctx, "let ordered = xs |> sort-by(desc: reverse) (if .runtime_seconds <= 0 { 0 } else { .runtime_seconds })\n")
}

test test_bare_minus_command_arguments_preserve_source_adjacency { |ctx|
  expect_parses(ctx, "f -\nf -#comment\nf -1\nf - 1\n")
  test.expect(ctx, "print -\nprint -#comment\n", status: 0, stdout: ["-", "-"])?
  expect_parses(ctx, "let result = values |> drop - - value\nrun.bytes --accept= 5s --timeout= y --cpumax= a target ? |> drop - - value\n")
}

test test_run_option_values_leave_following_words_as_command_arguments { |ctx|
  expect_parses(ctx, "run --accept= spawn - ! value? (\n@y ) ;\n")
  expect_parses(ctx, "guard let items = run --accept= spawn process.command_argv(a, b) --timeout= 1h --cpumax= a (\ne\"HOME\" ) ? else { }\nexport stream b ( ) -> b { }\n")
}

test test_block_parameters_and_duration_patterns_parse { |ctx|
  for source in ["let block = { ; | c ,\n value | c }\n", "let matches = value is 10ms\n"] {
    expect_parses(ctx, source)
  }
}

test test_list_literal_spans_lines { |ctx|
  test.expect(ctx, "let xs = [\n1,\n2,\n3\n]\nprint \${xs.len()}\n", status: 0, stdout: ["3"])?
}

test test_record_literal_spans_lines { |ctx|
  test.expect(ctx, "let r = {\na: 1,\nb: 2,\n}\nprint \${r.a + r.b}\n", status: 0, stdout: ["3"])?
}

# The exhaustive match proves the declaration has exactly these variants.
test test_enum_declaration_spans_lines { |ctx|
  test.expect(
    ctx,
    r"""enum T {
  A,
 B,
 C(Int),
}
for value in [A, B, C(3)] {
  match value {
    A => print a
    B => print b
    C(n) => print $n
  }
}
""",
    status: 0,
    stdout: ["a\nb\n3"],
  )?
}

test test_enum_declaration_with_payload_variants_spans_lines { |ctx|
  test.expect(
    ctx,
    r"""enum Tok {
  TNum(Float),
 TStr(Str),
 TOp(Str),
 TEOF,
}
for token in [TNum(1.5), TStr("s"), TOp("+"), TEOF] {
  match token {
    TNum(number) => print $number
    TStr(text) => print $text
    TOp(operator) => print $operator
    TEOF => print eof
  }
}
""",
    status: 0,
    stdout: ["1.5\ns\n+\neof"],
  )?
}

# A one-variant `enum` is still a nominal type, and `type NAME = Other` with
# an identifier on the right stays an alias for it.
test test_singleton_enum_is_nominal_and_an_identifier_alias_names_it { |ctx|
  test.expect(
    ctx,
    r"""enum Token { Present(Str), }
type Alias = Token
let token: Alias = Present("x")
let same: Token = token
match same {
  Present(text) => print $text
}
""",
    status: 0,
    stdout: ["x"],
  )?
}

test test_plus_concatenates_strings { |ctx|
  test.expect(ctx, "let x = \"a\" + \"b\"\nprint \$x\n", status: 0, stdout: ["ab"])?
}

test test_plus_concatenates_a_chain_of_strings { |ctx|
  test.expect(ctx, "let x = \"a\" + \"b\" + \"c\"\nprint \$x\n", status: 0, stdout: ["abc"])?
}

test test_command_arguments_take_call_and_index_chains { |ctx|
  test.expect(
    ctx,
    "proc main() {\n  let c = {stderr: \"err\\n\"}\n  print c.stderr.trim()\n}\n\nmain()\n",
    status: 0,
    stdout: ["err"],
  )?
  test.expect(
    ctx,
    "proc main() {\n  let c = {stderr: \"err\\n\"}\n  print \${c.stderr.trim()}\n}\n\nmain()\n",
    status: 0,
    stdout: ["err"],
  )?
  expect_parses(ctx, "proc main() {\n  let x = \"hi\"\n  run.status x.trim()\n}\n")
  let grouped = check_output(ctx, "print (\"x\")\n")?
  assert "parse.command-call-expr" not in grouped, grouped
}

test test_type_pattern_arms_follow_unbraced_arm_values { |ctx|
  expect_parses(
    ctx,
    "pure describe(failure: Error) -> Str {\n  match failure {\n    is PermissionDenied => return \"permission_denied\"\n    is NotFound => return \"not_found\"\n    else => return \"other\"\n  }\n}\n",
  )
}

test test_multiline_set_entries_are_one_set_literal_error { |ctx|
  for source in ["let values = {x or\ny for a in xs}\n", "let values = {x +\ny, 1}\n", "let values = {x\n+ y, 1}\n", "run --timeout={x or\ny for a in xs} f\n", "run --timeout={x +\ny, 1}(b: 1) f\n"] {
    let rejected = test.run_script(ctx, source)?
    assert ! rejected.success, source
    assert "err[parse.set-literal]" in rejected.stderr, source + rejected.stderr
  }
}

test test_a_computed_key_without_brackets_is_named { |ctx|
  for row in [
    {source: "let m = {name.upper(): 1 for name in [\"a\"]}\n", key: "[name.upper()]:"},
    {source: "let k = \"a\"\nlet m = {f\"{k}b\": 1, c: 2}\n", key: "[f\"{k}b\"]:"},
  ] {
    let rejected = test.run_script(ctx, row.source)?
    assert ! rejected.success, row.source
    assert "a computed map key needs brackets" in rejected.stderr, rejected.stderr
    assert f"write `{row.key}`" in rejected.stderr, rejected.stderr
    assert rejected.stderr.split("err[").len() == 2, rejected.stderr
  }
}

test test_a_bare_fail_in_a_value_arm_is_named { |ctx|
  let rejected = test.run_script(ctx, """pure f(o: Int?) -> Result[Int] {
  let v = match o {
    null => fail "x"
    n => n
  }
  Ok(v)
}
""")?
  assert ! rejected.success
  assert "write `=> { fail FAILURE }`" in rejected.stderr, rejected.stderr
  assert rejected.stderr.split("err[").len() == 2, rejected.stderr
}

test test_command_words_parse { |ctx|
  for source in ["asrunsert seen == []\n", "f []\n", "f )\n", "pure f() { e { }\n"] {
    expect_parses(ctx, source)
  }
  expect_parses(ctx, "print [] )\n")
}

test test_value_match_arms_keep_separator_forms { |ctx|
  for source in ["let value = match x { E => \"\", 0 => 4 }\n", "let value = match x { E => \"\"\n0 => 4 }\n", "let value = match x { E => { \"\" }, 0 => { 4 } }\n", "let value = match x { E => { \"\" }\n0 => { 4 } }\n"] {
    expect_parses(ctx, source)
  }
}

test test_a_brace_after_an_empty_stage_call_in_a_head_is_the_body { |ctx|
  let xs = [3, 1, 2]
  var total = 0
  for item in xs |> map { |v| v * 2 } |> collect() {
    total += item
  }
  assert total == 12, f"{total}"
  let shape = match xs |> collect() {
    [] => "empty"
    else => "some"
  }
  assert shape == "some", shape
  expect_checks(ctx, "let xs = [1]\nfor x in xs |> sort-by { |c| 0 - c } |> collect() { print $x }\n")
}

# Since a `{` after an empty `()` in a head is the body, a stage block written
# there becomes the loop body and the loop iterates the stage's terminal value.
# Writing the block after the stage name keeps it on the stage.
test test_a_stage_block_after_an_empty_call_in_a_head_is_refused { |ctx|
  let stderr = check_output(ctx, "let xs = [1, 2, 3]\nvar n = 0\nfor x in xs |> count() { |c| c > 1 } {\n  n += 1\n}\n")?
  for expected in ["[check.for-iterator]", "[check.block-params]: this block does not receive parameters", ":3:27"] {
    assert expected in stderr, f"{expected}: {stderr}"
  }
  expect_checks(ctx, "let xs = [1, 2, 3]\nvar n = 0\nfor x in xs |> count { |c| c > 1 } {\n  n += 1\n}\nprint $n\n")
}
