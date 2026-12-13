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
print ${half(8)?} ${try half(3) ?? -1}
exit 3 if sign(5) == 1
print unreachable
"""
  let ran = test.expect(ctx, source, status: 3)?
  assert ran.stdout == "-1 1 2 0\n1\n3\nvalue\n4 -1\n", ran.stdout
  check_clean(ctx, "if_guard", source)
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

test test_an_optional_var_may_omit_its_value { |ctx|
  let source = r"""var found: Str?
print ${found == null}
for name in ["a", "bb", "c"] {
  found = name when name.byte_len() == 2
}
print ${found ?? "none"}
var rows: List[Int]?
rows = [1, 2]
print ${rows?.len() ?? 0}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "true\nbb\n2\n", ran.stdout
  check_clean(ctx, "optional_var", source)
  # Without definite-assignment analysis, any other binding needs its value.
  let plain = test.run_script(ctx, "var count: Int\ncount = 1\n")?
  assert ! plain.success, plain.stderr
  assert "only a `var` of an Optional type (`T?`) may omit its value" in plain.stderr, plain.stderr
  let fixed = test.run_script(ctx, "let name: Str?\n")?
  assert ! fixed.success, fixed.stderr
  assert "a `let` or `const` binding needs its value" in fixed.stderr, fixed.stderr
}

test test_a_bool_statement_runs_and_discards_its_value { |ctx|
  let source = r"""var calls = 0
proc mark(seen: List[Str], name: Str) -> Bool {
  calls += 1
  name in seen
}
mark(["a"], "a")
proc check(n: Int) {
  n > 0
  mark([], "b")
  print f"checked {n}"
}
check(2)
for i in [1, 2] { i == 1 }
print $calls
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "checked 2\n2\n", ran.stdout
  check_clean(ctx, "bool_statement", source)
  let file = test.temp_file(ctx, name: "bool_lint.xsh", contents: bytes.from_text(source))?
  let linted = run.capture --text "xsht" lint --only check.bool-statement $file
  assert linted.stderr.split("warn[check.bool-statement]").len() - 1 == 4, linted.stderr
  # A Bool name alone reads as a command named after it, so it stays an error.
  let bare = test.run_script(ctx, "let ok = true\nok\n")?
  assert bare.status == 2, bare.stderr
  assert "a Bool name alone is not a statement" in bare.stderr, bare.stderr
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

test test_a_top_level_const_may_hold_a_runtime_value { |ctx|
  let source = r"""const limit = 40
let base = ["a", "b"].len()
const total = limit + base
const shout = "go".upper()
proc show() -> Str { f"{total} {shout}" }
print (show())
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "42 GO\n", ran.stdout
  check_clean(ctx, "runtime_const", source)
  # Inside a function a `const` still needs a value known before running.
  let local = test.run_script(ctx, "proc f() { const shout = \"go\".upper() }\n")?
  assert local.status == 2, local.stderr
  assert "check.const" in local.stderr, local.stderr
  assert "bind this one with `let`" in local.stderr, local.stderr
  # It is immutable like `let`.
  let assigned = test.run_script(ctx, "const shout = \"go\".upper()\nshout = \"x\"\n")?
  assert assigned.status == 2, assigned.stderr
  assert "check.assign-let" in assigned.stderr, assigned.stderr
}

test test_a_function_may_take_a_standard_module_name { |ctx|
  let source = r"""proc process(n: Int) -> Int { n * 2 }
pure json(n: Int) -> Int { n + 1 }
let twice = process
let decoded = json.decode("[1, 2]")?.require(List[Int])?
print ${process(3)} ${json(1)} ${twice(4)} ${decoded.len()}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "6 2 8 2\n", ran.stdout
  check_clean(ctx, "module_named_function", source)
  # A type still may not take a standard module's name.
  let typed = test.run_script(ctx, "type json = Int\n")?
  assert typed.status == 2, typed.stderr
  assert "check.standard-module-shadow" in typed.stderr, typed.stderr
}

test test_print_shows_an_optional_like_an_f_string { |ctx|
  let source = r"""pure pick(b: Bool) -> Str? { if b { "v" } else { null } }
let present = pick(true)
print present
print $present
print f"{present}"
let absent = pick(false)
print absent
print "unreached"
"""
  let ran = test.run_script(ctx, source)?
  assert ran.stdout == "v\nv\nv\n", ran.stdout
  assert ran.status == 3, ran.stderr
  assert "display-conversion: cannot display Null" in ran.stderr, ran.stderr
  check_clean(ctx, "optional_print", source)
  # The f-string stops the same way on null.
  let formatted = test.run_script(ctx, "let absent: Str? = null\nprint f\"{absent}\"\n")?
  assert formatted.status == 3, formatted.stderr
  assert "display-conversion: cannot display Null" in formatted.stderr, formatted.stderr
  # An optional of a type print cannot show is still rejected.
  let rows = test.run_script(ctx, "let rows: List[Int]? = null\nprint rows\n")?
  assert rows.status == 2, rows.stderr
  assert "check.display-conversion" in rows.stderr, rows.stderr
}

test test_a_value_match_names_how_to_re_raise_unhandled_errors { |ctx|
  let header = r"""error FetchError = Busy | Gone(url: Str)
proc fetch(n: Int) -> Result[Str, FetchError] {
  if n == 1 { return Err(FetchError.Busy("busy")) }
  if n == 2 { return Err(FetchError.Gone(url: "u")) }
  Ok("body")
}
"""
  let partial = header + r"""let text = match fetch(1) {
  Ok(body) => body
  Err(FetchError.Busy {..}) => "busy"
}
print $text
"""
  let rejected = test.run_script(ctx, partial)?
  assert rejected.status == 2, rejected.stderr
  assert "check.match-value-exhaustive" in rejected.stderr, rejected.stderr
  assert "add `Err(other) => Err(other)?`" in rejected.stderr, rejected.stderr
  # The arm the note names re-raises the rest: a proc returns it, and the
  # script stops with it.
  let source = header + r"""proc label(n: Int) -> Result[Str, FetchError] {
  let text = match fetch(n) {
    Ok(body) => body
    Err(FetchError.Busy {..}) => "busy"
    Err(other) => Err(other)?
  }
  Ok(text)
}
print (label(0) ?? "x") (label(1) ?? "x") (label(2) ?? "re-raised")
for n in [1, 2] {
  let text = match fetch(n) {
    Ok(body) => body
    Err(FetchError.Busy {..}) => "busy"
    Err(other) => Err(other)?
  }
  print $text
}
"""
  let ran = test.run_script(ctx, source)?
  assert ran.stdout == "body busy re-raised\nbusy\n", ran.stdout
  assert ran.status == 3, ran.stderr
  assert "FetchError.Gone" in ran.stderr, ran.stderr
}

test test_run_of_a_function_call_says_to_drop_run { |ctx|
  let source = r"""type Order = {id: Int}
proc place(n: Int) -> Result[Order] { Ok({id: n}) }
proc go() -> Result[Unit] {
  let order = try run place(3)
  print ${order.id}
  Ok()
}
go()
"""
  let rejected = test.run_script(ctx, source)?
  assert rejected.status == 2, rejected.stderr
  assert "err[check.argv-conversion]: `run` starts an external program, and `place(3)` calls a function" in rejected.stderr, rejected.stderr
  assert "call the function without `run`: `try place(3)`" in rejected.stderr, rejected.stderr
  # Only that one report: the `try` and the later field read are not
  # checked against a `run` result.
  assert rejected.stderr.split("err[").len() == 2, rejected.stderr
  let fixed = test.expect(ctx, source.replace("try run place(3)", with: "try place(3)"), status: 0)?
  assert fixed.stdout == "3\n", fixed.stdout
}
