# What the lexer and parser reject, as `xsht check` reports it: the diagnostic
# code, its message, and the fix it offers.

# What `xsht check` printed about a script holding `source` that it rejected.
proc rejection(ctx: TestContext, source: Str) [fs, process, error] -> Result[Str] {
  let file = test.temp_file(ctx, name: "rejected.xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(2), f"{source}: {checked.stderr}"
  Ok(checked.stderr)
}

# Requires `xsht check` to report `code` as an error for `source`.
proc expect_rejected(ctx: TestContext, source: Str, code: Str) [fs, process, error] {
  let stderr = rejection(ctx, source)?
  assert f"err[{code}]" in stderr, f"{source}: {stderr}"
}

# Requires `source` to get past the lexer and the parser. The checker may
# still reject it: these scripts name things they do not declare.
proc expect_parses(ctx: TestContext, source: Str) [fs, process, error] {
  let file = test.temp_file(ctx, name: "parsed.xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  assert "[parse." not in checked.stderr, f"{source}: {checked.stderr}"
  assert "[lex." not in checked.stderr, f"{source}: {checked.stderr}"
}

test test_bytes_literal_rejects_a_unicode_escape { |ctx|
  expect_rejected(ctx, "let data = b\"\\u{41}\"\n", "lex.invalid-bytes-escape")
}

# Unsupported C-style boolean operators and the `then` keyword must be
# named by a constructive diagnostic that points at the offending token,
# not at the block brace that follows the condition.
test test_c_style_boolean_operators_and_then_are_named { |ctx|
  let cases = [
    {source: "proc main() { if a || b { } }\n", code: "parse.unsupported-boolean-operator", token: "^^"},
    {source: "proc main() { if a && b { } }\n", code: "parse.unsupported-boolean-operator", token: "^^"},
    # A doubled operator is reported whether or not its halves touch.
    {source: "proc main() { if a | | b { } }\n", code: "parse.unsupported-boolean-operator", token: "^^^"},
    {source: "proc main() { if a & & b { } }\n", code: "parse.unsupported-boolean-operator", token: "^^^"},
    {source: "proc main() { if a then { } }\n", code: "parse.unsupported-then", token: "^^^^"},
  ]
  for {source, code, token} in cases {
    let stderr = rejection(ctx, source)?
    assert f"err[{code}]" in stderr, f"{source}: {stderr}"
    # The caret line starts under column 20, where the operator is.
    assert f":1:20\n  {source}                     {token} " in stderr, f"{source}: {stderr}"
  }
}

# The valid `or`/`and` word forms must parse without diagnostics so the
# constructive error does not change valid-program behavior.
test test_word_form_boolean_operators_parse { |ctx|
  for source in ["proc main() { if a or b { } }\n", "proc main() { if a or b and c { } }\n"] {
    expect_parses(ctx, source)
  }
}

# `not` is only the infix `not in`; as a prefix it names `!` once, on the
# keyword, and the operand is still read so nothing else is reported.
test test_prefix_not_names_bang_and_infix_not_in_parses { |ctx|
  for source in ["proc main() { if not done { } }\n", "proc main() { let ok = not f() and g() }\n"] {
    let stderr = rejection(ctx, source)?
    assert f"err[parse.not-prefix]" in stderr, f"{source}: {stderr}"
    assert stderr.split("err[").len() == 2, f"{source}: {stderr}"
    assert ":1:" in stderr and "^^^ XSH negates with `!`" in stderr, f"{source}: {stderr}"
  }
  expect_parses(ctx, "proc main() { if 1 not in [2] { } }\n")
  expect_parses(ctx, "proc main() { let ok = !done and 1 not in [2] }\n")
}

test test_integer_division_spellings_point_at_slash { |ctx|
  for source in ["let quotient = 7 // 2\n", "let quotient = 7 div 2\n"] {
    let stderr = rejection(ctx, source)?
    assert "err[parse.unsupported-integer-division]" in stderr, stderr
    assert "use `/` on Int operands" in stderr, stderr
    assert "help: replace with integer `/` -> /\n" in stderr, stderr
  }

  test.expect(ctx, "let quotient = 7 / 2\nprint \$quotient\n", status: 0, stdout: ["3"])?
}

test test_signal_hook_requires_effects_and_a_duration_option { |ctx|
  expect_rejected(ctx, "on SIGINT {\n}\n", "parse.signal-hook")
  expect_rejected(ctx, "on TERM --pre-cancel=soon [] {\n}\n", "parse.signal-hook")
}

test test_stale_surface_syntax_is_rejected { |ctx|
  for source in ["let label = fmt\"hello\"\n", "let files = glob\"*.rs\"\n", "let ok = not ready\n"] {
    let stderr = rejection(ctx, source)?
    assert "err[parse." in stderr, f"{source}: {stderr}"
  }
}

# The removed schema helper has no special syntax left: its name parses as a
# call, and only name resolution rejects it.
test test_old_schema_helper_name_is_a_plain_call { |ctx|
  let stderr = rejection(ctx, "type Row = {name: Str}\nlet raw = {name: \"demo\"}\nlet row = validate(raw, Row)?\n")?
  assert "err[check.unresolved-call]: unresolved pure function call `validate`" in stderr, stderr
  assert "[parse." not in stderr, stderr
}

# The error-declaration grammar allows one optional initial separator, but
# requires a variant after it and after every later separator.
test test_error_family_requires_variants_after_separators { |ctx|
  for source in [
    "error FetchError =\n",
    "error FetchError = |\n",
    "error FetchError = Busy(message: Str) |",
    "error FetchError = Busy(message: Str) |\n",
    "error FetchError = Busy(message: Str) | # trailing\n",
    "error FetchError = Busy(message: Str) | | Fatal(message: Str)\n",
    "error FetchError =\n  | Busy(message: Str) |\n  | Fatal(message: Str)\n",
    "error FetchError = Busy(message: Str) | # comment\n  | Fatal(message: Str)\n",
    "error FetchError = | | Busy(message: Str)\n",
    "error FetchError = Busy(message: Str) |\n\nproc attempt() -> Result[Int, FetchError] { 42 }\n",
    "error FetchError = \nproc attempt() -> Result[Int, FetchError] { 42 }\n",
  ] {
    let stderr = rejection(ctx, source)?
    assert "err[parse.error-variant]: expected error variant" in stderr, f"{source}: {stderr}"
  }
}

test test_error_family_variant_separators_preserve_valid_declarations { |ctx|
  for source in [
    "error FetchError = Busy(message: Str) | Fatal(message: Str)\n",
    "error FetchError = | Busy(message: Str) | Fatal(message: Str)\n",
    "error FetchError = Busy(message: Str) |\n  Fatal(message: Str)\n",
    "error FetchError =\n  | Busy(message: Str) |\n  Fatal(message: Str)\n",
    "error FetchError = # family\n  | Busy(message: Str) | # busy\n  Fatal(message: Str) # fatal\n",
    "error FetchError = Busy(message: Str) | # busy\n  Fatal(message: Str)\n",
    "error FetchError = Busy(message: Str)\nproc attempt() -> Result[Int, FetchError] { 42 }\n",
  ] {
    let file = test.temp_file(ctx, name: "error-variants.xsh", contents: bytes.from_text(source))?
    let checked = run.capture --text "xsht" check $file
    assert checked.status.exited_with(0), f"{source}: {checked.stderr}"
  }
}

test test_proc_requires_a_signature { |ctx|
  expect_rejected(ctx, "proc build {\n  print \"bad\"\n}\n", "parse.required-signature")
}

test test_keywords_and_hyphenated_names_are_not_binding_names { |ctx|
  expect_rejected(ctx, "let if = 1\n", "parse.expected-ident")
  expect_rejected(ctx, "let build-all = 1\n", "parse.expected-ident")
  expect_rejected(ctx, "while let [.. a-b] = xs { }\n", "parse.expected-ident")
}

test test_item_dot_is_not_followed_by_a_second_dot { |ctx|
  for source in ["let part = xs |> map { ..name }\n", "if ready { ..gnu.error(\"x\") }\n"] {
    expect_rejected(ctx, source, "parse.expected-ident")
  }
}

test test_pattern_test_takes_no_propagation_suffix { |ctx|
  for source in ["let failed = parsed is Err(_)?\n", "return false when parsed is Err(_)?\n"] {
    expect_rejected(ctx, source, "parse.expected-terminator")
  }
}

test test_spaced_calls_at_statement_heads_are_command_arguments { |ctx|
  for source in ["f (1, 2)\n", "f.field (1, 2)\n"] {
    expect_rejected(ctx, source, "parse.expected-token")
  }
  expect_rejected(ctx, "f ?.name\n", "parse.expected-terminator")
  expect_rejected(ctx, "f.field as\n", "parse.expected-ident")
}

test test_colon_inclusive_and_stride_slices_are_rejected { |ctx|
  for source in ["let part = b\"abcd\"[0:2]\n", "let part = b\"abcd\"[..=2]\n", "let part = b\"abcd\"[0..2..1]\n"] {
    let stderr = rejection(ctx, source)?
    assert "err[parse." in stderr, f"{source}: {stderr}"
  }
  expect_rejected(ctx, "let part = xs[0 . . end]\n", "parse.expected-token")
}

test test_ordering_and_pattern_tests_need_grouping { |ctx|
  for source in ["let result = 0 < 1 is Bool\n", "let result = value is Str < true\n"] {
    expect_rejected(ctx, source, "parse.mixed-comparison")
  }

  for source in ["let result = (0 < 1) is Bool\n", "let result = (value is Str) < true\n"] {
    expect_parses(ctx, source)
  }
}

test test_ordering_chains_are_rejected_with_the_joined_comparison { |ctx|
  for {source, rewrite} in [
    {source: "let result = 0 < 1 < 2\n", rewrite: "0 < 1 and 1 < 2"},
    {source: "let result = 0 <= 1 < 2 <= 3\n", rewrite: "0 <= 1 and 1 < 2 and 2 <= 3"},
    {source: "let result = 0 < f(1) < 2\n", rewrite: "bind each middle operand"},
  ] {
    let stderr = rejection(ctx, source)?
    assert "parse.comparison-chain" in stderr, stderr
    assert rewrite in stderr, stderr
  }
  expect_parses(ctx, "let result = 0 < 1 and 1 < 2\n")
  expect_parses(ctx, "let result = (0 < 1) < true\n")
}

test test_command_scope_spellings_are_rejected_with_the_call_line { |ctx|
  for {source, rewrite} in [
    {source: "let dir = p\"/tmp\"\ncd dir { print here }\n", rewrite: "cd (dir) { ... }"},
    {source: "let dir = p\"/tmp\"\ncd $dir { print here }\n", rewrite: "cd (dir) { ... }"},
    {source: "cd /tmp/x { print here }\n", rewrite: "cd (p\"/tmp/x\") { ... }"},
    {source: "let dir = p\"/tmp\"\ncd \"$dir/x\" { print here }\n", rewrite: "cd (fp\"{dir}/x\") { ... }"},
    {source: "env A=1 B=\"x y\" { print here }\n", rewrite: "env ({A: \"1\", B: \"x y\"}) { ... }"},
    {source: "let home = \"/h\"\nenv HOME=$home PATH=$home/bin { print here }\n", rewrite: "env ({HOME: home, PATH: f\"{home}/bin\"}) { ... }"},
    {source: "env A=(1 + 2) { print here }\n", rewrite: "env ({A: 1 + 2}) { ... }"},
  ] {
    let stderr = rejection(ctx, source)?
    assert "parse.scope-command" in stderr, stderr
    assert rewrite in stderr, stderr
  }
  expect_parses(ctx, "let dir = p\"/tmp\"\ncd (dir) { print here }\nenv ({A: \"1\"}) { print here }\n")
}

test test_clause_words_are_reserved_but_remain_labels_and_members { |ctx|
  for word in ["until", "every", "backoff", "atomically", "within"] {
    expect_rejected(ctx, f"let {word} = 1\n", "parse.expected-ident")
    expect_rejected(ctx, f"pure {word}(value: Int) -> Int {{ value }}\n", "parse.expected-ident")
  }
  expect_parses(ctx, "let row = {until: 1, every: 2, backoff: 3, atomically: 4, within: 5}\nlet total = row.until + row.every + row.backoff + row.atomically + row.within\n")
}

test test_unterminated_regex_literals_are_lexical_errors { |ctx|
  for source in ["let pattern = rx\"abc", "let pattern = rx\"\"\"abc\n"] {
    expect_rejected(ctx, source, "lex.unterminated-string")
  }
}

test test_string_escape_errors_are_lexical { |ctx|
  for source in [
    "print \"a\\qb\"\n",
    "print \"a\\\nprint \"b\"\n",
    "print \"a\\\r\nprint \"b\"\n",
    "print \"a\\x4\"\n",
    "print \"a\\x+f\"\n",
    "print \"a\\xa\u{e9}\"\n",
    "print f\"a\\xa\u{e9}\"\n",
  ] {
    expect_rejected(ctx, source, "lex.invalid-escape")
  }
  for source in ["print \"abc\n", "print \"a\\"] {
    expect_rejected(ctx, source, "lex.unterminated-string")
  }
}

test test_keyword_field_labels_cannot_be_puns_or_binding_names { |ctx|
  for source in [
    "let row = {type}\n",
    "let {type} = {type: 1}\n",
    "type Entry = {type: Int}\nlet entry = Entry(type:)\n",
    "let row = {type: 1}\nlet selected = match row { {type} => 1, else => 2 }\n",
  ] {
    expect_rejected(ctx, source, "parse.keyword-label-binding")
  }

  for source in ["let type = 1\n", "pure value(match: Int) -> Int { 1 }\n", "use fs as type\n"] {
    expect_rejected(ctx, source, "parse.expected-ident")
  }
}

test test_reserved_word_where_a_name_belongs_is_named_and_a_rename_is_offered { |ctx|
  for case in [
    {source: "let match = 1\n", word: "match", code: "parse.expected-ident"},
    {source: "let r = Ok(1)\nmatch r {\n  Ok(run) => print here\n  else => print none\n}\n", word: "run", code: "parse.expected-pattern"},
  ] {
    let stderr = rejection(ctx, case.source)?
    assert f"err[{case.code}]" in stderr, stderr
    assert f"found reserved word `{case.word}`" in stderr, stderr
    assert f"rename it, for example `{case.word}_value`" in stderr, stderr
  }
}

test test_value_pipeline_hole_must_be_one_whole_argument { |ctx|
  for source in [
    "1 |> render(_, _)\n",
    "1 |> render(_ + 1)\n",
    "1 |> render(nested(_))\n",
    "1 |> render(@_)\n",
    "1 |> render(if true { _ } else { 0 })\n",
  ] {
    expect_rejected(ctx, source, "parse.pipeline-hole")
  }
}

# A stage flag followed by a parenthesized argument could be rewritten two
# ways, so the migration diagnostic offers no fix. Flags of an external
# command are ordinary words.
test test_stream_stage_flag_migration_offers_no_fix_when_ambiguous { |ctx|
  let stderr = rejection(ctx, "let values = [1] |> sort-by --desc (.size)\n")?
  assert "err[parse.stream-option-migration]" in stderr, stderr
  assert "help:" not in stderr, stderr
  expect_parses(ctx, "run printf --jobs --desc --max-bytes\n")
}

test test_selective_retry_requires_a_parenthesized_clause { |ctx|
  expect_rejected(ctx, "let result = retry [] on FetchError.Busy { fetch()? }", "parse.expected-token")
  # `on` stays an ordinary name and command word.
  test.expect(ctx, "let on = 1\nlet result = retry [] { on }\nrun echo on\n", status: 0, stdout: ["on"])?
}

# A punned argument `value:` reads the lexical name `value`; when there is
# none, the diagnostic points at the identifier, counted in characters after
# the multibyte comment above it.
test test_named_argument_pun_reports_the_missing_name_at_the_identifier {
  let checked = run.capture --text "xsht" check tests/fixtures/sema/named-argument-pun-missing.xsh
  assert checked.status.exited_with(2), checked.stderr
  assert "err[check.unresolved-name]: unresolved name `value`" in checked.stderr, checked.stderr
  assert "named-argument-pun-missing.xsh:4:21\n  let result = accept(value:)\n                      ^^^^^ unresolved name\n" in checked.stderr, checked.stderr
}

# Each stage with flags is its own fatal diagnostic, and applying the fixes
# rewrites a valued flag, a bare flag, and a flag whose value is an expression
# without touching the comments around them.
test test_stream_stage_flag_migration_fix_rewrites_every_stage { |ctx|
  let source = "# café\nlet workers = 2\nlet values = [1] |> par-map --jobs=workers { |item| item } # retain\nlet groups = values |> reduce-by --sum --jobs=2 { |item| {key: \"all\", value: item} }\n"
  let stderr = rejection(ctx, source)?
  assert stderr.split("err[").len() == 3, stderr
  assert stderr.split("err[parse.stream-option-migration]").len() == 3, stderr

  let file = test.temp_file(ctx, name: "stage-flags.xsh", contents: bytes.from_text(source))?
  let applied = run.capture --text "xsht" lint --fix $file
  assert applied.status.exited_with(0), applied.stderr
  let fixed = file.read_text()?
  assert "par-map (jobs: workers) { |item| item } # retain" in fixed, fixed
  assert "reduce-by (sum: true, jobs: 2)" in fixed, fixed
  assert fixed.starts_with("# café\n"), fixed
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

test test_spaced_minus_without_operand_is_rejected { |ctx|
  expect_rejected(ctx, "f - \n", "parse.expected-expression")
}

test test_bare_exit_and_fail_need_values_before_arm_commas { |ctx|
  for source in ["match x { else => fail , }\n", "match x { else => exit, }\n"] {
    expect_rejected(ctx, source, "parse.expected-expression")
  }
  for source in ["env . name {}\n", "env foo ({})\n"] {
    expect_rejected(ctx, source, "parse.scope-command")
  }
}

test test_print_names_do_not_rescue_malformed_assignments { |ctx|
  for source in ["print = 1 2\n", "eprint = 1 2\n"] {
    expect_rejected(ctx, source, "parse.expected-terminator")
  }
}

test test_value_match_arms_require_separators { |ctx|
  expect_rejected(ctx, "let value = match x { E => \"\" 0 => 4 }\n", "parse.expected-terminator")
}

test test_fail_binary_heads_and_typed_run_suffixes_are_not_rescued { |ctx|
  for source in ["fail - 1 because 2\n", "let value = spawn run fp\"{a}/x\"? % - collect {}\n"] {
    expect_rejected(ctx, source, "parse.expected-terminator")
  }
  expect_rejected(ctx, "continue unless spawn run e\"HOME\"? as pure () -> Int\n", "parse.expected-expression")
}

test test_grouped_run_tails_end_at_the_closer { |ctx|
  expect_rejected(ctx, "run (\n cmd ) out )\n", "parse.expected-terminator")
  expect_rejected(ctx, "run --timeout=fp\"x\"[] cmd\n", "parse.expected-expression")
}

test test_context_scope_requires_an_expression_operator_or_terminator { |ctx|
  expect_rejected(ctx, "env (x) { } next\n", "parse.expected-terminator")
}

test test_last_status_expression_is_removed { |ctx|
  test.expect(
    ctx,
    "run.status false\nlet status = $?\n",
    status: 2,
    stderr: ["[parse.last-status]", "let status = run.status COMMAND"],
  )?
}
