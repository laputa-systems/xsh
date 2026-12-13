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

test test_angle_brackets_write_type_arguments { |ctx|
  let source = r"""type Pair<A, B> = {first: A, second: B}
type Row = {a: Int}
let xs: List<Int> = [1, 2]
let m: Map<List<Int>> = {"a": [1]}
let keyed: Map<Str, Int> = {"z": 5}
let deep: List<List<List<Int>>> = [[[3]]]
let deeper: List<List<List<List<Int>>>> = [[[[4]]]]
let p: Pair<Int, List<Str>> = {first: 1, second: ["x"]}
let same: Pair[Int, List[Str]] = p
proc wrap(r: Result<Int>) -> Result<List<Int>> { Ok([r?]) }
let none: List<Int>? = null
let n = "3"
let below = n as Int < 4
let any: Any = [1]
let rows = json.decode("[{\"a\": 7}]")?.require(List<Row>)?
print ${xs.len()} ${m["a"][0]} ${keyed["z"]} ${deep[0][0][0]} ${deeper[0][0][0][0]} ${same.second[0]}
print ${wrap(Ok(2))?[0]} ${none == null} ${below} ${any is List<Int>} ${rows[0].a}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "2 1 5 3 4 x\n2 true true true 7\n", ran.stdout
  check_clean(ctx, "angle_type_arguments", source)
  # A `]` closing `<` names the close to write (`>` closing `[` is accepted:
  # conventional-r2.xsh).
  let mixed = test.run_script(ctx, "let xs: List<Int] = [1]\n")?
  assert ! mixed.success, mixed.stderr
  assert "list type arguments opened with `<` close with `>`, not `]`" in mixed.stderr, mixed.stderr
}

test test_try_before_an_expression_yields_its_result { |ctx|
  let source = r"""proc half(n: Int) -> Result[Int] {
  fail "odd" unless n % 2 == 0
  Ok(n / 2)
}
let odd = try half(3)
match odd {
  Ok(v) => print $v
  Err(e) => print ${e.message}
}
let even = try half(8)
print ${even ?? 0}
# A `?` inside the expression is captured too.
let nested = try half(half(3)? * 2) ?? 9
print $nested
let parsed = try "12".parse_int()
let converted = try "8" as Int
let failed = try "x" as Int
print ${parsed ?? 0} ${converted ?? 0} ${failed is Err(_)}
let listing = try cd (p"/") { run.capture --text ls }
print ${listing is Ok(_)}
let link = try p"/nonexistent-xsh-path".readlink()
print ${link is Err(_)}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "odd\n4\n9\n12 8 true\ntrue\ntrue\n", ran.stdout
  check_clean(ctx, "try_expression", source)
}

# `try E` is `try { E? }`, and `?` on a plain value is that value, so
# `try` before an expression that is not a `Result` is `Ok` of it.
test test_try_before_a_plain_value_is_ok_of_it { |ctx|
  let source = r"""proc one() -> Result[Int] { Ok(1) }
let n = try "abc".byte_len()
print ${n ?? 0} ${n is Ok(3)}
let unwrapped = try one()?
print ${unwrapped ?? 0}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "3 true\n1\n", ran.stdout
  check_clean(ctx, "try_plain_value", source)
}

test test_double_slash_starts_a_line_comment_after_a_blank { |ctx|
  let source = r"""// a line comment
let half = 6 / 2 // a trailing comment
let url = "https://example.com/a//b"
let share = p"//srv/share"
print $half $url ${share.display()}
run echo https://example.com/c
let items = [
  1, // first
  2,
]
print ${items.len()}
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "3 https://example.com/a//b //srv/share\nhttps://example.com/c\n2\n", ran.stdout
  check_clean(ctx, "line_comments", source)
  # The formatter writes a `//` comment as a `#` comment.
  let file = test.temp_file(ctx, name: "line_comments_fmt.xsh", contents: bytes.from_text("// note\nlet x = 1 // one\n"))?
  run "xsht" fmt $file
  let formatted = file.read_text()?
  assert formatted == "# note\nlet x = 1 # one\n", formatted
}

test test_contextual_keywords_name_bindings_where_no_form_follows { |ctx|
  let source = r"""type Run = {run_id: Int, state: Str}
let run: Run = {run_id: 7, state: "ok"}
print ${run.run_id} ${run.state}
let same = run == run
let items = [run, run]
pure twice(match: Int) -> Int { match * 2 }
let loop = 3
let retry = twice(loop)
let spawn = [loop, retry]
let stream = spawn |> map { . + 1 }
let type = "t"
print ${same} ${items.len()} ${retry} ${spawn.len()} ${stream[0]} $type
let res: Result[Run] = Ok(run)
match res {
  Ok(run) => print ${run.run_id}
  Err(e) => print no
}
for run in items { print ${run.state} }
let marked = ["a"] |> map { |type| type + "!" }
print ${marked[0]}
let kind = match twice(retry) {
  12 => "twelve"
  else => "other"
}
let out = run.text echo $kind
print $out
var match = 1
match += 4
match = match * 2
print $match
"""
  let ran = test.expect(ctx, source, status: 0)?
  assert ran.stdout == "7 ok\ntrue 2 6 2 4 t\n7\nok\nok\na!\ntwelve\n\n10\n", ran.stdout
  check_clean(ctx, "contextual_names", source)
}
