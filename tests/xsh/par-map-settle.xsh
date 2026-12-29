# `par-map(settle: true)` contains a failed item: the item yields its `Err`,
# and the other items and the later ones run.

error ItemError = Rejected : InvalidData

proc outcome(result: Result[Int]) -> Str {
  match result {
    Ok(value) => f"ok {value}"
    Err(failure) => failure.message
  }
}

proc reject_two(n: Int) [error] -> Result[Int] {
  return Err(ItemError.Rejected("two is rejected")) when n == 2
  Ok(n)
}

pure endless(n: Int) -> Int { endless(n + 1) + 1 }

pure faulty(n: Int) -> Int {
  let cells = [10, 20]
  let largest = 9223372036854775807
  match n {
    1 => cells[n + 5]
    2 => 10 / (n - 2)
    3 => largest + n
    4 => endless(n)
    else => n
  }
}

test test_par_map_settle_contains_each_runtime_failure {
  for jobs in [1, 2, 8] {
    let settled = [1, 2, 3, 4, 5, 6] |> par-map(jobs:, settle: true) { |n| faulty(n) }
    let outcomes = [outcome(result) for result in settled]
    assert outcomes[0] == "list index"
    assert outcomes[1] == "division by zero"
    assert outcomes[2] == "integer overflow"
    assert "calls are open" in outcomes[3], outcomes[3]
    assert outcomes[4..] == ["ok 5", "ok 6"]
  }
}

test test_par_map_settle_keeps_the_code_and_message_of_a_failure { |ctx|
  let failed = test.run_script(
    ctx,
    """
let settled = [0] |> par-map(settle: true) { |n| [1][n + 4] }
print "the stage ended"
let _ = settled[0]?
""",
  )?
  assert failed.stdout == "the stage ended\n", failed.stderr
  assert "index-out-of-range: list index" in failed.stderr, failed.stderr
}

proc settle_failures(root: Path) [fs, process, error] -> Result[List[Result[Int]]] {
  let settled = [1, 2, 3, 4, 5, 6] |> par-map(jobs: 2, settle: true) { |n|
    defer fp"{root}/cleanup-{n}".write("x")
    errdefer fp"{root}/failed-{n}".write("x")
    match n {
      1 => fail "item failed"
      2 => let _ = reject_two(n)?
      3 => run "false"
      4 => assert n == 5
      5 => return Err(ItemError.Rejected("returned"))
      else => {}
    }

    n
  }
  Ok(settled)
}

test test_par_map_settle_contains_every_checked_failure { |ctx|
  let root = test.temp_dir(ctx, name: "settle-checked")?
  let settled = settle_failures(root)?
  assert settled.len() == 6
  assert outcome(settled[0]) == "item failed"
  match settled[1] {
    Ok(_) => assert false
    Err(failure) => {
      assert failure is ItemError.Rejected
      assert failure.message == "two is rejected"
    }
  }

  match settled[2] {
    Ok(_) => assert false
    Err(failure) => assert failure is ProcessError
  }

  assert "n == 5" in outcome(settled[3]), outcome(settled[3])
  assert outcome(settled[4]) == "returned"
  assert settled[5] == Ok(6)
  for n in [1, 2, 3, 4, 5, 6] {
    assert fp"{root}/cleanup-{n}".exists()?
    assert fp"{root}/failed-{n}".exists()? == (n < 6)
  }
}

test test_par_map_settle_keeps_a_returned_result_nested {
  let nested = [1, 2] |> par-map(settle: true) { |n| reject_two(n) }
  assert nested[0] == Ok(Ok(1))
  if let Ok(Err(failure)) = nested[1] {
    assert failure is ItemError.Rejected
  } else {
    assert false, "a returned Err is the item's value"
  }
}

test test_par_map_settle_accepts_a_callback_without_a_value {
  let settled = [1, 0] |> par-map(settle: true) { |n| assert 1 / n == 1 }
  assert settled.len() == 2
  match settled[0] {
    Ok(_) => {}
    Err(_) => assert false
  }

  match settled[1] {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "division by zero"
  }
}

test test_par_map_settle_feeds_the_failures_to_a_reduction {
  let counts = [1, 2, 3, 4]
    |> par-map(jobs: 2, settle: true) { |n| 12 / (n - 2) }
    |> reduce-by(sum: true) { |result| {key: match result { Ok(_) => "ok", Err(_) => "failed" }, value: 1} }
  assert counts["ok"] == 3
  assert counts["failed"] == 1
  let flattened = [1, 2, 3]
    |> par-map(jobs: 2, settle: true) { |n| [12 / (n - 2)] }
    |> flat-map { |result| result ?? [] }
    |> reduce-by(sum: true) { |value| {key: "all", value} }
  assert flattened["all"] == 0
}

test test_par_map_settle_feeds_the_failures_to_a_work_list {
  let work = [1, 2, 3].to_queue()
  var outcomes = []
  for result in work |> par-map(jobs: 2, settle: true) { |n| 12 / (n - 2) } {
    outcomes += [outcome(result)]
    if outcomes.len() == 3 { work.push(4) }
  }

  assert outcomes.len() == 4
  assert "division by zero" in outcomes
  assert outcomes[3] == "ok 6"
}

proc spawn_and_fail(marker: Str, n: Int) [process, error] -> Int {
  let child = spawn run sleep $marker ?
  return 1 / (n - 1) when n == 1
  child.cancel()
  n
}

test test_par_map_settle_releases_what_a_failed_item_opened {
  let marker = "312.0101"
  let settled = [1, 2, 3] |> par-map(jobs: 1, settle: true) { |n|
    let before = process.list()? |> where { |row| marker in row.argv } |> count()
    assert before == 0
    spawn_and_fail(marker, n)
  }
  assert outcome(settled[0]) == "division by zero"
  assert settled[1..] == [Ok(2), Ok(3)]
  assert (process.list()? |> where { |row| marker in row.argv } |> count()) == 0
}

proc entered_scopes(root: Path, n: Int) [fs, env, error] -> Int {
  cd (root) {
    env ({XSH_SETTLE_MODE: "item"}) { 1 / (n - 1) }?
  }?
}

test test_par_map_settle_starts_each_item_with_the_stage_environment { |ctx|
  let root = test.temp_dir(ctx, name: "settle-environment")?
  let home = f"{fs.cwd()?}"
  let settled = [1, 2] |> par-map(jobs: 1, settle: true) { |n|
    let seen = f"{fs.cwd()?} {env.get("XSH_SETTLE_MODE") ?? "unset"}"
    f"{entered_scopes(root, n)} {seen}"
  }
  match settled[0] {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "division by zero"
  }

  assert settled[1]? == f"1 {home} unset"
}

test test_par_map_settle_still_refuses_a_captured_write { |ctx|
  let output = test.run_script(
    ctx,
    """
var total = 0
proc add_to_total(n: Int) { total += n }
let settled = [1, 2] |> par-map(jobs: 1, settle: true) { |n|
  if n == 1 { add_to_total(n) }
  n
}
print f"{settled[1]?} {total}"
let _ = settled[0]?
""",
  )?
  assert output.stdout == "2 0\n", output.stderr
  assert "par-map-captured-write" in output.stderr, output.stderr
}

test test_par_map_settle_does_not_contain_a_leave_of_the_stage { |ctx|
  let exited = test.expect(
    ctx,
    """
let settled = [1, 2] |> par-map(jobs: 1, settle: true) { |n|
  if n == 1 { exit 7 }
  n
}
print f"after {settled.len()}"
""",
    status: 7,
  )?
  assert exited.stdout == ""
  assert leave_with(2) == 20
}

proc leave_with(wanted: Int) -> Int {
  let settled = [1, 2, 3] |> par-map(jobs: 1, settle: true) { |n|
    return n * 10 when n == wanted
    n
  }
  settled.len()
}

test test_par_map_settle_ends_at_an_outer_deadline_and_leaves_no_child {
  let marker = "312.0202"
  let started = time.now()
  let result = within 200ms {
    [1, 2, 3, 4] |> par-map(jobs: 2, settle: true) { |n|
      run sleep $marker
      n
    } |> count()
  }
  match result {
    Ok(_) => assert false
    Err(failure) => assert failure is Timeout
  }

  assert time.now() - started < 10000
  assert (process.list()? |> where { |row| marker in row.argv } |> count()) == 0
}

test test_par_map_settle_contains_a_deadline_the_item_set {
  let settled = [1, 2] |> par-map(jobs: 1, settle: true) { |n|
    within 50ms { if n == 1 { time.sleep(5s) } }
    n
  }
  match settled[0] {
    Ok(_) => assert false
    Err(failure) => assert failure is Timeout
  }

  assert settled[1] == Ok(2)
}

proc first_failing_row(rows: List[List[Int]]) [error] -> Result[Int] {
  let settled = rows |> par-map(jobs: 2, settle: true) { |row|
    let cells = row |> par-map(jobs: 2, settle: true) { |cell| 12 / cell }
    let whole = row |> par-map(jobs: 2) { |cell| reject_two(cell)? }
    cells.len() + whole.len()
  }
  Ok(settled |> where { |row| outcome(row) == "two is rejected" } |> count())
}

test test_par_map_settle_nests {
  assert first_failing_row([[0, 1], [1, 2], [0, 0]])? == 1
}

pure settle_each(items, divisors: List[Int]) {
  items |> enumerate() |> par-map(settle: true, jobs: 2) { |entry|
    let _ = 1 / divisors[entry.index]
    entry.value
  }
}

test test_par_map_settle_in_a_generic_procedure {
  let names = settle_each(["a", "b", "c"], [1, 0])
  assert names[0] == Ok("a")
  match names[1] {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "division by zero"
  }

  assert settle_each([5], [1]) == [Ok(5)]
  match names[2] {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "list index"
  }
}

test test_checker_requires_a_literal_settle { |ctx|
  for source in [
    "let on = true\nlet _ = [1] |> par-map(settle: on) { |n| n }\n",
    "let options = {settle: true}\nlet _ = [1] |> par-map(...options) { |n| n }\n",
  ] {
    let file = test.temp_file(ctx, name: "settle.xsh", contents: bytes.from_text(source))?
    let checked = run.capture --text "xsht" check $file
    assert "[check.stream-settle]" in checked.stderr, checked.stderr
  }

  let file = test.temp_file(
    ctx,
    name: "settled.xsh",
    contents: bytes.from_text("let items: List[Int] = [1] |> par-map(settle: true) { |n| n }\n"),
  )?
  let checked = run.capture --text "xsht" check $file
  assert "found List[Result[Int, Error]]" in checked.stderr, checked.stderr
}
