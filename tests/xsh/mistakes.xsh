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
      code: "parse.expected-token",
      cause: "`try` takes a block or a run form, not the expression `put(\"k\", value: \"v\")`",
      fix: "a call that can fail already returns its `Result`: drop `try` (`let r = put(\"k\", value: \"v\")`) to keep the `Result`, or write `try { put(\"k\", value: \"v\")? }` to capture failures inside a larger block",
    },
    {
      name: "try_method_call_without_block",
      source: r"""let n = try "12".parse_int()
print (n ?? 0)
""",
      code: "parse.expected-token",
      cause: "`try` takes a block or a run form, not the expression `\"12\".parse_int()`",
      fix: "drop `try` (`let r = \"12\".parse_int()`) to keep the `Result`",
    },
    {
      name: "try_before_cd_scope",
      source: r"""let r = try cd (p"/") {
  run.capture --text ls
}
""",
      code: "parse.expected-token",
      cause: "`try` takes a block or a run form, not the expression `cd (p\"/\") { ...`",
      fix: "the scope block already yields a `Result` when used as a value: drop `try`",
    },
    {
      name: "try_before_env_scope",
      source: r"""let r = try env ({A: "1"}) {
  run.capture --text ls
}
""",
      code: "parse.expected-token",
      cause: "`try` takes a block or a run form, not the expression `env ({A: \"1\"}) { ...`",
      fix: "the scope block already yields a `Result` when used as a value: drop `try`",
    },
  ] {
    assert_one_diagnostic(ctx, mistake)
  }
}

test test_dropping_try_from_a_failing_call_keeps_its_result { |ctx|
  let wrapped = test.temp_file(ctx, name: "try_call.xsh", contents: bytes.from_text("let n = try \"12\".parse_int()\nprint (n ?? 0)\n"))?
  let rejected = run.capture --text "xsht" check $wrapped
  assert ! rejected.status.exited_with(0), rejected.stderr
  assert "err[parse.expected-token]" in rejected.stderr, rejected.stderr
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
      # A `Result[Bool]` condition propagates in a function that can fail,
      # so the mistake left is writing one where nothing can.
      name: "fallible_bool_condition",
      source: r"""pure known(text: Str) -> Result[Bool] {
  Ok(text != "")
}

pure present() -> Bool {
  if known("tmp") { return true }
  false
}
""",
      code: "check.try-context",
      cause: "a `Result[Bool]` condition propagates its failure",
      fix: "",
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
      name: "result_field_of_captured_command",
      source: r"""let out = try run.capture --text echo hi
let status = out.status
print ${status}
""",
      code: "check.field-access",
      cause: "`out` is a Result[",
      fix: "unwrap it with `out?` (propagate)",
    },
    {
      name: "result_field_of_record_call",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let rec = get()
let name = rec.name
print ${name}
""",
      code: "check.field-access",
      cause: "`rec` is a Result[Record, Error], not a record",
      fix: "`rec ?? fallback` (recover)",
    },
    {
      name: "result_field_of_nested_scope_tail",
      source: r"""let out = cd (p"/tmp") {
  env ({MIGRATION_ID: "1"}) {
    run.capture --text echo hi
  }
}?
let stdout = out.stdout
print ${stdout}
""",
      code: "check.field-access",
      cause: "`out` is a Result[Record, Error], not a record",
      fix: "the `env` scope is the tail of the `cd` body, so its Result is the body's value; add `?` after its `}`",
    },
    {
      name: "result_field_of_scope_call_tail",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let rec = cd (p"/tmp") { get() }?
let name = rec.name
print ${name}
""",
      code: "check.field-access",
      cause: "`rec` is a Result[Record, Error], not a record",
      fix: "`get()` is the tail of the `cd` body, so its Result is the body's value; add `?` after it",
    },
    {
      name: "result_method_of_scope_call_tail",
      source: r"""let count = env ({A: "1"}) { "4".parse_int() }?
let text = count.byte_len()
print ${text}
""",
      code: "check.unknown-method",
      cause: "unknown method `byte_len` on Result[Int, Error]",
      fix: "`\"4\".parse_int()` is the tail of the `env` body",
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
      name: "result_field_of_unpropagated_scope",
      source: r"""let out = cd (p"/tmp") { run.capture --text echo hi }
let stdout = out.stdout
print ${stdout}
""",
      code: "check.field-access",
      cause: "`out` is a Result[Record, Error], not a record",
      fix: "unwrap it with `out?` (propagate), `out ?? fallback` (recover), or `match`",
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
      cause: "operators never join paths",
      fix: "",
    },
    {
      name: "path_compound_append",
      source: r"""var target = p"/tmp"
target += "/x"
print $target
""",
      code: "check.operator-type",
      cause: "operators never join paths",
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
      name: "dollar_in_expression",
      source: r"""let count = 1
let next = $count + 1
print $next
""",
      code: "parse.expected-expression",
      cause: "use `count` here",
      fix: "",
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
      name: "status_compared_to_int",
      source: r"""let status = run.status ls
if status == 0 { print ok }
""",
      code: "check.type-mismatch",
      cause: "expected Status, found Int",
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

test test_nested_scope_tail_points_at_the_inner_scope { |ctx|
  let source = "let out = cd (p\"/tmp\") {\n  env ({A: \"1\"}) {\n    run.capture --text echo hi\n  }\n}?\nlet stdout = out.stdout\nprint $stdout\n"
  let file = test.temp_file(ctx, name: "nested_scope_tail.xsh", contents: bytes.from_text(source))?
  let checked = run.capture --text "xsht" check $file
  let report = checked.stderr
  assert ! checked.status.exited_with(0), report
  let lines = report.lines()
  let marker = [index for index in range(lines.len()) if lines[index] == "    - add `?` here"]
  assert marker.len() == 1, report
  assert lines[marker[0] - 1] == "    }", report
  assert "unwrap it with" not in report, report

  let fixed = "let out = cd (p\"/tmp\") {\n  env ({A: \"1\"}) {\n    run.capture --text echo hi\n  }?\n}?\nlet stdout = out.stdout\nprint $stdout\n"
  let repaired = test.temp_file(ctx, name: "nested_scope_tail_fixed.xsh", contents: bytes.from_text(fixed))?
  let rechecked = run.capture --text "xsht" check $repaired
  assert rechecked.status.exited_with(0), rechecked.stderr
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
  let file = test.temp_file(ctx, name: name, contents: source)?
  let checked = run.capture --text "xsht" check --format json $file
  var found: List[Shown] = []
  for line in checked.stdout.lines() {
    found = found.push(json.decode(line)?.require(Shown)?)
  }
  found
}

# origin: the secondary label that says where the type comes from, or null
# when the diagnostic has none. becomes: the line the edit makes.
type Explained = {name: Str, source: Str, code: Str, cause: Str, origin: Str?, note: Str, fix: Str, becomes: Str}

pure explained_mistakes() -> List[Explained] {
  [
    {
      name: "try_on_proc_call",
      source: r"""proc date_ns(date: Str) -> Int {
  date.byte_len()
}
let today = date_ns("x")?
print $today
""",
      code: "check.try-result",
      cause: "this call has type Int, not Result",
      origin: "`date_ns` returns Int",
      note: "`date_ns` is declared `proc date_ns(date: Str) -> Int` at line 1; a proc's failures propagate to its caller on their own",
      fix: "drop the `?`",
      becomes: "let today = date_ns(\"x\")",
    },
    {
      name: "try_on_plain_value",
      source: "let n = 3\nlet m = n?\nprint $m\n",
      code: "check.try-result",
      cause: "this value has type Int, not Result",
      origin: null,
      note: "the rule: `?` unwraps a Result",
      fix: "drop the `?`",
      becomes: "let m = n",
    },
    {
      name: "try_in_uncalled_pure_function",
      source: r"""pure first(xs: List[Str]) -> Str {
  let n = "3".parse_int()?
  xs[n]
}
""",
      code: "check.try-context",
      cause: "`?` requires a Result-returning context",
      origin: "`first` returns Str, not a Result",
      note: "`first` is declared `pure first(xs: List[Str]) -> Str` at line 1",
      fix: "declare the return a Result so the failure reaches the caller",
      becomes: "pure first(xs: List[Str]) -> Result[Str] {",
    },
    {
      name: "try_under_string_default_with_arrow_and_brace",
      source: r"""pure g(sep: Str = "->{") -> Int {
  let n = "3".parse_int()?
  n
}
""",
      code: "check.try-context",
      cause: "`?` requires a Result-returning context",
      origin: "`g` returns Int, not a Result",
      note: "`g` is declared `pure g(sep: Str = \"->{\") -> Int` at line 1",
      fix: "declare the return a Result so the failure reaches the caller",
      becomes: "pure g(sep: Str = \"->{\") -> Result[Int] {",
    },
    {
      name: "try_under_non_ascii_header",
      source: r"""pure g(sep: Str = "éü") -> Int {
  let n = "3".parse_int()?
  n
}
""",
      code: "check.try-context",
      cause: "`?` requires a Result-returning context",
      origin: "`g` returns Int, not a Result",
      note: "`g` is declared `pure g(sep: Str = \"éü\") -> Int` at line 1",
      fix: "declare the return a Result so the failure reaches the caller",
      becomes: "pure g(sep: Str = \"éü\") -> Result[Int] {",
    },
    {
      name: "fallback_after_non_ascii",
      source: "let label = \"größe\"\nlet n = label.byte_len()\nlet m = n ?? 0\nprint $m\n",
      code: "check.result-fallback",
      cause: "`n` has type Int, never null or an error",
      origin: null,
      note: "the rule: `??` supplies a value when a Result holds an error or an Optional holds null",
      fix: "drop the `?? 0`",
      becomes: "let m = n",
    },
    {
      name: "ok_pattern_in_last_arm",
      source: "let n = 3\nmatch n {\n  1 => print one\n  Ok(v) => print $v\n}\n",
      code: "check.pattern-type",
      cause: "the matched value has type Int, not Result",
      origin: null,
      note: "the rule: `Ok(...)` and `Err(...)` match the two cases of a Result",
      fix: "match the value itself",
      becomes: "v => print $v",
    },
    {
      name: "null_safe_field_on_record",
      source: r"""let r = {a: "é"}
print ${r?.a}
""",
      code: "check.null-safe-field",
      cause: "the receiver has type Record, never null or an error",
      origin: null,
      note: "the rule: `?.` reads a field only when",
      fix: "read the field with `.`",
      becomes: r"print ${r.a}",
    },
    {
      name: "field_of_unpropagated_call",
      source: r"""type Rec = {name: Str}
proc get() -> Result[Rec, Error] { return {name: "a"} }
let rec = get()
let name = rec.name
print ${name}
""",
      code: "check.field-access",
      cause: "`rec` is a Result[Record, Error], not a record",
      origin: "the Result comes from `get()`",
      note: "the rule: a field is read from a record",
      fix: "add `?` where the Result is produced, so `rec` holds the value",
      becomes: "let rec = get()?",
    },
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
      source: "var xs: List[Int> = []\nprint \${xs.len()}\n",
      code: "parse.expected-token",
      cause: "write `]` here",
      origin: null,
      note: "the rule: type arguments are written in square brackets",
      fix: "close the type arguments with `]`",
      becomes: "var xs: List[Int] = []",
    },
    {
      name: "angle_brackets_lexed_as_shift",
      source: "var xs: List[List[Int>> = []\nprint \${xs.len()}\n",
      code: "parse.expected-token",
      cause: "write `]` here",
      origin: null,
      note: "the rule: type arguments are written in square brackets",
      fix: "close the type arguments with `]`",
      becomes: "var xs: List[List[Int]] = []",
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
    {name: "crlf_try_on_plain_value", source: "let n = 3\nlet m = n?\nprint $m\n".replace("\n", with: "\r\n")},
    {name: "map_angle_bracket", source: "var m: Map[Str, Int> = {}\nprint \${m.len()}\n"},
    {name: "null_safe_field_after_parentheses", source: "let r = {a: {b: 1}}\nlet q = r.a\nprint \${(q)?.b}\n"},
    {name: "field_of_ok_value", source: "let rec = Ok({name: \"a\"})\nprint \${rec.name}\n"},
  ] {
    programs = programs.push({name: extra.name, source: bytes.from_text(extra.source)})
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

# Where an edit would not check, or the type came from an earlier error, the
# diagnostic offers no edit and never shows the type left by that error.
type Unedited = {name: Str, source: Str, code: Str, help: Str?}

test test_no_edit_where_it_would_not_check { |ctx|
  let unedited: List[Unedited] = [
    {name: "pattern_on_unknown_type", source: "proc read_page() -> Result[nosuch.Page] { return 1 }\nlet answer = match read_page() {\n  Ok(answer) => answer\n  Err(error) => { exit 4 }\n}\nprint \${answer.pages}\n", code: "check.pattern-type", help: null},
    {name: "fallback_on_unknown_type", source: "proc read_page() -> nosuch.Page { return 1 }\nproc main2() -> Result[Int] {\n  let q = read_page() ?? 0\n  q\n}\n", code: "check.result-fallback", help: null},
    {name: "null_safe_field_on_unknown_type", source: "proc read_page() -> nosuch.Page { return 1 }\nproc main2() -> Result[Int] {\n  print \${read_page()?.x}\n  1\n}\n", code: "check.null-safe-field", help: null},
    {name: "fallback_after_parenthesised_left", source: "let n = 3\nlet m = (n + 1) ?? 0\nprint $m\n", code: "check.result-fallback", help: "drop `??` and its fallback `0`"},
    {name: "fallback_before_parenthesised_right", source: "let n = 3\nlet m = n ?? (n + 1)\nprint $m\n", code: "check.result-fallback", help: "drop `??` and its fallback `n + 1`"},
    {name: "fallback_inside_parentheses", source: "let n = 3\nlet m = (n ?? 0) + 1\nprint $m\n", code: "check.result-fallback", help: "drop `??` and its fallback `0`"},
    {name: "try_on_parenthesised_value", source: "let n = 3\nlet m = (n + 1)?\nprint $m\n", code: "check.try-result", help: "drop the `?`"},
    {name: "try_in_function_returning_a_callable", source: "pure adder(s: Str) -> pure(v: Int) -> Int {\n  let n = s.parse_int()?\n  { |v| v + n }\n}\n", code: "check.try-context", help: "or declare `proc adder(...)`: a proc's failures propagate to its caller"},
    {name: "try_in_called_pure_function", source: "pure first(xs: List[Str]) -> Str {\n  let n = \"3\".parse_int()?\n  xs[n]\n}\nprint \${first([\"a\"])}\n", code: "check.try-context", help: "declare the return `Result[Str]` so the failure reaches the caller; each call then holds a Result to unwrap with `?` or `??`"},
    {name: "ok_pattern_before_else", source: "let n = 3\nmatch n {\n  Ok(v) => print $v\n  else => print other\n}\n", code: "check.pattern-type", help: "match the value directly: bind it with a name or match a literal"},
    {name: "ok_pattern_on_optional", source: "let n: Int? = null\nmatch n {\n  Ok(v) => print $v\n  null => print none\n}\n", code: "check.pattern-type", help: "match the value directly: bind it with a name or match a literal"},
    {name: "ok_pattern_in_if_let", source: "let n = 3\nif let Ok(v) = n {\n  print $v\n}\n", code: "check.pattern-type", help: "match the value directly: bind it with a name or match a literal"},
    {name: "field_of_annotated_result", source: "type Rec = {name: Str}\nproc get() -> Result[Rec, Error] { return {name: \"a\"} }\nlet rec: Result[Rec] = get()\nprint \${rec.name}\n", code: "check.field-access", help: null},
    {name: "field_of_result_in_pure_function", source: "type Rec = {name: Str}\npure get() -> Result[Rec] { Ok({name: \"a\"}) }\npure h() -> Str {\n  let rec = get()\n  rec.name\n}\nprint \${h()}\n", code: "check.field-access", help: null},
    {name: "field_of_result_from_if", source: "type Rec = {name: Str}\nproc get() -> Result[Rec, Error] { return {name: \"a\"} }\nlet rec = if true { get() } else { get() }\nprint \${rec.name}\n", code: "check.field-access", help: null},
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
