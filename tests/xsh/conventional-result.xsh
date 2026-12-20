# Conventional Result and Optional habits that XSH accepts, each with
# a defined meaning: a plain value is the success of its own Result.

test test_try_on_a_plain_value_is_the_value { |ctx|
  let output = test.expect(
    ctx,
    r"""pure doubled(value: Int) -> Int { value? * 2 }
proc parsed(text: Str) -> Int { text.parse_int()? }
let count = 5
print ${count?} ${"text"?} ${doubled(4)}
print ${parsed("7")?}
print ${parsed("seven")?}
print unreachable
""",
    status: 3,
    stderr: ["invalid integer `seven`"],
  )?
  assert output.stdout == "5 text 8\n7\n", output.stdout
}

test test_fallback_on_a_plain_value_is_the_value { |ctx|
  let output = test.expect(
    ctx,
    r"""proc parsed(text: Str) -> Int { text.parse_int()? }
let count = 5
print ${count ?? 0} ${"a" ?? "b"}
let handled = count ?? { |failure| 9 }
print ${handled}
print ${parsed("3") ?? 0}
print ${parsed("three") ?? 0}
print unreachable
""",
    status: 3,
    stderr: ["invalid integer `three`"],
  )?
  assert output.stdout == "5 a\n5\n3\n", output.stdout
  # The fallback is never evaluated, but it is still checked against the value.
  test.expect(ctx, r"""let count = 5
print ${count ?? "zero"}
""", status: 2, stderr: ["err[check."])?
}

test test_result_patterns_match_a_plain_value_as_ok { |ctx|
  let output = test.expect(
    ctx,
    r"""proc parsed(text: Str) -> Int { text.parse_int()? }
let count = 5
match count {
  Ok(value) => { print ok ${value} }
  Err(failure) => { print err ${failure.message} }
}
if let Ok(value) = count { print bound ${value} }
print ${count is Ok(_)} ${count is Err(_)}
let word = match "x" { Ok(text) => text + "!", Err(_) => "dead" }
print ${word}
match parsed("four") {
  Ok(value) => { print ok ${value} }
  Err(_) => { print caught }
}
print unreachable
""",
    status: 3,
    stderr: ["invalid integer `four`"],
  )?
  assert output.stdout == "ok 5\nbound 5\ntrue false\nx!\n", output.stdout
  # An Optional is not a plain value: `Ok` patterns on it stay rejected.
  test.expect(ctx, r"""let value: Int? = null
match value { Ok(x) => { print ${x} } }
""", status: 2, stderr: ["[check.pattern-type]"])?
}

test test_result_patterns_match_a_plain_stream_as_ok { |ctx|
  let output = test.expect(
    ctx,
    r"""stream counted() [] -> Stream[Int] {
  yield 1
  yield 2
}
proc opened() -> Result[Stream[Int]] { Ok(counted()) }
match opened()? {
  Ok(rows) => { print ok ${rows.collect().len()} }
  Err(_) => { print err }
}
let rows = counted()
if let Ok(items) = rows { print bound ${items.collect().len()} }
""",
    status: 0,
  )?
  assert output.stdout == "ok 2\nbound 2\n", output.stdout
}

test test_try_propagates_from_any_function { |ctx|
  let output = test.expect(
    ctx,
    r"""pure next(text: Str) -> Int { text.parse_int()? + 1 }
pure inferred(text: Str) { text.parse_int()? }
let listed = ["1", "2"] |> map { |text| text.parse_int()? }
let parallel = ["3", "4"] |> par-map(jobs: 2) { |text| text.parse_int()? }
print ${next("4")} ${inferred("6") + 1} ${listed == [1, 2]} ${parallel == [3, 4]}
let caught = try { next("x") }
print ${caught is Err(_)}
print ${next("y")}
print unreachable
""",
    status: 3,
    stderr: ["invalid integer `y`", "pure next"],
  )?
  assert output.stdout == "5 7 true true\ntrue\n", output.stdout
  let mapped = test.expect(ctx, r"""let listed = ["1", "z"] |> map { |text| text.parse_int()? }
print ${listed.len()}
""", status: 3, stderr: ["invalid integer `z`"])?
  assert mapped.stdout == "", mapped.stdout
  let parallel = test.expect(ctx, r"""let listed = ["1", "w"] |> par-map(jobs: 2) { |text| text.parse_int()? }
print ${listed.len()}
""", status: 3, stderr: ["invalid integer `w`"])?
  assert parallel.stdout == "", parallel.stdout
  # An effect clause that leaves out `error` still rejects it.
  test.expect(ctx, "proc bad() [process] -> Unit { run.status false ? }\n", status: 2, stderr: ["[check.effect-violation]"])?
}

test test_fields_and_methods_of_a_result_unwrap_it { |ctx|
  let output = test.expect(
    ctx,
    r"""type Rec = {name: Str}
pure get(ok: Bool) -> Result[Rec, Error] {
  if !ok { return Err(error.failure("no record")) }
  Ok({name: "a"})
}
pure shout(record: Result[Rec, Error]) -> Str { record.name.upper() }
let out = cd (p"/tmp") { run.capture --text echo hi }
print ${out.stdout.trim()}
let captured = try run.capture --text echo hey
print ${captured.status.exit_code()?} ${captured.stdout.trim()}
let nested = cd (p"/tmp") {
  env ({A: "1"}) {
    run.capture --text echo nested
  }
}?
print ${nested.stdout.trim()}
let record = get(true)
print ${record.name} ${get(true).name.upper()} ${shout(get(true))}
let caught = try { get(false).name }
print ${caught is Err(_)}
let missing = get(false)
print ${missing.name}
print unreachable
""",
    status: 3,
    stderr: ["no record"],
  )?
  assert output.stdout == "hi\n0 hey\nnested\na A A\ntrue\n", output.stdout
  let scoped = test.expect(
    ctx,
    r"""let out = cd (p"/nonexistent-conventional-result") { run.capture --text echo hi }
print ${out.stdout}
""",
    status: 3,
    stderr: ["No such file or directory"],
  )?
  assert scoped.stdout == "", scoped.stdout
  # One layer is unwrapped: a Result held in a Result still needs its own `?`.
  test.expect(
    ctx,
    r"""let out = cd (p"/tmp") {
  env ({A: "1"}) {
    run.capture --text echo hi
  }
}
print ${out.stdout}
""",
    status: 2,
    stderr: ["[check.field-access]"],
  )?
}

test test_null_safe_field_on_a_plain_value_is_a_field_read { |ctx|
  let output = test.expect(
    ctx,
    r"""type Rec = {name: Str}
proc get(ok: Bool) -> Rec {
  if !ok { error.fail("no rec")? }
  {name: "b"}
}
let record: Rec = {name: "a"}
print ${record?.name}
let absent: Rec? = null
print ${absent?.name ?? "none"}
print ${get(true)?.name}
print ${get(false)?.name}
print unreachable
""",
    status: 3,
    stderr: ["no rec"],
  )?
  assert output.stdout == "a\nnone\nb\n", output.stdout
  # A genuinely nullable value still needs `?.`.
  test.expect(ctx, r"""type Rec = {name: Str}
let absent: Rec? = null
print ${absent.name}
""", status: 2, stderr: ["err[check."])?
}

# A `?` the checker reads as a plain value's is dropped, and only that one:
# a `?` that shares its operand's span (a pipeline stage, a `try` block's
# tail) still propagates when its operand is a Result.
test test_a_plain_question_mark_is_dropped_where_the_checker_decided_it { |ctx|
  let output = test.expect(
    ctx,
    r"""let xs = [1, 2]
let first = xs |> get(0)?
let n = try { "abc".byte_len()? }
print ${first} ${n ?? 0} ${n is Ok(3)}
let missing = xs |> get(5)?
print unreachable
""",
    status: 3,
  )?
  assert output.stdout == "1 3 true\n", output.stdout
}

test test_named_arguments_of_a_method_on_a_result_unwrap_it { |ctx|
  let output = test.expect(
    ctx,
    r"""pure text(ok: Bool) -> Result[Str] {
  if !ok { return Err(error.failure("no text")) }
  Ok("a b c")
}
proc limit() -> Int { print evaluated; 1 }
let value = text(true)
print ${value.split(" ", maxsplit: limit()).len()}
# `context` is the Result`s own method, so it keeps the Result.
print ${value.context("kind", message: "note")?.byte_len()}
let caught = try { text(false).split(" ", maxsplit: limit()) }
print ${caught is Err(_)}
print ${text(false).split(" ", maxsplit: limit()).len()}
print unreachable
""",
    status: 3,
    stderr: ["no text"],
  )?
  assert output.stdout == "evaluated\n2\n5\ntrue\n", output.stdout
}
