const INFERRED_STREAM_ERRORS = r"""error Narrow = Late
error OtherInput = Unreadable
proc other_failure() -> Result[Unit, OtherInput] {
  Err(OtherInput.Unreadable("original input failure"))
}
proc narrow_failure() -> Result[Unit, Narrow] {
  Err(Narrow.Late("accepted narrow failure"))
}
stream bad_input() [error] -> Stream[Int] {
  yield 1
  other_failure()?
}
stream narrow_input() [error] -> Stream[Int] {
  yield 1
  narrow_failure()?
}
stream steady_input() -> Stream[Int] { yield 1 }
proc count_head(source) -> Result[Int, Narrow] { Ok(source |> count()) }
proc count_zip(source) -> Result[Int, Narrow] { Ok([1] |> zip(source) |> count()) }
proc count_broad(source) -> Result[Int] { Ok(source |> count()) }
proc count_nested(source) -> Result[Result[Int, Narrow]] { Ok(count_head(source)) }
"""

test test_result_return_match_preserves_constructor_context { |ctx|
  let output = test.run_script(
    ctx,
    r"""
error DecodeError = Invalid(message: Str)
enum Json { JNum(Float) }
pure decode_num(tok: Str) -> Result[Json] {
  return match json.decode(tok)? {
    i is Int => Ok(JNum(i.float())),
    f is Float => Ok(JNum(f)),
    else => Err(DecodeError.Invalid(message: "invalid JSON number")),
  }
}
pure ordinary(value: Bool) -> Result[Int] {
  return match value { true => 7, false => 9 }
}
pure conditional(value: Bool) -> Result[Int] {
  return if value { Ok(11) } else { Err(DecodeError.Invalid(message: "conditional")) }
}
pure block_result() -> Result[Int] { return { Ok(13) } }
print ${decode_num("1")? is JNum(_)}
print ${decode_num("\"text\"") is Err(DecodeError.Invalid)}
print ${ordinary(true)?}
print ${conditional(true)?}
print ${conditional(false) is Err(DecodeError.Invalid)}
print ${block_result()?}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """true
true
7
11
true
13
"""
}

test test_result_unit_nested_match_tail_keeps_error_data { |ctx|
  let output = test.run_script(
    ctx,
    r"""
error E = Failed(message: Str)
let original: Result[Unit, E] = Err(E.Failed(message: "inner"))
let translated: Result[Unit, E] = match original {
  Err(outer) => {
    match original {
      Err(failure) => Err(failure),
      else => Ok(),
    }
  },
  else => Ok(),
}
print ${translated is Err(E.Failed)}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """true
"""
}

error Pull = Late

pure late_item() -> Result[Int, Pull] {
  Err(.Late("late item"))
}

stream late_items() [error] -> Stream[Int] {
  yield 1
  yield late_item()?
}

proc collected_items() [error] -> Result[Int, Error] {
  let items = late_items() |> collect()
  Ok(items.len())
}

proc looped_items() [error] -> Result[Int, Error] {
  var total = 0
  for item in late_items() {
    total += item
  }
  Ok(total)
}

proc comprehended_items() [error] -> Result[Int, Error] {
  let items = [item * 2 for item in late_items()]
  Ok(items.len())
}

proc counted_lines(location: Path) [fs, error] -> Result[Int, Error] {
  var count = 0
  for _ in location.lines()? {
    count += 1
  }
  Ok(count)
}

proc matched_lines(location: Path) [fs, error] -> Result[Int, Error] {
  var count = 0
  for line in location.lines()? {
    if let [_, _] = rx"^(a\w+)$".captures(line) {
      count += 1
    }
  }
  Ok(count)
}

proc streamed_rows() [process, error] -> Result[Int, Error] {
  let rows = run.stream --text sh -c "echo row; exit 4" |> collect()
  Ok(rows.len())
}

test test_stream_pull_failures_return_err_from_the_pulling_result_function { |ctx|
  assert collected_items() is Err(Pull.Late)
  assert looped_items() is Err(Pull.Late)
  assert comprehended_items() is Err(Pull.Late)
  assert streamed_rows() is Err(ProcessError.NonzeroExit {..})
  let text = test.temp_file(ctx, name: "lines.txt", contents: b"alpha\nbeta\nalso\n")?
  assert counted_lines(text)? == 3
  assert matched_lines(text)? == 2
  let invalid = test.temp_file(ctx, name: "invalid.txt", contents: b"alpha\n\xff\xfe\nalso\n")?
  assert counted_lines(invalid) is Err(_)
  assert matched_lines(invalid) is Err(_)
}

test test_stream_pull_failures_without_a_result_boundary_stay_fatal { |ctx|
  let prelude = r"""error Pull = Late

stream late_items() [error] -> Stream[Int] {
  yield 1
  yield Err(Pull.Late("late item"))?
}
"""
  for source in [
    r"""let items = late_items() |> collect()
print items.len()
""",
    r"""for item in late_items() {
  print $item
}
""",
    r"""proc total() -> Int {
  late_items() |> sum()
}

proc totalled() -> Result[Int, Error] {
  Ok(total())
}

print ${totalled() is Err(_)}
""",
  ] {
    test.expect(
      ctx,
      prelude + source,
      status: 3,
      stderr: ["err[runtime.error]: late item", "err: Pull.Late: late item"],
    )?
  }
}

# Xsh.Proofs.Core.ResultControl.question_binding_error_skips_remaining_statements:
# a failed binding skips the procedure suffix and returns the same error.
test test_question_in_binding_skips_procedure_suffix { |ctx|
  let output = test.expect(
    ctx,
    r"""pure refused() -> Result[Int] {
  assert false, "input error"
  Ok(0)
}
proc propagate(input: Result[Int]) [io, error] -> Result[Int] {
  let value = input?
  print "suffix"
  Ok(value + 1)
}
let failed = propagate(refused())
match failed {
  Err(AssertionError.Failed {message}) => assert "input error" in message
  else => assert false
}
print "captured"
assert propagate(Ok(6)) == Ok(7)
print "done"
""",
    status: 0,
  )?
  assert output.stdout == "captured\nsuffix\ndone\n", output.stdout
}

# Xsh.Proofs.Core.ResultControl.raised_defer_preserves_primary_failure:
# the question-mark failure ends the cleanup body, not the pending cleanup.
test test_failed_question_in_defer_preserves_primary_error { |ctx|
  let before = r"""
pure refused() -> Result[Int] {
  assert false, "cleanup payload"
  Ok(0)
}
let captured: Result[Unit] = try {
  errdefer { print "errdefer" }
  defer {
    print "entered"
    let value = refused()?
    print "unreachable"
    let _ = value
  }
"""
  let after = r"""
}
match captured {
  Err(AssertionError.Failed {message}) => print $message
  else => assert false
}
"""
  let success = test.expect(ctx, before + "\nassert true\n" + after, status: 0)?
  assert success.stdout == "entered\nerrdefer\nassertion failed: false: cleanup payload\n"
  assert success.stderr == ""

  let failure = test.expect(ctx, before + "\nassert false, \"body payload\"\n" + after, status: 0)?
  assert failure.stdout == "entered\nerrdefer\nassertion failed: false: body payload\n"
  assert "cleanup error [AssertionError.Failed]" in failure.stderr, failure.stderr
  assert "cleanup payload" in failure.stderr, failure.stderr
}

# Xsh.Proofs.Core.ResultControl.fallback_handler_return_unwinds:
# handler-local cleanup runs before the enclosing function returns.
test test_fallback_handler_return_unwinds_both_scopes { |ctx|
  let output = test.expect(
    ctx,
    r"""
pure refused() -> Result[Int] {
  assert false, "original"
  Ok(0)
}
proc choose(input: Result[Int]) [io, error] -> Result[Int] {
  defer { print "proc defer" }
  let selected = input ?? {|problem|
    defer { print "handler defer" }
    assert "original" in problem.message
    print "handler"
    return 9
  }
  print "suffix"
  Ok(selected + 1)
}
assert choose(refused()) == Ok(9)
print "between"
assert choose(Ok(6)) == Ok(7)
""",
    status: 0,
  )?
  assert output.stdout == "handler\nhandler defer\nproc defer\nbetween\nsuffix\nproc defer\n", output.stdout
  assert output.stderr == ""
}

test test_inferred_stream_failure_respects_the_actual_result_error { |ctx|
  let prelude = INFERRED_STREAM_ERRORS
  for body in [
    "let result = count_head(bad_input())\n",
    "let result = count_zip(bad_input())\n",
    "let wrapped: Result[Stream[Int]] = Ok(bad_input())\nlet result = count_head(wrapped)\n",
    "let wrapped: Result[List[Int]] = Ok([1, 2])\nlet result = count_head(wrapped)\n",
    "let result = count_head(steady_input())\n",
    "let result = count_head(narrow_input())\n",
    "let result = count_nested(narrow_input())\n",
  ] {
    let output = test.expect(ctx, prelude + body, status: 2, stderr: ["check.type-mismatch", "fails only with Narrow"])?
    assert output.stdout == ""
  }

  let accepted = test.expect(ctx, prelude + r"""
let wrapped: Result[List[Int], Narrow] = Ok([1, 2])
assert count_head(wrapped)? == 2
assert count_zip(wrapped)? == 1
assert count_nested(wrapped) == Ok(Ok(2))
assert count_broad(bad_input()) is Err(OtherInput.Unreadable)
assert count_broad(steady_input()) == Ok(1)
print "accepted"
""", status: 0, stdout: ["accepted\n"])?
  assert accepted.stderr == "", accepted.stderr
}

test test_generic_callback_relay_keeps_the_declared_error_domain { |ctx|
  let prelude = INFERRED_STREAM_ERRORS + r"""
proc plain_bad() [error] -> Int { bad_input() |> count() }
proc plain_narrow() [error] -> Int { narrow_input() |> count() }
proc report_bad() -> Result[Int, Narrow] { Ok(plain_bad()) }
proc count_plain(source) [error] -> Int { source |> count() }
proc report_pipeline() -> Result[Int, Narrow] { Ok(count_plain(bad_input())) }
proc report_narrow() -> Result[Int, Narrow] { Ok(plain_narrow()) }
proc report_broad() -> Result[Int] { Ok(plain_bad()) }
proc report_success() -> Result[Int, Narrow] { Ok(11) }
proc relay(callback) { callback() }
"""
  let direct = test.expect(ctx, prelude + "let result = report_bad()\n", status: 3, stderr: ["original input failure"])?
  assert direct.stdout == ""
  for callback in ["report_bad", "report_pipeline"] {
    let output = test.expect(ctx, prelude + r"""
let result = relay(CALLBACK)
match result {
  Ok(count) => print $count
  Err(Narrow.Late) => print "wrong error family"
}
""".replace("CALLBACK", with: callback), status: 3, stderr: ["original input failure"])?
    assert output.stdout == ""
    assert "match did not match any arm" not in output.stderr, output.stderr
  }

  let accepted = test.expect(ctx, prelude + r"""
assert relay(report_narrow) is Err(Narrow.Late)
assert relay(report_broad) is Err(OtherInput.Unreadable)
assert relay(report_success)? == 11
print "accepted"
""", status: 0, stdout: ["accepted\n"])?
  assert accepted.stderr == "", accepted.stderr
}

test test_try_captures_inferred_pipeline_head_pulls { |ctx|
  let prelude = INFERRED_STREAM_ERRORS + r"""
proc captured(source) -> Result[Int, Error] {
  try { source |> count() }
}
proc not_pulled(source) -> Result[Int, Error] {
  try { source |> take(0) |> count() }
}
"""
  let accepted = test.expect(ctx, prelude + r"""
assert captured([1, 2]) == Ok(2)
let wrapped: Result[List[Int]] = Ok([1, 2])
assert captured(wrapped) == Ok(2)
assert captured(steady_input()) == Ok(1)
let failed = captured(bad_input())
assert failed is Err(OtherInput.Unreadable)
match failed {
  Err(e) => print f"{e.message}"
  Ok(_) => assert false, "expected the original stream failure"
}
assert not_pulled(bad_input()) == Ok(0)
""", status: 0, stdout: ["original input failure\n"])?
  assert accepted.stderr == "", accepted.stderr

  let rejected = test.expect(ctx, prelude + r"""
let refused: Result[List[Int], OtherInput] = Err(OtherInput.Unreadable("input refused"))
match not_pulled(refused) {
  Err(e) => print f"{e.message}"
  Ok(_) => assert false, "expected the source error"
}
""", status: 0, stdout: ["input refused\n"])?
  assert rejected.stderr == "", rejected.stderr

  let invalid = test.expect(ctx, prelude + "let result = captured(42)\n", status: 2, stderr: ["check.type-mismatch", "found Int"])?
  assert "compact.indexed-build" not in invalid.stderr, invalid.stderr
}

test test_inferred_zero_take_keeps_the_error_bound_of_its_capture { |ctx|
  let prelude = INFERRED_STREAM_ERRORS + r"""
proc no_pull(source) -> Result[Int, Narrow] {
  try { source |> take(0) |> count() }
}
proc no_pull_named(source) -> Result[Int, Narrow] {
  try { source |> take(count: 0) |> count() }
}
"""
  let accepted = test.expect(ctx, prelude + r"""
assert no_pull([1, 2]) == Ok(0)
let wrapped: Result[List[Int], Narrow] = Ok([1, 2])
assert no_pull(wrapped) == Ok(0)
assert no_pull_named([1]) == Ok(0)
let late: Result[List[Int], Narrow] = Err(Narrow.Late("late"))
assert no_pull_named(late) is Err(Narrow.Late)
print "accepted"
""", status: 0)?
  assert accepted.stdout == "accepted\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr

  for case in [
    {argument: "refused", found: "found OtherInput"},
    {argument: "bad_input()", found: "found Error"},
    {argument: "steady_input()", found: "found Error"},
  ] {
    let refused = test.expect(ctx, prelude + r"""
let refused: Result[List[Int], OtherInput] = Err(OtherInput.Unreadable("input refused"))
let _ = no_pull(ARGUMENT)
""".replace("ARGUMENT", with: case.argument), status: 2, stderr: ["check.type-mismatch", "fails only with Narrow", case.found])?
    assert "compact.indexed-build" not in refused.stderr, refused.stderr
  }
}

const ERR_SOURCES = INFERRED_STREAM_ERRORS + r"""
let late: Result[List[Int], Narrow] = Err(Narrow.Late("late"))
"""

test test_an_err_pipeline_source_is_captured_with_its_error_type { |ctx|
  for body in [
    "late |> count()",
    "late |> take(0) |> count()",
    "late |> map { |x| x } |> count()",
    "[1] |> zip(late) |> count()",
    "other_failure()?; late |> count()",
  ] {
    let failure = if body.starts_with("other") { "original input failure" } else { "late" }
    for form in ["try", "retry [1ms]"] {
      let output = test.expect(ctx, ERR_SOURCES + r"""
let result = FORM { BODY }
match result {
  Err(e) => print f"{e.message}"
  Ok(_) => assert false, "expected the source error"
}
""".replace("FORM", with: form).replace("BODY", with: body), status: 0)?
      assert output.stdout == failure + "\n", f"{form} {body}: {output.stdout}"
      assert output.stderr == "", output.stderr
    }
  }
  let typed = test.expect(ctx, ERR_SOURCES + r"""
proc known(source: Result[List[Int], Narrow]) -> Result[Int, Narrow] { Ok(source |> count()) }
pure known_pure(source: Result[List[Int], Narrow]) -> Result[Int, Narrow] { Ok(source |> count()) }
proc nested(source: Result[List[Int], Narrow]) -> Result[Int, Narrow] {
  let total = try { source |> count() }?
  Ok(total)
}
assert known(late) is Err(Narrow.Late)
assert known_pure(late) is Err(Narrow.Late)
assert nested(late) is Err(Narrow.Late)
assert (try { late |> count() } ?? 9) == 9
print "typed"
""", status: 0)?
  assert typed.stdout == "typed\n", typed.stdout
  assert typed.stderr == "", typed.stderr

  let plain = test.expect(ctx, ERR_SOURCES + r"""
proc total(source: Result[List[Int], Narrow]) -> Int { source |> count() }
let _ = total(late)
""", status: 3, stderr: ["Narrow.Late", "late"])?
  assert plain.stdout == "", plain.stdout
}

test test_a_captured_pipeline_takes_any_source_of_an_inferred_parameter { |ctx|
  let output = test.expect(ctx, INFERRED_STREAM_ERRORS + r"""
let late: Result[List[Int], Narrow] = Err(Narrow.Late("late"))
proc shown(result: Result[Int]) {
  match result {
    Ok(total) => print $total
    Err(e) => print $e.message
  }
}
proc whole(x) { let r = try { [x] |> count() }; r }
proc field(x) { let r = try { x.items |> count() }; r }
proc listed(x) { let r = try { [y for y in x] |> count() }; r }
proc looped(x) -> Result[Int, Narrow] { try { for y in x { let _ = y }; 1 } }
shown(whole(1))
shown(field({items: [1, 2]}))
shown(field({items: late}))
shown(field({items: bad_input()}))
shown(listed([1, 2, 3]))
shown(listed(late))
assert looped([1]) == Ok(1)
assert looped(late) is Err(Narrow.Late)
""", status: 0)?
  assert output.stdout == "1\n2\nlate\noriginal input failure\n3\nlate\n", output.stdout
  assert output.stderr == "", output.stderr
}

test test_a_declared_capture_error_bounds_every_pipeline_source { |ctx|
  for case in [
    {body: "source |> count()", found: "found Narrow"},
    {body: "bad_input() |> count()", found: "found Error"},
    {body: "[1] |> zip(source) |> count()", found: "found Narrow"},
    {body: "[1] |> zip(bad_input()) |> count()", found: "found Error"},
  ] {
    let refused = test.expect(ctx, INFERRED_STREAM_ERRORS + r"""
proc total(source: Result[List[Int], Narrow]) -> Result[Int, OtherInput] { try { BODY } }
""".replace("BODY", with: case.body), status: 2, stderr: ["check.type-mismatch", "expected OtherInput", case.found])?
    assert "compact.indexed-build" not in refused.stderr, refused.stderr
  }
  let accepted = test.expect(ctx, INFERRED_STREAM_ERRORS + r"""
proc unpulled() -> Result[Int, Narrow] { try { bad_input() |> take(0) |> count() } }
proc inferred(source) -> Result[Int, Narrow] { try { source |> count() } }
let joined = try { narrow_failure()?; bad_input() |> count() }
assert unpulled() == Ok(0)
assert inferred([1, 2]) == Ok(2)
assert joined is Err(Narrow.Late)
print "accepted"
""", status: 0)?
  assert accepted.stdout == "accepted\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr
}

test test_inferred_take_checks_and_evaluates_nonliteral_counts { |ctx|
  let accepted = test.expect(ctx, INFERRED_STREAM_ERRORS + r"""
proc limit(value: Int) [io] -> Int {
  print "count evaluated"
  value
}
proc take_two(source) -> Result[Int, Error] {
  try { source |> take(2) |> count() }
}
proc dynamic_take(source, value: Int) [io] -> Result[Int, Error] {
  try { source |> take(limit(value)) |> count() }
}
assert take_two([1, 2, 3]) == Ok(2)
assert take_two(bad_input()) is Err(OtherInput.Unreadable)
assert dynamic_take(bad_input(), 0) == Ok(0)
assert dynamic_take(bad_input(), 2) is Err(OtherInput.Unreadable)
""", status: 0)?
  assert accepted.stdout == "count evaluated\ncount evaluated\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr

  let refused = test.expect(ctx, r"""
proc invalid_take(source) -> Result[Int, Error] {
  try { source |> take("zero") |> count() }
}
let _ = invalid_take([1])
""", status: 2, stderr: ["check.type-mismatch", "expected Int, found Str"])?
  assert "compact.indexed-build" not in refused.stderr, refused.stderr
}

test test_try_captures_only_latent_errors_admitted_by_an_inferred_head { |ctx|
  let narrow = r"""
error Narrow = Late
proc bounded(source) -> Result[Int, Narrow] {
  for item in source { let _ = item }
  try { source |> count() }
}
"""
  let accepted = test.expect(ctx, narrow + r"""
assert bounded([1, 2]) == Ok(2)
let wrapped: Result[List[Int], Narrow] = Ok([1, 2])
assert bounded(wrapped) == Ok(2)
print "accepted"
""", status: 0)?
  assert accepted.stdout == "accepted\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr

  let refused = test.expect(ctx, narrow + r"""
stream steady_input() -> Stream[Int] { yield 1 }
let result = bounded(steady_input())
""", status: 2, stderr: ["check.type-mismatch", "expected Narrow, found Error"])?
  assert "compact.indexed-build" not in refused.stderr, refused.stderr

  let broad = test.expect(ctx, INFERRED_STREAM_ERRORS + r"""
proc bounded(source, before: Bool) -> Result[Int, Error] {
  if before { for item in source { let _ = item } }
  try { source |> count() }
}
assert bounded([1, 2], true) == Ok(2)
let failed = bounded(bad_input(), false)
assert failed is Err(OtherInput.Unreadable)
match failed {
  Err(e) => print f"{e.message}"
  Ok(_) => assert false, "expected the original stream failure"
}
""", status: 0)?
  assert broad.stdout == "original input failure\n", broad.stdout
  assert broad.stderr == "", broad.stderr
}

test test_optional_result_constructor_retains_checked_any_list_context { |ctx|
  let if_form = r"""
proc note(value: Int) [io] -> Int { print "seen"; value }
proc optional_list(flag: Bool) [io] -> Result[List[Any]]? {
  if flag { Ok([note(7)]) } else { null }
}
"""
  let match_form = r"""
proc optional_list(flag: Bool) -> Result[List[Any]]? {
  match flag { true => Ok([11]), false => null }
}
"""
  let return_form = r"""
proc optional_list(flag: Bool) -> Result[List[Any]]? {
  if flag { return Ok([13]) }
  return null
}
"""
  let exercise = r"""
let value = optional_list(true)
let result: Result[List[Any]] = value ?? Ok([])
print ${result?.len()}
let missing = optional_list(false)
print ${missing == null}
"""
  for fixture in [
    {definition: if_form, stdout: "seen\n1\ntrue\n"},
    {definition: match_form, stdout: "1\ntrue\n"},
    {definition: return_form, stdout: "1\ntrue\n"},
  ] {
    let accepted = test.expect(ctx, fixture.definition + exercise, status: 0)?
    assert accepted.stdout == fixture.stdout, accepted.stdout
    assert accepted.stderr == "", accepted.stderr
  }
}

test test_optional_result_constructor_preserves_other_payload_contracts { |ctx|
  let typed = test.expect(
    ctx,
    r"""
proc typed(flag: Bool) -> Result[List[Int]]? {
  if flag { Ok([7]) } else { null }
}
print ${typed(false) == null}
""",
    status: 0,
    stdout: ["true\n"],
  )?
  assert typed.stderr == "", typed.stderr

  let pretyped = test.expect(
    ctx,
    r"""
proc pretyped(flag: Bool) -> Result[List[Any]]? {
  if flag { let items: List[Any] = [8]; Ok(items) } else { null }
}
let value = pretyped(true)
let result: Result[List[Any]] = value ?? Ok([])
print ${result?.len()}
print ${pretyped(false) == null}
""",
    status: 0,
    stdout: ["1\ntrue\n"],
  )?
  assert pretyped.stderr == "", pretyped.stderr

  let required = test.expect(
    ctx,
    r"""
proc required() -> Result[List[Any]] { Ok([9]) }
print ${required()?.len()}
""",
    status: 0,
    stdout: ["1\n"],
  )?
  assert required.stderr == "", required.stderr

  let scalar = test.expect(
    ctx,
    r"""
proc scalar(flag: Bool) -> Result[Any]? {
  if flag { Ok(11) } else { null }
}
print ${scalar(false) == null}
""",
    status: 0,
    stdout: ["true\n"],
  )?
  assert scalar.stderr == "", scalar.stderr

  let refused = test.expect(
    ctx,
    r"""
proc wrong() -> Result[List[Any]] { Ok("wrong") }
let _ = wrong()
""",
    status: 2,
    stderr: ["check.type-mismatch"],
  )?
  assert "compact.indexed-build" not in refused.stderr, refused.stderr
}

const PULLS = INFERRED_STREAM_ERRORS + r"""
proc held() -> Result[Stream[Int], Narrow] { Ok(bad_input()) }
proc held_steady() -> Result[Stream[Int], Narrow] { Ok(steady_input()) }
proc relayed(value: Int) [error] -> Stream[Int] { bad_input() }
stream bad_chunks() [error] -> Stream[Bytes] {
  yield b"abc"
  other_failure()?
}
"""

test test_every_pull_is_held_to_the_declared_capture_error { |ctx|
  for case in [
    {pull: "bad_input().collect()", ok: "List[Int]", err: "Narrow"},
    {pull: "bad_input().collect().len()", ok: "Int", err: "Narrow"},
    {pull: "held()?.collect()", ok: "List[Int]", err: "Narrow"},
    {pull: "[1] |> flat-map { |value| bad_input() } |> collect()", ok: "List[Int]", err: "Narrow"},
    {pull: "[1] |> flat-map(relayed) |> collect()", ok: "List[Int]", err: "Narrow"},
    {pull: "archive.list(bad_chunks(), .Tar)?; 1", ok: "Int", err: "ArchiveError"},
    {pull: "archive.list(if [1].is_empty() { b\"\" } else { bad_chunks() }, .Tar)?; 1", ok: "Int", err: "ArchiveError"},
    {pull: "range(3).collect().len()", ok: "Int", err: "Narrow"},
    {pull: "([1] |> repeat(2) |> collect()).len()", ok: "Int", err: "Narrow"},
    {pull: "([\"x\"] |> range(0, 3) |> collect()).len()", ok: "Int", err: "Narrow"},
  ] {
    let refused = test.expect(
      ctx,
      PULLS + f"proc pulled() -> Result[{case.ok}, {case.err}] {{ try {{ {case.pull} }} }}\n",
      status: 2,
      stderr: ["check.type-mismatch", f"expected {case.err}, found Error"],
    )?
    assert "compact.indexed-build" not in refused.stderr, refused.stderr
  }

  let accepted = test.expect(ctx, PULLS + r"""
proc collected() -> Result[List[Int]] { try { bad_input().collect() } }
proc chained() -> Result[List[Int]] { try { held()?.collect() } }
proc flattened() -> Result[List[Int]] { try { [1] |> flat-map { |value| bad_input() } |> collect() } }
proc listed() -> Result[Int] { try { archive.list(bad_chunks(), .Tar)?.collect().len() } }
proc listed_either() -> Result[Int] { try { archive.list(if [1].is_empty() { b"" } else { bad_chunks() }, .Tar)?.collect().len() } }
proc steady() -> Result[List[Int], Narrow] { try { steady_input().collect() } }
proc steady_chained() -> Result[List[Int], Narrow] { try { held_steady()?.collect() } }
proc steady_flattened() -> Result[List[Int], Narrow] { try { [1, 2] |> flat-map { |value| steady_input() } |> collect() } }
proc inferred(source) {
  let outcome = try {
    let _ = source?
    bad_input().collect().len() + ([1] |> flat-map { |value| bad_input() } |> collect()).len()
  }
  outcome is Err(_)
}
stream steady_chunks() [] -> Stream[Bytes] { yield b"" }
proc inferred_either(source, empty: Bool) {
  let outcome = try {
    let _ = source?
    let _ = archive.list(if empty { b"" } else { steady_chunks() }, .Tar)?
    1
  }
  outcome is Err(_)
}
for outcome in [collected(), chained(), flattened()] { assert outcome is Err(OtherInput.Unreadable) }
assert listed() is Err(OtherInput.Unreadable)
assert listed_either() is Err(OtherInput.Unreadable)
assert steady() == Ok([1])
assert steady_flattened() == Ok([1, 1])
let opened: Result[Int] = Ok(1)
assert inferred(opened)?
assert inferred_either(opened, false)?
print "accepted"
""", status: 0, stdout: ["accepted\n"])?
  assert accepted.stderr == "", accepted.stderr
}

test test_collecting_a_propagated_stream_is_held_to_the_declared_error { |ctx|
  let refused = test.expect(
    ctx,
    PULLS + "proc pulled() -> Result[List[Int], Narrow] { Ok(held()?.collect()) }\n",
    status: 2,
    stderr: ["check.try-error", "cannot propagate Error from function returning Narrow"],
  )?
  assert refused.stdout == ""
}
