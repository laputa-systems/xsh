# Common mistakes from shell, Python, and XSH itself. Each snippet must get
# exactly one diagnostic, with the expected code, a message that names the
# real cause, and, where the repair is mechanical, a fix hint. A second
# diagnostic would be noise the newcomer has to read past.
type Mistake = {name: Str, source: Str, code: Str, cause: Str, fix: Str}

proc assert_one_diagnostic(ctx: TestContext, mistake: Mistake) [fs, process, error] {
  let file = test.temp_file(ctx, name: mistake.name + ".xsh", contents: bytes.from_text(mistake.source))?
  let checked = run.capture --text "xsht" check $file
  let report = mistake.name + ":\n" + checked.stderr
  assert ! checked.status.exited_with(0), report
  let headers = [line for line in checked.stderr.lines() if line.starts_with("err[") or line.starts_with("warn[")]
  assert headers.len() == 1, report
  assert headers[0].starts_with("err[" + mistake.code + "]"), report
  assert mistake.cause in checked.stderr, report
  if mistake.fix != "" {
    let hints = [line for line in checked.stderr.lines() if line.starts_with("help: ") and mistake.fix in line]
    assert hints.len() == 1, report
  }
}

test test_known_diagnostic_gaps_report_one_precise_cause { |ctx|
  for mistake in [
    {
      name: "uncalled_error_variant",
      source: r"""error Load = Missing | Broken(path: Str)
let failure = Load.Missing
print ${failure.message}
""",
      code: "check.error-constructor",
      cause: "error variant `Load.Missing` must be called",
      fix: "call the variant -> Load.Missing()",
    },
    {
      name: "uncalled_error_variant_in_err",
      source: r"""error Load = Missing | Broken(path: Str)
proc load() [error] -> Result[Int, Load] { return Err(Load.Broken) }
""",
      code: "check.error-constructor",
      cause: "write `Load.Broken(path: …)`",
      fix: "",
    },
    {
      name: "detached_else",
      source: r"""let x = 1
if x > 0 {
  print yes
}
else {
  print no
}
""",
      code: "parse.detached-else",
      cause: "on the same line as the `}`",
      fix: "join `else`",
    },
    {
      name: "detached_value_else",
      source: r"""let x = 1
let label = if x > 0 {
  "yes"
}
else {
  "no"
}
print $label
""",
      code: "parse.detached-else",
      cause: "on the same line as the `}`",
      fix: "join `else`",
    },
    {
      name: "unit_displayed",
      source: r"""proc greet() [io] { print hi }
let greeted = greet()?
print ${greeted}
""",
      code: "check.display-conversion",
      cause: "value of type `Unit`",
      fix: "",
    },
    {
      name: "unit_command_argument",
      source: r"""proc greet() [io] { print hi }
let greeted = greet()?
run echo ${greeted}
""",
      code: "check.argv-conversion",
      cause: "value of type `Unit`",
      fix: "",
    },
    {
      name: "value_match_missing_variant",
      source: r"""enum Color { Red, Green, Blue }
let color = Red
let name = match color {
  Red => "red"
  Green => "green"
}
print $name
""",
      code: "check.match-value-exhaustive",
      cause: "missing variant(s) `Blue`",
      fix: "",
    },
    {
      name: "inline_record_type_argument",
      source: r"""let rows: List[{id: Str, tags: List[Str]}] = []
print ${rows.len()}
""",
      code: "parse.expected-ident",
      cause: "a record type needs a name",
      fix: "`type Row = {id: Str, tags: List[Str]}`, then write `Row` here",
    },
    {
      name: "inline_record_type_result",
      source: r"""pure split(line: Str) -> {
  key: Str,
  value: Str,
}? {
  null
}
print ${split("a") == null}
""",
      code: "parse.expected-ident",
      cause: "a record type needs a name",
      fix: "`type Row = {...}`, then write `Row` here",
    },
    {
      name: "missing_result_type",
      source: r"""proc greet() -> {
  print hi
}
greet()
""",
      code: "parse.expected-ident",
      cause: "expected type name",
      fix: "",
    },
    {
      name: "retry_on_pattern_without_parentheses",
      source: r"""error FetchError = Busy(message: Str) | Timeout(message: Str)
let r = retry [1ms] on FetchError.Busy {..} | FetchError.Timeout {..} {
  1
}
""",
      code: "parse.expected-token",
      cause: "takes its pattern in parentheses",
      fix: "write `retry [...] on (A {..} | B {..}) { ... }`",
    },
    {
      name: "retry_on_parenthesis_on_next_line",
      source: r"""error FetchError = Busy(message: Str)
let r = retry [1ms] on
  (FetchError.Busy) {
  1
}
""",
      code: "parse.expected-token",
      cause: "the `(` of `on (...)` must be on the same line as `on`",
      fix: "join `(` to `on`",
    },
    {
      name: "retry_on_on_next_line",
      source: r"""error FetchError = Busy(message: Str)
let r = retry [1ms]
  on (FetchError.Busy) {
  1
}
""",
      code: "parse.expected-token",
      cause: "`on (...)` must be on the same line as `retry [...]`",
      fix: "join `on` to the `retry` header",
    },
    {
      name: "retry_block_on_next_line",
      source: r"""let r = retry [1ms, 2ms]
{
  1
}
""",
      code: "parse.expected-token",
      cause: "the block of `retry` must start on the same line as",
      fix: "join `{` to the `retry` header",
    },
    {
      name: "retry_backoff_block_on_next_line",
      source: r"""error FetchError = Busy(message: Str)
let r = retry backoff 1ms..5ms within 1s on (FetchError.Busy)
{
  1
}
""",
      code: "parse.expected-token",
      cause: "the block of `retry` must start on the same line as",
      fix: "join `{` to the `retry` header",
    },
    {
      name: "try_expression_without_block",
      source: r"""let r = try put("k", value: "v")
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `put(\"k\", value: \"v\")`",
      fix: "a call that can fail already returns its `Result`: drop `try` (`let r = put(\"k\", value: \"v\")`) to keep the `Result`, or write `try { put(\"k\", value: \"v\")? }` to capture failures inside a larger block",
    },
    {
      name: "try_method_call_without_block",
      source: r"""let n = try "12".parse_int()
print (n ?? 0)
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `\"12\".parse_int()`",
      fix: "drop `try` (`let r = \"12\".parse_int()`) to keep the `Result`",
    },
    {
      name: "try_before_cd_scope",
      source: r"""let r = try cd (p"/") {
  run.capture --text ls
}
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `cd (p\"/\") { ...`",
      fix: "the scope block already yields a `Result` when used as a value: drop `try`",
    },
    {
      name: "try_before_env_scope",
      source: r"""let r = try env ({A: "1"}) {
  run.capture --text ls
}
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `env ({A: \"1\"}) { ...`",
      fix: "the scope block already yields a `Result` when used as a value: drop `try`",
    },
    {
      name: "try_before_a_propagated_call",
      source: r"""let n = try "12".parse_int()?
print (n ?? 0)
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `\"12\".parse_int()?`",
      fix: "write `try { \"12\".parse_int()? }`",
    },
    {
      name: "try_before_a_call_with_a_propagated_argument",
      source: r"""let n = try "12".repeat("2".parse_int()?)
print (n ?? "")
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `\"12\".repeat(\"2\".parse_int()?)`",
      fix: "write `try { \"12\".repeat(\"2\".parse_int()?)? }`",
    },
    {
      name: "try_before_arithmetic_on_a_propagated_call",
      source: r"""let n = try "2".parse_int()? + 1
print (n ?? 0)
""",
      code: "parse.try-expression",
      cause: "`try` takes a block or a run form, not the expression `\"2\".parse_int()? + 1`",
      fix: "write `try { \"2\".parse_int()? + 1 }`",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

test test_nested_inline_record_types_each_ask_for_a_name { |ctx|
  let found = check_json(ctx, "nested_records", b"let rows: List[{id: Str, at: {x: Int}}] = []\nprint ${rows.len()}\n")?
  assert [shown.code for shown in found] == ["parse.expected-ident", "parse.expected-ident"]
}

test test_a_fallback_that_may_be_a_bool_keeps_its_comparison { |ctx|
  let found = check_json(ctx, "bool_fallback", b"type Flag = Union[Bool, Int]\nlet flag: Flag? = null\nlet any = flag ?? true != false\nlet plain: Bool? = null\nprint ${any is Bool} ${plain ?? 1 == 1}\n")?
  assert [shown.code for shown in found] == []
}

test test_a_comparison_of_two_optionals_may_take_a_fallback { |ctx|
  let found = check_json(ctx, "compared_optionals.xsh", b"let a: Int? = 1\nlet b: Int? = 2\nlet same = a == b ?? true\nprint $same\n")?
  assert [shown.code for shown in found] == []
}

test test_a_value_named_like_an_enum_is_still_a_value { |ctx|
  let found = check_json(ctx, "enum_shadow", b"enum Shape { Dot, Line(Int) }\ntype Row = {Dot: Int}\nproc show(Shape: Row) { print ${Shape.Dot} }\nshow({Dot: 4})\nlet Shape: Row = {Dot: 5}\nprint ${Shape.Dot}\n")?
  assert [shown.code for shown in found] == []
}

test test_enum_qualifier_fix_refuses_a_shadowed_variant_value { |ctx|
  let source = r"""enum Shape { Dot, Line(Int) }
proc check(Dot: Shape) {
  let shape: Shape = Shape.Dot
  print ${shape == .Dot}
}
check(Line(3))
"""
  let wrong = source.replace("Shape.Dot", with: "Dot")
  let intended = source.replace("Shape.Dot", with: ".Dot")
  for case in [{source: wrong, expected: "false\n"}, {source: intended, expected: "true\n"}] {
    let file = test.temp_file(ctx, contents: bytes.from_text(case.source))?
    let ran = run.capture --text "xsh" $file
    assert ran.status.exited_with(0) and ran.stdout == case.expected, ran.stderr
  }

  let found = check_json(ctx, "shadowed_enum_value", bytes.from_text(source))?
  assert [shown.code for shown in found] == ["check.unresolved-name"]
  assert found[0].fixes == [] and found[0].helps == [], json.encode(found)?
  assert found[0].notes == [
    "the bare name `Dot` is bound here; use `.Dot` with an expected `Shape` type, or rename the binding",
  ]
}

test test_enum_qualifier_fix_refuses_a_shadowed_constructor_call { |ctx|
  let source = r"""enum Shape { Dot, Line(Int) }
pure other(n: Int) -> Shape { Dot }
proc check(Line: pure(n: Int) -> Shape) {
  let shape: Shape = Shape.Line(3)
  print ${shape == .Dot}
}
check(other)
"""
  let wrong = source.replace("Shape.Line", with: "Line")
  let intended = source.replace("Shape.Line", with: ".Line")
  for case in [{source: wrong, expected: "true\n"}, {source: intended, expected: "false\n"}] {
    let file = test.temp_file(ctx, contents: bytes.from_text(case.source))?
    let ran = run.capture --text "xsh" $file
    assert ran.status.exited_with(0) and ran.stdout == case.expected, ran.stderr
  }

  let found = check_json(ctx, "shadowed_enum_constructor", bytes.from_text(source))?
  assert [shown.code for shown in found] == ["check.unresolved-name"]
  assert found[0].fixes == [] and found[0].helps == [], json.encode(found)?
  assert found[0].notes == [
    "the bare name `Line` is bound here; use `.Line` with an expected `Shape` type, or rename the binding",
  ]
}

test test_enum_qualifier_fix_keeps_pattern_edits_with_a_shadowed_value { |ctx|
  let source = r"""enum Shape { Dot, Line(Int) }
proc check(Dot: Shape) {
  let shape: Shape = .Dot
  match shape {
    Shape.Dot => print matched
    Line(n) => print other
  }
}
check(Line(3))
"""
  let found = check_json(ctx, "shadowed_pattern", bytes.from_text(source))?
  assert [shown.code for shown in found] == ["check.unresolved-name"]
  assert found[0].fixes.len() == 1
  let fix = found[0].fixes[0]
  assert fix.message == "write `Dot`" and fix.replacement == ""
  assert source[fix.start_offset..fix.end_offset] == "Shape."
  let file = test.temp_file(ctx, contents: bytes.from_text(source.replace("Shape.Dot", with: "Dot")))?
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0) and ran.stdout == "matched\n", ran.stderr
}

test test_enum_qualifier_fix_keeps_unshadowed_value_call_and_pattern_edits { |ctx|
  let variants = "enum Shape { Dot, Line(Int) }\n"
  for case in [
    {
      name: "value",
      source: variants + "let shape = Shape.Dot\nprint \${shape == Dot}\n",
      variant: "Dot",
    },
    {
      name: "call",
      source: variants + "let shape = Shape.Line(3)\nprint \${shape == Dot}\n",
      variant: "Line",
    },
    {
      name: "pattern",
      source: variants + "let shape: Shape = Dot\nmatch shape { Shape.Dot => print dot; Line(size) => print $size }\n",
      variant: "Dot",
    },
  ] {
    let found = check_json(ctx, "unshadowed_enum_" + case.name, bytes.from_text(case.source))?
    assert [shown.code for shown in found] == ["check.unresolved-name"], json.encode(found)?
    assert found[0].fixes.len() == 1
    let fix = found[0].fixes[0]
    assert fix.replacement == "" and fix.message == f"write `{case.variant}`"
    assert case.source[fix.start_offset..fix.end_offset] == "Shape."
  }

  let missing = check_json(
    ctx,
    "unknown_variant",
    bytes.from_text(variants + "let shape = Shape.Dto\nprint \${shape == Dot}\n"),
  )?
  assert [shown.code for shown in missing] == ["check.unresolved-name"]
  assert missing[0].fixes == []
}

test test_a_chain_of_fallbacks_is_grouped_before_its_comparison { |ctx|
  let script = test.temp_file(ctx, name: "chain.xsh", contents: b"let a: Str? = null\nlet b: Str? = null\nif a ?? b ?? \"\" != \"x\" { print yes }\n")?
  let _ = run.capture --text "xsht" lint --fix --only check.ambiguous-grouping,lint.redundant-parens $script
  assert "if (a ?? b ?? \"\") != \"x\" { print yes }" in script.read_text()?
}

test test_a_compared_fallback_is_grouped_whole { |ctx|
  let source = "let n: Int? = null\nlet m: Int? = 3\nlet ready = true\nlet chain = n ?? m ?? 0 > 2 and ready\nlet negative = n ?? -1 > -2 and ready\n"
  let script = test.temp_file(ctx, name: "fallbacks.xsh", contents: bytes.from_text(source))?
  let _ = run.capture --text "xsht" lint --fix --only check.mixed-logical $script
  let fixed = script.read_text()?
  assert "let chain = (n ?? m ?? 0) > 2 and ready\n" in fixed, fixed
  assert "let negative = (n ?? -1) > -2 and ready\n" in fixed, fixed
}

test test_a_dollar_name_assignment_reports_only_the_name { |ctx|
  let found = check_json(ctx, "dollar_assignment", b"var count = 1\n$count = 2\nprint $count\n")?
  assert [shown.code for shown in found] == ["parse.dollar-name"]
}

test test_dropping_try_from_a_failing_call_keeps_its_result { |ctx|
  let wrapped = test.temp_file(ctx, name: "try_call.xsh", contents: bytes.from_text("let n = try \"12\".parse_int()\nprint (n ?? 0)\n"))?
  let rejected = run.capture --text "xsht" check $wrapped
  assert ! rejected.status.exited_with(0), rejected.stderr
  assert "err[parse.try-expression]" in rejected.stderr, rejected.stderr
  test.expect(ctx, "let n = \"12\".parse_int()\nprint (n ?? 0)\n", status: 0, stdout: ["12"])?
  test.expect(ctx, "let listing = cd (p\"/\") { run.capture --text ls }\nprint (listing is Ok(_))\n", status: 0, stdout: ["true"])?
}

test test_shell_habits_name_the_xsh_spelling { |ctx|
  for mistake in [
    {
      name: "shell_test_brace",
      source: r"""if [ -f x ] {
  print yes
}
""",
      code: "parse.foreign-syntax",
      cause: "shell test syntax",
      fix: "",
    },
    {
      name: "shell_test_then",
      source: r"""if [ -f x ]; then
  print yes
fi
""",
      code: "parse.foreign-syntax",
      cause: "shell test syntax",
      fix: "",
    },
    {
      name: "shell_double_bracket_test",
      source: r"""let x = "a"
if [[ -n $x ]] {
  print yes
}
""",
      code: "parse.foreign-syntax",
      cause: "shell test syntax",
      fix: "",
    },
    {
      # A nested list or comprehension also starts with `[[`; it is a
      # non-Bool condition, not shell syntax.
      name: "comprehension_condition_is_not_shell_syntax",
      source: r"""let xs = [1]
if [[x] for x in xs] {
  print yes
}
""",
      code: "check.if-condition",
      cause: "condition must be Bool",
      fix: "",
    },
    {
      name: "shell_while_do",
      source: r"""var count = 0
while [ $count -lt 3 ]; do
  count += 1
done
""",
      code: "parse.foreign-syntax",
      cause: "shell test syntax",
      fix: "",
    },
    {
      name: "assignment_without_let",
      source: r"""count=1
print $count
""",
      code: "check.undefined-name",
      cause: "declare it with `let` or `var`",
      fix: "-> let",
    },
    {
      name: "command_substitution",
      source: r"""let listing = $(ls)
print $listing
""",
      code: "lex.unexpected-character",
      cause: "command substitution is shell syntax",
      fix: "",
    },
    {
      name: "double_ampersand",
      source: r"""let a = true
if a && false { print yes }
""",
      code: "parse.unsupported-boolean-operator",
      cause: "word forms 'and'",
      fix: "-> and",
    },
    {
      name: "double_pipe",
      source: r"""let a = true
if a || false { print yes }
""",
      code: "parse.unsupported-boolean-operator",
      cause: "word forms 'or'",
      fix: "-> or",
    },
    {
      name: "function_keyword",
      source: r"""function greet() {
  print hi
}
""",
      code: "parse.foreign-syntax",
      cause: "not `function`",
      fix: "-> proc",
    },
    {
      name: "local_declaration",
      source: r"""proc show() [io] {
  local count=1
  print $count
}
show()
""",
      code: "parse.foreign-syntax",
      cause: "not `local`",
      fix: "-> let",
    },
    {
      name: "export_assignment",
      source: r"""export CC=clang
""",
      code: "parse.export-target",
      cause: "env ({NAME: value})",
      fix: "",
    },
    {
      name: "source_script",
      source: r"""source env.sh
""",
      code: "check.unresolved-proc-command",
      cause: "does not source shell scripts",
      fix: "",
    },
    {
      name: "echo_command",
      source: r"""echo hello
""",
      code: "check.unresolved-proc-command",
      cause: "print text with `print`",
      fix: "-> print",
    },
    {
      name: "elif_keyword",
      source: r"""let x = 1
if x > 0 {
  print positive
} elif x < 0 {
  print negative
}
""",
      code: "parse.foreign-syntax",
      cause: "`else if`",
      fix: "-> else if",
    },
    {
      name: "environment_variable_name",
      source: r"""print $HOME
""",
      code: "check.unresolved-name",
      cause: "env.Str.HOME?",
      fix: "",
    },
    {
      name: "increment_operator",
      source: r"""var count = 0
count++
print $count
""",
      code: "parse.foreign-syntax",
      cause: "no `++` operator",
      fix: "+= 1",
    },
    {
      name: "single_quoted_text",
      source: r"""let greeting = 'hello'
print $greeting
""",
      code: "lex.unexpected-character",
      cause: "single quotes do not delimit strings",
      fix: "-> \"hello\"",
    },
    {
      name: "cd_without_block",
      source: r"""cd /tmp
""",
      code: "parse.scope-command",
      cause: "scopes only its block",
      fix: "",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

test test_python_habits_name_the_xsh_spelling { |ctx|
  for mistake in [
    {
      name: "print_call",
      source: r"""let x = 1
print(x)
""",
      code: "check.unresolved-call",
      cause: "`print` is a command",
      fix: "-> print (x)",
    },
    {
      name: "len_call",
      source: r"""let items = [1, 2]
print ${len(items)}
""",
      code: "check.unresolved-call",
      cause: "sizes are methods",
      fix: "-> items.len()",
    },
    {
      name: "capitalized_true",
      source: r"""let enabled = True
print $enabled
""",
      code: "check.unresolved-name",
      cause: "unresolved name `True`",
      fix: "-> true",
    },
    {
      name: "none_literal",
      source: r"""let limit: Int? = None
print ${limit ?? 0}
""",
      code: "check.unresolved-name",
      cause: "unresolved name `None`",
      fix: "-> null",
    },
    {
      name: "list_append",
      source: r"""var items = [1]
items.append(2)
print ${items.len()}
""",
      code: "check.unknown-method",
      cause: "items += [value]",
      fix: "",
    },
    {
      name: "discarded_push",
      source: r"""var items = [1]
items.push(2)
print ${items.len()}
""",
      code: "check.ignored-result",
      cause: "`.push` returns a new list",
      fix: "",
    },
    {
      name: "ternary_operator",
      source: r"""let verbose = true
let level = verbose ? 2 : 1
print $level
""",
      code: "parse.foreign-syntax",
      cause: "no `? :` conditional operator",
      fix: "",
    },
    {
      name: "try_catch",
      source: r"""try {
  print trying
} catch failure {
  print failed
}
""",
      code: "parse.foreign-syntax",
      cause: "XSH has no `catch`",
      fix: "",
    },
    {
      name: "def_keyword",
      source: r"""def greet():
  print hi
""",
      code: "parse.foreign-syntax",
      cause: "not `def`",
      fix: "-> proc",
    },
    {
      name: "untyped_parameters",
      source: r"""type Adder = pure(a, b) -> Int
""",
      code: "parse.expected-param-type",
      cause: "write `a: Type`",
      fix: "",
    },
    {
      name: "colon_block",
      source: r"""let x = 1
if x > 0:
  print yes
""",
      code: "parse.expected-token",
      cause: "expected `{` to start block",
      fix: "",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

test test_xsh_typing_mistakes_name_the_real_cause { |ctx|
  for mistake in [
    {
      name: "null_fallback_bound_as_plain_value",
      source: r"""let ports: Map[Int] = {web: 80}
let port: Int = ports.get("web") ?? null
print $port
""",
      code: "check.type-mismatch",
      cause: "expected Int, found Int?",
      fix: "",
    },
    {
      name: "null_fallback_discarding_an_error",
      source: r"""proc clean(path: Path) [fs] -> Result[Unit] { path.remove() }
clean(p"/nonexistent") ?? null
""",
      code: "check.type-mismatch",
      cause: "expected Unit, found Null",
      fix: "",
    },
    {
      name: "null_fallback_on_plain_value",
      source: r"""let port = 80 ?? null
print ${port == null}
""",
      code: "check.type-mismatch",
      cause: "the value on the left is not a Result",
      fix: "drop the `?? null`",
    },
    {
      name: "result_of_lookup_compared_with_null",
      source: r"""let ports: Map[Int] = {web: 80}
let port = ports.get("web")
if port == null { print missing }
""",
      code: "check.type-mismatch",
      cause: "`port` is a Result[Int, Error], not an optional",
      fix: "for a value that is null in place of the error, bind `port ?? null`",
    },
    {
      name: "null_fallback_on_optional",
      source: r"""let port: Int? = 80
let same = port ?? null
print ${same == null}
""",
      code: "check.type-mismatch",
      cause: "`??` cannot fall back to `null`",
      fix: "drop the `?? null`",
    },
    {
      name: "enum_qualified_unknown_variant",
      source: r"""enum Shape { Dot, Line(Int) }
let shape = Shape.Dto
print ${shape == Dot}
""",
      code: "check.unresolved-name",
      cause: "its variants, written bare, are `Dot`, `Line`",
      fix: "",
    },
    {
      name: "constructor_pattern_from_another_language",
      source: r"""let n: Int = 4
match n {
  Some(x) => { print $x }
  else => { print none }
}
""",
      code: "check.pattern-constructor",
      cause: "unknown constructor pattern",
      fix: "",
    },
    {
      name: "enum_qualified_constructor_pattern",
      source: r"""enum Shape { Dot, Line(Int) }
let shape: Shape = Line(3)
let size: Int = match shape {
  Dot => 0,
  Shape.Line(length) => length,
}
print $size
""",
      code: "check.unresolved-name",
      cause: "write the variant `Line` without its enum `Shape`",
      fix: "write `Line`",
    },
    {
      name: "fallible_int_condition",
      source: r"""if "4".parse_int() { print yes }
""",
      code: "check.if-condition",
      cause: "found Result[Int, Error]",
      fix: "",
    },
    {
      name: "fallible_assert_condition",
      source: r"""assert "4".parse_int()
""",
      code: "check.assert-condition",
      cause: "found Result[Int, Error]",
      fix: "",
    },
    {
      name: "missing_propagation",
      source: r"""let count: Int = "4".parse_int()
print $count
""",
      code: "check.type-mismatch",
      cause: "expected Int, found Result[Int, Error]",
      fix: "",
    },
    {
      name: "missing_propagation_in_arithmetic",
      source: r"""let next = "4".parse_int() + 1
print $next
""",
      code: "check.operator-type",
      cause: "unwrap the Result with `?` or `??`",
      fix: "",
    },
    {
      name: "result_compared_with_null",
      source: r"""let parsed = "4".parse_int()
if parsed == null { print missing }
""",
      code: "check.type-mismatch",
      cause: "`parsed` is a Result[Int, Error], not an optional",
      fix: "unwrap it with `parsed?`",
    },
    {
      name: "result_not_equal_null",
      source: r"""let parsed = "4".parse_int()
let present = parsed != null
print ${present}
""",
      code: "check.type-mismatch",
      cause: "a Result is never null",
      fix: "`parsed ?? 0` (recover)",
    },
    {
      name: "null_compared_with_result",
      source: r"""let parsed = "4".parse_int()
let missing = null == parsed
print ${missing}
""",
      code: "check.type-mismatch",
      cause: "not an optional",
      fix: "or `match`",
    },
    {
      name: "result_ordered_against_int",
      source: r"""let parsed = "4".parse_int()
let negative = parsed < 0
print ${negative}
""",
      code: "check.type-mismatch",
      cause: "`parsed` is a Result[Int, Error], not a plain Int",
      fix: "unwrap it with `parsed?`",
    },
    {
      name: "result_as_right_arithmetic_operand",
      source: r"""let parsed = "4".parse_int()
let next = 1 + parsed
print ${next}
""",
      code: "check.type-mismatch",
      cause: "this is a Result, not its value",
      fix: "`parsed ?? 0` (recover)",
    },
    {
      name: "result_method_of_scope_call_tail",
      source: r"""let count = env ({A: "1"}) { "4".parse_int() }?
let text = count.byte_len()
print ${text}
""",
      # A method call unwraps one layer of the scope's `Result`; the layer
      # left is the tail's own `Int`, which has no such method.
      code: "check.unknown-method",
      cause: "unknown method `byte_len` on Int",
      fix: "",
    },
    {
      name: "result_operand_of_scope_call_tail",
      source: r"""let count = within 5s { "4".parse_int() }?
let next = count + 1
print ${next}
""",
      code: "check.operator-type",
      cause: "`+` is not defined for Result[Int, Error]",
      fix: "is the tail of the `within` body, so its Result is the body's value",
    },
    {
      name: "result_in_env_overlay",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let job = get()
env (job) { print hi }
""",
      code: "check.context-scope-input",
      cause: "environment overlay requires a Record",
      fix: "unwrap it with `job?` (propagate)",
    },
    {
      name: "result_where_payload_expected",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let rec = get()
let copy: Rec = rec
print ${copy.name}
""",
      code: "check.type-mismatch",
      cause: "found Result[Record, Error]",
      fix: "unwrap it with `?` (propagate), `?? fallback` (recover), or `match`",
    },
    {
      name: "result_record_compared_with_null",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let previous = get()
if previous == null { print missing }
""",
      code: "check.type-mismatch",
      cause: "`previous` is a Result[Record, Error], not an optional",
      fix: "unwrap it with `previous?` (propagate)",
    },
    {
      name: "value_if_without_else",
      source: r"""let flag = true
let value = if flag { 1 }
print $value
""",
      code: "parse.if-expression-else",
      cause: "require an `else` branch",
      fix: "",
    },
    {
      name: "let_reassigned",
      source: r"""let count = 1
count = 2
print $count
""",
      code: "check.assign-let",
      cause: "declare with `var`",
      fix: "",
    },
    {
      name: "parameter_reassigned",
      source: r"""proc next(count: Int) -> Int {
  count = count + 1
  count
}
""",
      code: "check.assign-let",
      cause: "cannot assign to `count`",
      fix: "",
    },
    {
      name: "field_typo",
      source: r"""let entry = {name: "a", size: 1}
print ${entry.nmae}
""",
      code: "check.unknown-field",
      cause: "did you mean `name`?",
      fix: "",
    },
    {
      name: "destructured_field_typo",
      source: r"""let entry = {name: "a", size: 1}
let {nmae, size} = entry
print ${nmae} ${size}
""",
      code: "check.destructure-field",
      cause: "did you mean `name`?",
      fix: "",
    },
    {
      name: "map_entry_named_by_the_loop",
      source: r"""let counts: Map[Int] = {a: 1}
for {address, count} in counts {
  print ${address} ${count}
}
""",
      code: "check.destructure-field",
      cause: "the fields are `key`, `value`",
      fix: "`key: address, value: count`",
    },
    {
      name: "map_entry_with_one_field_renamed",
      source: r"""let counts: Map[Int] = {a: 1}
for {address, value} in counts {
  print ${address} ${value}
}
""",
      code: "check.destructure-field",
      cause: "the fields are `key`, `value`",
      fix: "`key: address`",
    },
    {
      name: "module_used_without_import",
      source: r"""let price = stock.lookup("bolt")?
print ${price}
""",
      code: "check.unresolved-name",
      cause: "add `use stock`",
      fix: "",
    },
    {
      name: "module_type_used_without_import",
      source: r"""pure why(e: stock.StockError) -> Str { e.message }
print "ready"
""",
      code: "check.unknown-namespace",
      cause: "add `use stock`",
      fix: "",
    },
    {
      name: "general_error_passed_as_a_family",
      source: r"""error StockError = Empty | Closed
pure why(e: StockError) -> Str { e.message }
proc lookup(name: Str) -> Result[Str] {
  return Err(StockError.Empty("no name")) if name == ""
  Ok(name)
}
match lookup("bolt") {
  Ok(v) => print $v
  Err(e) => print ${why(e)}
}
""",
      code: "check.type-mismatch",
      cause: "match `Err(StockError.Variant {..})` on the Result itself",
      fix: "",
    },
    {
      name: "module_function_typo",
      source: r"""let here = fs.cwdd()?
print $here
""",
      code: "check.unknown-module-api",
      cause: "did you mean `fs.cwd`?",
      fix: "",
    },
    {
      name: "method_typo",
      source: r"""print ${"a".uper()}
""",
      code: "check.unknown-method",
      cause: "`upper()`",
      fix: "",
    },
    {
      name: "missing_argument",
      source: r"""proc add(a: Int, b: Int) -> Int { a + b }
print ${add(1)}
""",
      code: "check.arity",
      cause: "expected 2 arguments, found 1",
      fix: "",
    },
    {
      name: "ignored_result",
      source: r"""proc parse() [error] -> Result[Int] { 1 }
parse()
""",
      code: "check.ignored-result",
      cause: "handle it with `?` or `??`",
      fix: "",
    },
    {
      name: "string_repetition",
      source: r"""let rule = "-" * 3
print $rule
""",
      code: "check.operator-type",
      cause: "`*` is not defined for Str",
      fix: "",
    },
    {
      name: "path_concatenation",
      source: r"""let target = p"/tmp" + "/x"
print $target
""",
      code: "check.operator-type",
      cause: "only `/` joins paths",
      fix: "",
    },
    {
      name: "path_compound_append",
      source: r"""var target = p"/tmp"
target += "/x"
print $target
""",
      code: "check.operator-type",
      cause: "compound assignment never joins paths",
      fix: "",
    },
    {
      name: "path_compared_to_text",
      source: r"""let root = p"/tmp"
let text = "/tmp"
if root == text { print yes }
""",
      code: "check.type-mismatch",
      cause: "expected Path, found Str",
      fix: "",
    },
    {
      name: "bool_statement",
      source: r"""let count = 1
count == 1
""",
      code: "check.bool-statement",
      cause: "not an assertion",
      fix: "insert `assert`",
    },
    {
      name: "not_prefix_condition",
      source: r"""let done = false
if not done { print "x" }
""",
      code: "parse.not-prefix",
      cause: "`not` is not a prefix operator; negate with `!done`",
      fix: "write `!done`",
    },
    {
      name: "not_prefix_call_in_conjunction",
      source: r"""proc f() -> Bool { true }
proc g() -> Bool { false }
let ok = not f() and g()
print $ok
""",
      code: "parse.not-prefix",
      cause: "negate with `!f()`",
      fix: "write `!f()`",
    },
    {
      name: "not_prefix_comparison",
      source: r"""let count = 1
if not count == 2 and count > 0 { print "x" }
""",
      code: "parse.not-prefix",
      cause: "negate with `!(count == 2)`",
      fix: "write `!(count == 2)`",
    },
    {
      name: "not_prefix_membership",
      source: r"""let ok = not 2 in [1]
print $ok
""",
      code: "parse.not-prefix",
      cause: "negate with `!(2 in [1])`",
      fix: "write `!(2 in [1])`",
    },
    {
      name: "not_prefix_grouped_operand",
      source: r"""let count = 1
let ok = not (count == 2)
print $ok
""",
      code: "parse.not-prefix",
      cause: "negate with `!(count == 2)`",
      fix: "write `!(count == 2)`",
    },
    {
      name: "not_prefix_pattern_test",
      source: r"""let found: Int? = 1
let ok = not found is null
print $ok
""",
      code: "parse.not-prefix",
      cause: "negate with `!(found is null)`",
      fix: "write `!(found is null)`",
    },
    {
      name: "not_prefix_conversion",
      source: r"""let raw: Any = true
let ok = not raw as Bool
print $ok
""",
      code: "parse.not-prefix",
      cause: "negate with `!(raw as Bool)`",
      fix: "write `!(raw as Bool)`",
    },
    {
      name: "text_repeated_with_star",
      source: r"""let pad = "0" * 3
print $pad
""",
      code: "check.operator-type",
      cause: "`text.repeat(count)` repeats text",
      fix: "",
    },
    {
      name: "text_index",
      source: r"""let word = "abc"
print ${word[0]}
""",
      code: "check.index-type",
      cause: "`text[start..end]` slices by character",
      fix: "",
    },
    {
      name: "bytes_index",
      source: r"""let data = bytes.from_text("abc")
let first = data[0]
print $first
""",
      code: "check.index-type",
      cause: "`data.byte_at(offset)` reads one byte as `Int?`",
      fix: "",
    },
    {
      name: "text_slice_method",
      source: r"""let word = "abc"
print ${word.slice(0, 1)}
""",
      code: "check.unknown-method",
      cause: "`text[start..end]` slices by character",
      fix: "",
    },
    {
      name: "text_chars_method",
      source: r"""let word = "abc"
for letter in word.chars() { print $letter }
""",
      code: "check.unknown-method",
      cause: "`for character in text` visits each character",
      fix: "",
    },
    {
      name: "text_index_of_method",
      source: r"""let at = "abc".index_of("b")
print $at
""",
      code: "check.unknown-method",
      cause: "`text.find(needle)` returns the byte offset as `Int?`",
      fix: "",
    },
    {
      name: "dollar_in_expression",
      source: r"""let count = 1
let next = $count + 1
print $next
""",
      code: "parse.dollar-name",
      cause: "use `count` here",
      fix: "write `count`",
    },
    {
      name: "redeclared_var",
      source: r"""var count = 1
var count = 2
print $count
""",
      code: "check.duplicate-name",
      cause: "duplicate name in scope",
      fix: "",
    },
    {
      name: "builtin_type_redeclared",
      source: r"""type Command = {argv: List[Str]}
let first: Command = {argv: ["ls"]}
print ${first.argv.len()}
""",
      code: "check.duplicate-name",
      cause: "XSH already defines a type `Command` in every file; choose another name for this one",
      fix: "",
    },
    {
      name: "failed_conversion_used_later",
      source: r"""let size = [1] as Int
let next = size + 1
print $next
""",
      code: "check.conversion",
      cause: "no conversion from List[Int] to Int",
      fix: "",
    },
    {
      name: "fail_in_a_function_returning_a_plain_value",
      source: r"""proc size(text: Str) -> Int {
  if text == "" { fail "empty" }
  text.byte_len()
}
print ${size("a")}
""",
      code: "check.type-mismatch",
      cause: "found Result",
      fix: "a function that can fail this way returns `Result[Int]`",
    },
    {
      name: "status_compared_to_int",
      source: r"""let status = run.status ls
if status == 0 { print ok }
""",
      code: "check.type-mismatch",
      cause: "expected Status, found Int",
      fix: "",
    },
    {
      name: "status_form_captured_with_try",
      source: r"""let status = try run.status ls
print done
""",
      code: "check.try-result",
      cause: "note: remove `try` and test the status",
      fix: "",
    },
    {
      name: "status_displayed",
      source: r"""let status = run.status ls
print $status
""",
      code: "check.display-conversion",
      cause: "note: show `.ok`, or the code a shell reports",
      fix: "",
    },
    {
      name: "digest_displayed",
      source: r"""let digest = hash.sha256(b"a")
print f"{digest}"
""",
      code: "check.display-conversion",
      cause: "note: write the digest as text with `.hex()`",
      fix: "",
    },
    {
      name: "error_arms_name_variants_only",
      source: r"""error StockError = Empty | Gone(url: Str)
proc fetch() -> Result[Int] { return Err(StockError.Empty("none")) }
let label = match fetch() {
  Ok(count) => "found"
  Err(StockError.Empty {..}) => "empty"
  Err(StockError.Gone {..}) => "gone"
}
print $label
""",
      code: "check.match-value-exhaustive",
      cause: "add `Err(_) => ...` after these arms",
      fix: "",
    },
    {
      name: "result_arms_with_nested_patterns_only",
      source: r"""let label = match "4".parse_int() {
  Ok(4) => "four"
}
print $label
""",
      code: "check.match-value-exhaustive",
      cause: "add `Ok(_) => ...` and `Err(_) => ...` after these arms",
      fix: "",
    },
    {
      name: "result_match_without_an_error_arm",
      source: r"""let label = match "4".parse_int() {
  Ok(count) => "found"
}
print $label
""",
      code: "check.match-value-exhaustive",
      cause: "missing variant(s) `Err`",
      fix: "",
    },
    {
      name: "type_named_after_a_builtin",
      source: r"""type Command = {name: Str}
print done
""",
      code: "check.duplicate-name",
      cause: "choose another name for this one",
      fix: "",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

# A value stage is a call, so an operator written after it applies to the
# whole pipeline in every expression position and needs the grouping fix.
test test_value_pipeline_stage_mistakes_name_the_real_cause { |ctx|
  for mistake in [
    {
      name: "pipeline_operand_in_assert",
      source: r"""let argv = ["a", "b"]
assert argv |> where . == "a" |> len == 1
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: r"""-> (argv |> where . == "a" |> len)""",
    },
    {
      name: "pipeline_operand_in_let",
      source: r"""let argv = ["a", "b"]
let wide = argv |> len() + 1
print $wide
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: "-> (argv |> len())",
    },
    {
      name: "pipeline_operand_in_if",
      source: r"""let argv = ["a", "b"]
if argv |> len() == 2 { print yes }
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: "-> (argv |> len())",
    },
    {
      name: "pipeline_operand_in_while",
      source: r"""var argv = ["a", "b"]
while argv |> len() > 0 { argv = [] }
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: "-> (argv |> len())",
    },
    {
      name: "pipeline_operand_in_return",
      source: r"""pure several(xs: List[Str]) -> Bool {
  return xs |> len() > 1
}
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: "-> (xs |> len())",
    },
    {
      name: "pipeline_operand_in_argument",
      source: r"""pure twice(n: Int) -> Int { n * 2 }
let doubled = twice(["a"] |> len() + 1)
print $doubled
""",
      code: "check.ambiguous-grouping",
      cause: "group a pipeline that an operator applies to",
      fix: r"""-> (["a"] |> len())""",
    },
    {
      name: "splice_of_field_path",
      source: r"""let job = {argv: ["echo", "hi"]}
run @job.argv
""",
      code: "check.splice-target",
      cause: "`@` splices a bound name, not a field path",
      fix: "bind it first: `let argv = job.argv`, then `@argv`",
    },
    {
      name: "splice_of_record",
      source: r"""let job = {argv: ["echo", "hi"]}
run @job
""",
      code: "check.splice-target",
      cause: "`@` splices require List values",
      fix: "",
    },
    {
      name: "pipeline_bare_value_stage",
      source: r"""let size = ["a"] |> where . == "a" |> len
print $size
""",
      code: "check.pipeline-stage",
      cause: "a value pipeline stage must be a call",
      fix: "-> len()",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

test test_result_compared_with_null_names_the_result_once_per_comparison { |ctx|
  let file = test.temp_file(ctx, name: "result_guard.xsh", contents: bytes.from_text("let parsed = \"4\".parse_int()\nif parsed == null or parsed < 0 { print bad }\n"))?
  let checked = run.capture --text "xsht" check $file
  let report = checked.stderr
  assert ! checked.status.exited_with(0), report
  let headers = [line for line in report.lines() if line.starts_with("err[") or line.starts_with("warn[")]
  assert headers.len() == 2, report
  let typed = [line for line in headers if line.starts_with("err[check.type-mismatch]: `parsed` is a Result[Int, Error], not ")]
  assert typed.len() == 2, report
  assert "check.operator-type" not in report, report
  assert "expected Result[Int, Error], found" not in report, report
  let hints = [line for line in report.lines() if line.starts_with("help: unwrap it with `parsed?` (propagate), `parsed ?? 0` (recover), or `match`")]
  assert hints.len() == 2, report
}

test test_splice_field_path_rewrite_checks_and_runs { |ctx|
  let file = test.temp_file(ctx, name: "splice_bound.xsh", contents: bytes.from_text("let job = {argv: [\"echo\", \"spliced-ok\"]}\nlet argv = job.argv\nrun @argv\n"))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stdout.trim() == "spliced-ok", ran.stdout
}

# A diagnostic that names the offending value's type, points at where that
# type comes from, states the rule and offers the edit with the line it makes.
type ShownLabel = {style: Str, text: Str}
type ShownFix = {message: Str, start_offset: Int, end_offset: Int, replacement: Str}
type Shown = {code: Str, message: Str, labels: List[ShownLabel], notes: List[Str], helps: List[Str], fixes: List[ShownFix]}

proc check_json(ctx: TestContext, name: Str, source: Bytes) [fs, process, error] -> Result[List[Shown]] {
  let file = test.temp_file(ctx, name:, contents: source)?
  let checked = run.capture --text "xsht" check --format json $file
  var found: List[Shown] = [json.decode(line)?.require(Shown)? for line in checked.stdout.lines()]
  found
}

# origin: the secondary label that says where the type comes from, or null
# when the diagnostic has none. becomes: the line the edit makes.
type Explained = {name: Str, source: Str, code: Str, cause: Str, origin: Str?, note: Str, fix: Str, becomes: Str}

pure explained_mistakes() -> List[Explained] {
  [
    {
      name: "detached_else",
      source: "let x = 1\nif x > 0 {\n  print yes\n}\nelse {\n  print no\n}\n",
      code: "parse.detached-else",
      cause: "a newline before `else` ends the `if` statement",
      origin: null,
      note: "the rule: a newline ends the `if` statement at its `}`",
      fix: "join `else` to the closing `}`",
      becomes: "} else {",
    },
    {
      name: "quoted_label",
      source: r"""let r = {"jan": "é", b: 2}
print ${r.jan}
""",
      code: "parse.quoted-field-label",
      cause: "write the label bare",
      origin: null,
      note: "still names the key \"jan\"",
      fix: "write the label bare",
      becomes: "let r = {jan: \"é\", b: 2}",
    },
    {
      name: "angle_bracket_type_arguments",
      source: "let v: Any = [1]\nlet ok = v is List[Int>\nprint $ok\n",
      code: "parse.expected-token",
      cause: "write `]` here",
      origin: null,
      note: "the rule: type arguments are written in square brackets",
      fix: "close the type arguments with `]`",
      becomes: "let ok = v is List[Int]",
    },
    {
      name: "angle_brackets_lexed_as_shift",
      source: "let v: Any = [[1]]\nlet ok = v is List[List[Int>>\nprint $ok\n",
      code: "parse.expected-token",
      cause: "write `]` here",
      origin: null,
      note: "the rule: type arguments are written in square brackets",
      fix: "close the type arguments with `]`",
      becomes: "let ok = v is List[List[Int]]",
    },
    {
      name: "angle_bracket_lexed_with_equals",
      source: "var xs: List[Int>= []\nprint \${xs.len()}\n",
      code: "parse.expected-token",
      cause: "write `]` here",
      origin: null,
      note: "the rule: type arguments are written in square brackets",
      fix: "close the type arguments with `]`",
      becomes: "var xs: List[Int] = []",
    },
    {
      name: "fallback_before_comparison",
      source: r"""let name: Str? = null
if name ?? "" != "ada" { print other }
""",
      code: "check.ambiguous-grouping",
      cause: "add parentheses around this operand",
      origin: null,
      note: "the rule: `??` binds looser than a comparison",
      fix: "add parentheses",
      becomes: "if (name ?? \"\") != \"ada\" { print other }",
    },
    {
      name: "result_fallback_before_membership",
      source: r"""let ports = {web: 80}
let known = ports.get("web") ?? 0 in [80, 443]
print $known
""",
      code: "check.ambiguous-grouping",
      cause: "add parentheses around this operand",
      origin: null,
      note: "without parentheses the fallback for this Int is the comparison's Bool",
      fix: "add parentheses",
      becomes: "let known = (ports.get(\"web\") ?? 0) in [80, 443]",
    },
    {
      name: "comparison_before_result_fallback",
      source: r"""let ports = {web: 80}
if 3 < ports.get("web") ?? 0 { print low }
""",
      code: "check.ambiguous-grouping",
      cause: "add parentheses around this operand",
      origin: null,
      note: "the rule: `??` binds looser than a comparison",
      fix: "add parentheses",
      becomes: "if 3 < (ports.get(\"web\") ?? 0) { print low }",
    },
    {
      name: "enum_qualified_variant",
      source: r"""enum Shape { Dot, Line(Int) }
let shape = Shape.Dot
print ${shape == Dot}
""",
      code: "check.unresolved-name",
      cause: "an enum is a type, not a value",
      origin: null,
      note: "the rule: an enum's variants are in scope by their own names",
      fix: "write `Dot`",
      becomes: "let shape = Dot",
    },
    {
      name: "enum_qualified_constructor",
      source: r"""enum Shape { Dot, Line(Int) }
let shape = Shape.Line(3)
print ${shape == Dot}
""",
      code: "check.unresolved-name",
      cause: "an enum is a type, not a value",
      origin: null,
      note: "the rule: an enum's variants are in scope by their own names",
      fix: "write `Line`",
      becomes: "let shape = Line(3)",
    },
    {
      name: "enum_qualified_pattern",
      source: r"""enum Shape { Dot, Line(Int) }
let shape: Shape = Dot
match shape {
  Shape.Dot => { print dot }
  Line(size) => { print $size }
}
""",
      code: "check.unresolved-name",
      cause: "an enum is a type, not a value",
      origin: null,
      note: "the rule: an enum's variants are in scope by their own names",
      fix: "write `Dot`",
      becomes: "Dot => { print dot }",
    },
  ]
}

proc assert_explained(ctx: TestContext, mistake: Explained) [fs, process, error] {
  let file = test.temp_file(ctx, name: mistake.name + ".xsh", contents: bytes.from_text(mistake.source))?
  let checked = run.capture --text "xsht" check $file
  let report = mistake.name + ":\n" + checked.stderr
  assert ! checked.status.exited_with(0), report
  let headers = [line for line in checked.stderr.lines() if line.starts_with("err[") or line.starts_with("warn[")]
  assert headers.len() == 1 and headers[0].starts_with("err[" + mistake.code + "]"), report
  assert [line for line in checked.stderr.lines() if line.starts_with("help: ") and line.ends_with(" ")] == [], report
  let found = check_json(ctx, mistake.name + "_json.xsh", bytes.from_text(mistake.source))?
  assert found.len() == 1 and found[0].code == mistake.code, report
  let shown = found[0]
  assert [label.text for label in shown.labels if label.style == "primary"] == [mistake.cause], report
  let origins = [label.text for label in shown.labels if label.style == "secondary"]
  match mistake.origin {
    null => assert origins == [], report
    else => assert origins == [mistake.origin ?? ""], report
  }
  assert [note for note in shown.notes if mistake.note in note].len() == 1, report
  assert shown.fixes.len() == 1 and shown.fixes[0].message == mistake.fix, report
  assert "the line becomes: `" + mistake.becomes + "`" in shown.helps, report
}

test test_diagnostics_name_the_type_its_origin_the_rule_and_the_fix { |ctx|
  for mistake in explained_mistakes() {
    assert_explained(ctx, mistake)
  }
}

pure code_counts(found: List[Shown]) -> Map[Str, Int] {
  var counts: Map[Str, Int] = {}
  for diagnostic in found {
    counts = counts.set(diagnostic.code, (counts.get(diagnostic.code) ?? 0) + 1)
  }
  counts
}

# Each explicit edit, applied by its byte offsets on its own, clears the
# diagnostic that offered it and adds no other.
test test_every_explicit_fix_checks_once_applied { |ctx|
  var programs = [{name: mistake.name, source: bytes.from_text(mistake.source)} for mistake in explained_mistakes()]
  for extra in [
    {name: "crlf_detached_else", source: "let x = 1\nif x > 0 {\n  print yes\n}\nelse {\n  print no\n}\n".replace("\n", with: "\r\n")},
    {name: "map_angle_bracket", source: "let v: Any = {}\nlet ok = v is Map[Str, Int>\nprint $ok\n"},
    {name: "dollar_name_timeout", source: "let limit = 5s\nlet status = run.status --timeout=$limit true\nprint \${status.exited_with(0)}\n"},
    {name: "dollar_name_field", source: "let r = {size: 1}\nlet next = $r.size + 1\nprint $next\n"},
    {name: "dollar_name_argument", source: "let word = \"abc\"\nlet size = [$word].len()\nprint $size\n"},
    {name: "compared_fallback_and", source: "let n: Int? = 1\nlet ready = true\nlet ok = n ?? 0 > 2 and ready\nprint $ok\n"},
    {name: "compared_fallback_after_and", source: "let n: Int? = 1\nlet ready = true\nlet ok = ready and n ?? 0 > 2 and !ready\nprint $ok\n"},
    {name: "compared_fallback_membership", source: "let n: Str? = null\nlet ready = true\nlet ok = n ?? \"a\" in [\"a\"] or ready\nprint $ok\n"},
    {name: "compared_fallback_chain", source: "let n: Int? = 1\nlet m: Int? = 1\nlet ready = true\nlet ok = n ?? m ?? 0 > 2 and ready\nprint $ok\n"},
    {name: "compared_fallback_chain_after_or", source: "let n: Int? = 1\nlet m: Int? = 1\nlet ready = true\nlet ok = ready or n ?? m ?? 0 > 2 or ready\nprint $ok\n"},
    {name: "compared_fallback_negative", source: "let n: Int? = 1\nlet ready = true\nlet ok = n ?? -1 > 2 and ready\nprint $ok\n"},
    {name: "compared_fallback_path", source: "let n: Path? = null\nlet ready = true\nlet ok = n ?? p\"/a\" == p\"/a\" and ready\nprint $ok\n"},
    {name: "comparison_before_fallback", source: "let ports = {web: 80}\nlet n = 3\nlet ok = n < ports.get(\"web\") ?? 0\nprint $ok\n"},
    {name: "comparison_before_fallback_and", source: "let ports = {web: 80}\nlet n = 3\nlet ok = n < ports.get(\"web\") ?? 0 and n > 1\nprint $ok\n"},
    {name: "comparison_before_fallback_after_and", source: "let ports = {web: 80}\nlet n = 3\nlet ok = n > 1 and n == ports.get(\"web\") ?? 0\nprint $ok\n"},
    {name: "comparison_before_fallback_or", source: "let ports = {web: 80}\nlet n = 3\nlet ok = n > 1 or n == ports.get(\"web\") ?? -1 or n > 2\nprint $ok\n"},
    {name: "comparison_before_fallback_chain", source: "let ports: Map[Int] = {web: 80}\nlet n = 3\nlet ok = n == ports.get(\"web\") ?? ports.get(\"dns\") ?? 0\nprint $ok\n"},
    {name: "comparison_before_fallback_name", source: "let ports = {web: 80}\nlet n = 3\nlet other = 2\nlet ok = n == ports.get(\"web\") ?? other\nprint $ok\n"},
    {name: "membership_before_fallback", source: "let groups = {web: [80]}\nlet n = 80\nlet ok = n in groups.get(\"web\") ?? []\nprint $ok\n"},
    {name: "dollar_name_assignment", source: "var count = 1\n$count = 2\nprint $count\n"},
    {name: "not_prefix_name", source: "let done = false\nif not done { print yes }\n"},
    {name: "not_prefix_comparison", source: "let count = 1\nif not count == 2 and count > 0 { print yes }\n"},
    {name: "not_prefix_membership", source: "let ok = not 2 in [1]\nprint $ok\n"},
    {name: "not_prefix_pattern_test", source: "let found: Int? = 1\nlet ok = not found is null\nprint $ok\n"},
    {name: "not_prefix_nested", source: "let done = false\nlet ok = not not done\nprint $ok\n"},
    {name: "not_prefix_nested_comparison", source: "let count = 1\nlet ok = not not count == 2\nprint $ok\n"},
  ] {
    programs += [{name: extra.name, source: bytes.from_text(extra.source)}]
  }
  for program in programs {
    let found = check_json(ctx, program.name + ".xsh", program.source)?
    let before = code_counts(found)
    var fixes = 0
    for diagnostic in found {
      for fix in diagnostic.fixes {
        fixes += 1
        let fixed = bytes.concat([program.source[0..fix.start_offset], bytes.from_text(fix.replacement), program.source[fix.end_offset..]])
        let after = code_counts(check_json(ctx, f"{program.name}_fixed_{fixes}.xsh", fixed)?)
        let report = program.name + ": " + fix.message + "\nbefore: " + json.encode(before)? + "\nafter: " + json.encode(after)?
        assert (after.get(diagnostic.code) ?? 0) < (before.get(diagnostic.code) ?? 0), report
        assert [code for code in after.keys() if (after.get(code) ?? 0) > (before.get(code) ?? 0)] == [], report
      }
    }
    assert fixes >= 1, program.name
  }
}

test test_an_import_that_found_no_module_is_not_asked_for_again { |ctx|
  let found = check_json(ctx, "module_not_found.xsh", b"use stock\nlet price = stock.lookup(\"bolt\")?\nprint $price\n")?
  assert [diagnostic.code for diagnostic in found] == ["check.unknown-module", "check.unresolved-name"], json.encode(found)?
  assert found[1].notes == [], json.encode(found)?
}

test test_a_declared_type_used_as_a_namespace_is_not_an_import { |ctx|
  let source = "enum Color { Red }\npure code(color: Color.Red) -> Int { 1 }\n"
  let found = check_json(ctx, "declared_type_namespace.xsh", bytes.from_text(source))?
  assert found[0].message == "unknown type namespace", json.encode(found)?
  assert found[0].notes == [], json.encode(found)?
}

test test_a_repeated_unknown_field_is_not_paired_with_the_map_entry_fields { |ctx|
  let source = "let counts: Map[Int] = {a: 1}\nfor {address, address} in counts { print seen }\n"
  let found = check_json(ctx, "repeated_unknown_field.xsh", bytes.from_text(source))?
  let unknown = [diagnostic for diagnostic in found if diagnostic.message == "unknown destructured field `address`"]
  assert unknown.len() == 1, json.encode(found)?
  assert unknown[0].helps == [], json.encode(found)?
}

# Where an edit would not check, or the type came from an earlier error, the
# diagnostic offers no edit and never shows the type left by that error.
type Unedited = {name: Str, source: Str, code: Str, help: Str?}

test test_no_edit_where_it_would_not_check { |ctx|
  let unedited: List[Unedited] = [
    {name: "pattern_on_unknown_type", source: "proc read_page() -> Result[nosuch.Page] { return 1 }\nlet answer = match read_page() {\n  Ok(answer) => answer\n  Err(error) => { exit 4 }\n}\nprint \${answer.pages}\n", code: "check.pattern-type", help: null},
    {name: "fallback_on_unknown_type", source: "proc read_page() -> nosuch.Page { return 1 }\nproc main2() -> Result[Int] {\n  let q = read_page() ?? 0\n  q\n}\n", code: "check.result-fallback", help: null},
    {name: "null_safe_field_on_unknown_type", source: "proc read_page() -> nosuch.Page { return 1 }\nproc main2() -> Result[Int] {\n  print \${read_page()?.x}\n  1\n}\n", code: "check.null-safe-field", help: null},
    {name: "foreign_guard_on_an_else_arm", source: "match 1 {\n  else when true => print 1\n}\n", code: "parse.match-else-arm", help: null},
    {name: "dollar_before_reserved_word", source: "let kinds = [$type]\nprint $kinds\n", code: "parse.dollar-name", help: null},
    {name: "comparison_before_bool_fallback", source: "let flags = {web: true}\nlet on = true\nlet ok = on == flags.get(\"web\") ?? false\nprint $ok\n", code: "check.type-mismatch", help: null},
    {name: "ok_pattern_on_optional", source: "let n: Int? = null\nmatch n {\n  Ok(v) => print $v\n  null => print none\n}\n", code: "check.pattern-type", help: "match the value directly: bind it with a name or match a literal"},
  ]
  for mistake in unedited {
    let found = check_json(ctx, mistake.name + ".xsh", bytes.from_text(mistake.source))?
    let encoded = json.encode(found)?
    let report = mistake.name + ": " + encoded
    let targeted = [diagnostic for diagnostic in found if diagnostic.code == mistake.code]
    assert targeted.len() >= 1, report
    assert [diagnostic for diagnostic in targeted if diagnostic.fixes != []] == [], report
    assert ! ("<invalid>" in encoded), report
    match mistake.help {
      null => {}
      else => assert [diagnostic for diagnostic in targeted if (mistake.help ?? "") in diagnostic.helps] != [], report
    }
  }
}

# A mistake whose repair the checker cannot know exactly: a note says what to
# write. `note: null` is a program close to one of these that must not get it.
type Noted = {name: Str, source: Str, code: Str, note: Str?}

const store_module = """##! Orders.
## One order.
export type Order = {id: Int}
## What a store can report.
export error Store = Missing(id: Int) | Closed
"""

pure noted_mistakes() -> List[Noted] {
  [
    {
      name: "capture_mode_after_an_option",
      source: "let out = run.capture --timeout 5s --text echo hi\nprint \${out.stdout}\n",
      code: "parse.capture-mode",
      note: "the mode comes first: write `run.capture --text` or `run.capture --bytes`",
    },
    {
      name: "capture_without_a_mode",
      source: "let out = run.capture (\"echo\") hi\nprint \${out.stdout}\n",
      code: "parse.expected-word",
      note: "the mode comes first: write `run.capture --text` or `run.capture --bytes`",
    },
    {
      name: "escaped_quote_ends_a_raw_regex",
      source: r"""let line = rx"a\"([^\"]*)\" b"
print $line
""",
      code: "lex.unexpected-character",
      note: "to put a quote inside it, use three quotes on each side",
    },
    {
      name: "raw_regex_cut_at_its_escape",
      source: r"""let quoted = rx"[a-z]\"
print $quoted
""",
      code: "check.regex-literal",
      note: "to put a quote inside it, use three quotes on each side",
    },
    {
      name: "regex_wrong_for_another_reason",
      source: "let open = rx\"(a\"\nprint $open\n",
      code: "check.regex-literal",
      note: null,
    },
    {
      name: "command_in_a_pure_function",
      source: "pure shout(n: Int) -> Int {\n  print $n\n  n\n}\nprint \${shout(1)}\n",
      code: "check.pure-command",
      note: "declare the function with `proc` to run commands in it",
    },
    {
      name: "removed_membership_method",
      source: "let word = \"abc\"\nif word.contains(\"b\") { print yes }\n",
      code: "check.removed-membership",
      note: "write `\"b\" in word`, or `\"b\" not in word` for the opposite test",
    },
    {
      name: "raw_text_ending_in_a_backslash_before_another_mistake",
      source: "let s = r\"a\\\" ^\nprint $s\n",
      code: "lex.unexpected-character",
      note: null,
    },
    {
      name: "command_ending_a_pure_function",
      source: "pure shout() -> Unit {\n  print hi\n}\nshout()\n",
      code: "check.pure-command",
      note: "declare the function with `proc` to run commands in it",
    },
    {
      name: "type_qualified_by_a_builtin_type",
      source: "let count: Int.Small = 1\nprint $count\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "type_qualified_by_a_standard_record",
      source: "proc show(user: User.Name) { print a }\nshow(1)\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "field_of_an_unknown_name",
      source: "let total = missing.count + 1\nprint $total\n",
      code: "check.unresolved-name",
      note: "nothing in this file is named `missing`; if it is a module, add `use missing`",
    },
    {
      name: "tripled_regex_ending_in_a_backslash",
      source: "let q = rx\"\"\"a\\\"\"\"\nprint $q\n",
      code: "check.regex-literal",
      note: null,
    },
    {
      name: "type_qualified_by_a_local_type",
      source: "enum Color { Red }\nproc show(color: Color.Red) { print a }\nshow(Red)\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "type_of_a_renamed_module",
      source: "use store as shop\nproc show(order: store.Order) { print a }\nshow({id: 1})\n",
      code: "check.unknown-namespace",
      note: "or write the name that its `use` gives it",
    },
    {
      name: "general_error_from_a_parameter",
      source: "error Store = Closed\npure show(e: Store) -> Str {\n  match e { Store.Closed => \"closed\" }\n}\npure caller(e: Error) -> Str { show(e) }\nprint \${caller(error(\"x\"))}\n",
      code: "check.type-mismatch",
      note: "a general `Error`, such as the `e` of an `Err(e)` arm, may come from any family",
    },
    {
      name: "membership_method_of_a_module",
      source: "use store\nprint \${store.has(\"Order\")}\n",
      code: "check.removed-membership",
      note: null,
    },
    {
      name: "removed_membership_method_with_a_fallback",
      source: "let word = \"abc\"\nlet part: Str? = null\nif word.contains(part ?? \"b\") { print yes }\n",
      code: "check.removed-membership",
      note: "write `(part ?? \"b\") in word`, or `(part ?? \"b\") not in word` for the opposite test",
    },
    {
      name: "removed_membership_method_with_a_joined_text",
      source: "let word = \"abc\"\nif (word + \"d\").contains(\"c\" + \"d\") { print yes }\n",
      code: "check.removed-membership",
      note: "write `\"c\" + \"d\" in word + \"d\"`, or `\"c\" + \"d\" not in word + \"d\"` for the opposite test",
    },
    {
      name: "imported_type_without_its_module",
      source: "use store\nproc show(order: Order) { print \${order.id} }\nshow({id: 1})\n",
      code: "check.unknown-type",
      note: "write `store.Order`",
    },
    {
      name: "type_that_no_module_exports",
      source: "use store\nproc show(order: Parcel) { print a }\nshow({id: 1})\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "type_of_a_module_not_imported",
      source: "proc show(order: store.Order) { print a }\nshow({id: 1})\n",
      code: "check.unknown-namespace",
      note: "no module is loaded as `store`",
    },
    {
      name: "uncalled_error_variant_of_an_imported_module",
      source: "use store\nlet failure = store.Store.Missing\nprint \${failure.message}\n",
      code: "check.error-constructor",
      note: "write `store.Store.Missing(id: …)`",
    },
    {
      name: "missing_type_of_an_imported_module",
      source: "use store\nproc show(order: store.Parcel) { print a }\nshow({id: 1})\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "missing_type_of_a_standard_module",
      source: "proc show(order: fs.Parcel) { print a }\nshow({id: 1})\n",
      code: "check.unknown-type",
      note: null,
    },
    {
      name: "error_variant_of_a_module_not_imported",
      source: "pure name(e: Error) -> Str {\n  match e {\n    store.Store.Closed => \"closed\"\n    else => \"other\"\n  }\n}\nprint \${name(error(\"x\"))}\n",
      code: "check.pattern-constructor",
      note: "no module is loaded as `store`",
    },
    {
      name: "unknown_error_variant_of_an_imported_module",
      source: "use store\npure name(e: Error) -> Str {\n  match e {\n    store.Store.Lost => \"lost\"\n    else => \"other\"\n  }\n}\nprint \${name(error(\"x\"))}\n",
      code: "check.pattern-constructor",
      note: null,
    },
    {
      name: "general_error_passed_as_one_family",
      source: "use store\npure name(e: store.Store) -> Str {\n  match e {\n    store.Store.Missing {..} => \"missing\"\n    store.Store.Closed => \"closed\"\n  }\n}\nmatch json.decode(\"1\") {\n  Ok(_) => print ok\n  Err(e) => print \${name(e)}\n}\n",
      code: "check.type-mismatch",
      note: "take an `Error` here and match its variants with an `else =>` arm",
    },
    {
      name: "unhandled_results_in_a_list",
      source: "proc parse(text: Str) -> Result[Int] { text.parse_int() }\nlet parsed = [parse(text) for text in [\"1\"]]\nlet found: List[Int] = parsed\nprint \${found.len()}\n",
      code: "check.type-mismatch",
      note: "each item is still a Result",
    },
    {
      name: "list_of_another_item_type",
      source: "let texts = [\"1\"]\nlet found: List[Int] = texts\nprint \${found.len()}\n",
      code: "check.type-mismatch",
      note: null,
    },
    {
      name: "pattern_test_that_binds",
      source: "let n = \"3\".parse_int()\nif n is Ok(value) { print $value }\n",
      code: "check.pattern-test-binding",
      note: "bind it with `if let PATTERN = VALUE { ... }`",
    },
    {
      name: "match_on_an_error_without_else",
      source: "use store\npure name(e: Error) -> Str {\n  match e {\n    store.Store.Closed => \"closed\"\n  }\n}\nprint \${name(error(\"x\"))}\n",
      code: "check.match-value-exhaustive",
      note: "an `Error` can hold an error of any family; end the match with `else => VALUE`",
    },
    {
      name: "match_on_text_without_else",
      source: "let word = \"a\"\nlet n = match word {\n  \"a\" => 1\n}\nprint $n\n",
      code: "check.match-value-exhaustive",
      note: "end the match with `else => VALUE` for the values its arms leave out",
    },
    {
      name: "else_after_a_whole_family",
      source: "error Store = Missing(id: Int) | Closed\npure name(e: Store) -> Str {\n  match e {\n    Store.Missing {..} => \"missing\"\n    Store.Closed => \"closed\"\n    else => \"other\"\n  }\n}\nprint \${name(Store.Closed())}\n",
      code: "check.unreachable-match-arm",
      note: "or take the value as `Error` if it can hold any other error",
    },
    {
      name: "else_after_every_bool",
      source: "let n = match 1 < 2 {\n  true => 1\n  false => 2\n  else => 3\n}\nprint $n\n",
      code: "check.unreachable-match-arm",
      note: "the arms before it cover every value; delete this arm",
    },
    {
      name: "digest_in_text",
      source: "let sum = hash.sha256(bytes.from_text(\"a\"))\nprint \${sum}\n",
      code: "check.display-conversion",
      note: "write the digest as text with `.hex()`",
    },
    {
      name: "int_for_a_duration",
      source: "let limit: Duration = 250\nprint \${limit}\n",
      code: "check.type-mismatch",
      note: "an Int of milliseconds becomes one as `1ms * count`",
    },
    {
      name: "text_for_a_duration",
      source: "let limit: Duration = \"30s\"\nprint \${limit}\n",
      code: "check.type-mismatch",
      note: "a Duration is written `30s` or `250ms`, without quotes",
    },
    {
      name: "arm_after_its_values_are_covered",
      source: "let n: Int? = 3\nmatch n {\n  any => print $any\n  null => print none\n}\n",
      code: "check.unreachable-match-arm",
      note: "move it before the arm that covers its values",
    },
  ]
}

test test_a_note_says_what_to_write { |ctx|
  let root = test.temp_dir(ctx, name: "noted-mistakes")?
  fp"{root}/store.xsh".write_atomic(store_module)
  for mistake in noted_mistakes() {
    let file = fp"{root}/{mistake.name}.xsh"
    file.write_atomic(mistake.source)
    let checked = run.capture --text "xsht" check --format json $file
    let report = mistake.name + ": " + checked.stdout
    let found: List[Shown] = [json.decode(line)?.require(Shown)? for line in checked.stdout.lines()]
    let targeted = [diagnostic for diagnostic in found if diagnostic.code == mistake.code]
    assert targeted != [], report
    match mistake.note {
      null => assert [diagnostic for diagnostic in targeted if diagnostic.notes != []] == [], report
      else => assert [diagnostic for diagnostic in targeted if [note for note in diagnostic.notes if (mistake.note ?? "") in note] != []] != [], report
    }
  }
}
