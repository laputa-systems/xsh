enum ValueChoice { ValueEmpty, ValueNumber(Int) }

pure value_label(code: Int) -> Str {
  match code {
    0 => "ok"
    else => {
      let detail = f"exit {code}"
      detail
    }
  }
}

pure value_choice(choose: Bool) -> Bool {
  if choose {
    let result = false
    result
  } else {
    true
  }
}

pure value_optional(name: Str?) -> Str {
  if name == null {
    "default"
  } else {
    name.trim()
  }
}

test test_value_blocks_and_tails {
  let result = if true {
    let first = 40
    let second = 2
    first + second
  } else {
    0
  }
  assert result == 42
  let matched = match result {
    42 => {
      let detail = "selected"
      detail
    },
    else => "other",
  }
  assert matched == "selected"
  assert value_label(0) == "ok"
  assert value_label(3) == "exit 3"
  assert value_choice(true) == false
  assert value_choice(false) == true
  assert value_optional("  ready  ") == "ready"
  assert value_optional(null) == "default"
}

test test_value_match_preserves_record_literals { |ctx|
  let output = test.run_script(
    ctx,
    r"""
proc witness() [error] {
  let field = 9
  let empty = match 1 { else => {} }
  let shorthand = match 1 { else => {field} }
  let named = match 1 { else => {field: 10} }
  let keyword = match 1 { else => {run: 12} }
  assert empty == {}
  assert shorthand.field == 9
  assert named.field == 10
  assert keyword.run == 12
}
witness()
""",
  )?
  let {success: assertion_condition, stderr: assertion_message, ..} = output
  assert assertion_condition, assertion_message
  assert output.stdout == ""
}

proc value_block_return_keeps_function_target() [] -> Int {
  let ignored = if true {
    return 7
  } else {
    4
  }
  ignored + 1
}

test test_value_blocks_preserve_lexical_control {
  assert value_block_return_keeps_function_target() == 7
  var visits = 0
  for number in [1, 2, 3] {
    let chosen = if number == 2 {
      continue
    } else {
      number
    }
    visits += chosen
  }

  assert visits == 4
}

test test_bool_value_callbacks_and_retry {
  let filtered = [1, 2, 3]
    |> where { |number|
      if number == 2 {
        false
      } else {
        true
      }
    }
    |> collect()
  assert filtered == [1, 3]
  let result = retry [] {
    let marker = false
    if marker {
      true
    } else {
      false
    }
  }?
  assert result == false
  let wrapped = retry [] {
    Ok(false)
  }?
  assert wrapped == false
}

test test_bool_statement_branch_tails_are_rejected { |ctx|
  test.expect(
    ctx,
    """proc assertion() {
  if true {
    true
  }
}
assertion()
""",
    status: 2,
    stderr: ["check.bool-statement"],
  )?
  let failed = test.run_script(
    ctx,
    """proc assertion() {
  if true {
    assert false
  }
}
assertion()
""",
  )?
  assert failed.success == false
  assert "AssertionError" in failed.stderr
}

pure value_result_bool(choose: Bool) -> Result[Bool] {
  if choose {
    false
  } else {
    true
  }
}

test test_result_bool_tails_and_nested_predicates {
  assert value_result_bool(true)? == false
  let mapped = [1, 2]
    |> map { |number|
      match number {
        1 => {
          let selected = false
          selected
        }
        else => true
      }
    }
  assert mapped == [false, true]
}

test test_value_branch_rejections_have_cli_witnesses { |ctx|
  let inconsistent = test.run_script(
    ctx,
    """let bad = if true { 1 } else { "wrong" }
""",
  )?
  assert inconsistent.success == false
  assert "check.type-mismatch" in inconsistent.stderr
  let incomplete = test.run_script(
    ctx,
    """let bad = match 1 { 1 => 2 }
""",
  )?
  assert incomplete.success == false
  assert "check.match-value-exhaustive" in incomplete.stderr
  let guarded = test.run_script(
    ctx,
    """let bad = match 1 { _ if false => 2 }
""",
  )?
  assert guarded.success == false
  assert "check.match-value-exhaustive" in guarded.stderr
}

test test_value_tails_reject_missing_else_and_incomplete_match { |ctx|
  for fixture in [
    {
      source: """let bad = if true { 1 }
""",
      diagnostic: "parse.if-expression-else",
    },
    {
      source: """pure pick(flag: Bool) -> Int {
  if flag {
    1
  }
}
""",
      diagnostic: "check.if-value-else",
    },
    {
      source: """pure pick(code: Int) -> Str {
  match code {
    0 => "ok"
  }
}
""",
      diagnostic: "check.match-value-exhaustive",
    },
    {
      source: """pure pick(flag: Bool) -> Int {
  if flag {
    1
  } else {
    "wrong"
  }
}
""",
      diagnostic: "check.type-mismatch",
    },
  ] {
    let output = test.run_script(ctx, fixture.source)?
    assert ! output.success, output.stderr
    assert fixture.diagnostic in output.stderr
  }
}

test test_value_top_level_control_flow_keeps_statement_semantics { |ctx|
  # Branch values of top-level control flow are discarded statements, not the
  # exit status, so each is rejected.
  let branch = test.expect(
    ctx,
    """if true {
  3
} else {
  4
}
""",
    status: 2,
  )?
  assert branch.stderr.split("err[check.ignored-result]").len() == 3, branch.stderr
  let matched = test.expect(
    ctx,
    """match 1 {
  1 => 5
  else => 6
}
""",
    status: 2,
  )?
  assert matched.stderr.split("err[check.ignored-result]").len() == 3, matched.stderr
  test.expect(
    ctx,
    """3
""",
    status: 3,
  )?
}

test test_value_blocks_evaluate_before_scope_cleanup { |ctx|
  let output = test.run_script(
    ctx,
    """proc mark(message: Str) [] { print $message }
proc choose() [error] -> Int {
  let value = if true {
    defer mark("cleanup")
    mark("value")
    7
  } else { 0 }
  mark("after")
  value
}
print \${choose()}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """value
cleanup
after
7
"""
}

test test_single_value_block_releases_discarded_lock { |ctx|
  let dir = test.temp_dir(ctx, name: "value-block-lock")?
  let lock_path = fp"{dir}/lock"
  let acquired = { fs.lock(lock_path, nonblocking: true) is Ok(_) }
  assert acquired, "the value block must acquire the lock"
  {
    let held = fs.lock(lock_path, nonblocking: true)?
    assert fs.lock(lock_path, nonblocking: true) is Err(_), "a live lock must exclude a second acquisition"
  }
  let reacquired = fs.lock(lock_path, nonblocking: true) is Ok(_)
  assert reacquired, "a lock must be available after the scope ends"
}

test test_value_blocks_return_through_loop_and_retry { |ctx|
  let output = test.expect(
    ctx,
    """proc choose() [] -> Int {
  let ignored = loop {
    let selected = if true { return 7 } else { 0 }
    break selected
  }
  ignored
}
proc attempted() [] -> Int {
  let ignored = retry [] {
    let selected = if true { return 9 } else { 0 }
    selected
  }
  0
}
print \${choose()} \${attempted()}
""",
    status: 0,
  )?
  assert output.stdout == """7 9
"""
}

test test_value_callback_return_survives_retry_and_stream_cleanup { |ctx|
  let output = test.run_script(
    ctx,
    """proc mark(message: Str) [] { print $message }
stream rows() [error] -> Stream[Int] {
  defer mark("source cleanup")
  yield 1
  yield 2
}
proc choose() [error] -> Int {
  retry [] {
    rows() |> each { |number|
      let selected = if true {
        defer mark("branch cleanup")
        return 7
      } else { 0 }
      let _ = selected
    }
  }
  0
}
print \${choose()}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """branch cleanup
source cleanup
7
"""
}

test test_value_callbacks_reject_enclosing_loop_targets { |ctx|
  for transfer in ["continue", "break"] {
    test.expect(
      ctx,
      f"""for number in [1, 2, 3] {{
  [number] |> each {{ |item|
    let selected = if true {{
      if item == 2 {{ {transfer} }} else {{ item }}
    }} else {{ 0 }}
    let _ = selected
  }}
}}
""",
      status: 2,
      stderr: ["err[check.loop-control]"],
    )?
  }
}

test test_value_callbacks_keep_inner_loop_targets {
  let continuing = [0] |> map { |_|
    var visits = 0
    for number in [1, 2, 3] {
      let selected = if number == 2 {
        continue
      } else {
        number
      }
      visits += selected
    }

    visits
  }
  assert continuing == [4]

  let breaking = [0] |> map { |_|
    var visits = 0
    for number in [1, 2, 3] {
      let selected = if number == 2 {
        break
      } else {
        number
      }
      visits += selected
    }

    visits
  }
  assert breaking == [1]
}

test test_value_callback_tail_precedes_cleanup { |ctx|
  let output = test.expect(
    ctx,
    """proc mark(message: Str) [] { print $message }
proc result(number: Int) [] -> Int { print "value"; number }
let mapped = [7] |> map { |number|
  defer mark("cleanup")
  result(number)
} |> collect
print \${mapped[0]}
""",
    status: 0,
  )?
  assert output.stdout == """value
cleanup
7
"""
}

test test_value_parallel_callback_keeps_lexical_return { |ctx|
  let output = test.expect(
    ctx,
    """proc choose() [] -> Int {
  let ignored = [1, 2] |> par-map(jobs: 2) { |number|
    let selected = if true { return 7 } else { number }
    selected
  } |> collect
  0
}
proc fused() [] -> Int {
  let ignored = [1, 2] |> par-map(jobs: 2) { |number|
    let selected = if true { return 9 } else { number }
    selected
  } |> reduce-by(sum: true) { |number| {key: "all", value: number} }
  0
}
proc serial() [] -> Int {
  let ignored = [1, 2] |> par-map(jobs: 1) { |number|
    let selected = if true { return 11 } else { number }
    selected
  } |> collect
  0
}
print \${choose()} \${fused()} \${serial()}
""",
    status: 0,
  )?
  assert output.stdout == """7 9 11
"""
}

test test_value_parallel_callback_failure_is_propagation { |ctx|
  let output = test.expect(
    ctx,
    """error WorkerError = failed(message: Str)
pure outcome() -> Result[Int] { Err(WorkerError.failed(message: "worker failed")) }
let values = [1, 2] |> par-map(jobs: 2) { |number|
  let value = outcome()?
  value
} |> collect
print "unreachable"
""",
    status: 3,
    stderr: ["WorkerError.failed"],
  )?
  assert "return-outside-function" in output.stderr == false
  assert output.stdout == ""
}

test test_value_fold_and_key_callbacks_have_ordinary_scopes {
  let total = [1, 2]
    |> fold(0) { |acc, number|
      let added = acc + number
      match number {
        1 | _ => {
          let result = added
          result
        }
      }
    }
  assert total == 3
  let grouped = [1, 2]
    |> reduce-by(sum: true) { |number|
      let key = "all"
      if number == 1 {
        {key, value: number}
      } else {
        {key, value: number}
      }
    }
  assert (grouped.get("all") ?? 0) == 3
  let sorted = [2, 1]
    |> sort-by { |number|
      let key = number
      key
    }
    |> collect()
  assert sorted == [1, 2]
}

test test_value_branches_preserve_tags_dotted_pipelines_and_tee {
  let options = {items: [1, 2]}
  let selected = if false { options.items } else { options.items |> drop(1) }
  assert selected == [2]
  let chosen: ValueChoice = if true { ValueEmpty } else { ValueNumber(1) }
  assert chosen == ValueEmpty
  let rows = [1]
    |> tee { |number|
      if false {
        print $number
      }
    }
    |> collect()
  assert rows == [1]
}

pure value_block_subtract(depth: Int) -> Int {
  if depth > 0 {
    let value = depth
    value - 1
  } else {
    0
  }
}

test test_value_branch_identifier_subtraction_is_a_value {
  assert value_block_subtract(3) == 2
  assert value_block_subtract(0) == 0
}

test test_value_blocks_run_inside_loops {
  var picked = [-1]
  var total = 0
  for i in range(6) {
    let word = if i < 2 {
      i
    } else if i < 4 {
      i * 10
    } else {
      total
    }
    total += word
    picked += [if word > 20 { word - total } else { word }]
  }

  assert picked == [-1, 0, 1, 20, -21, -51, -102]
  let given: List[Str?] = ["  a ", null, "b"]
  let names = collect {
    for name in given {
      yield if name == null { "none" } else { f"<{name.trim()}>" }
    }
  }
  assert names == ["<a>", "none", "<b>"]
}

proc value_block_quotient(values: List[Int], divisor: Int) -> Result[Int] {
  var last = 0
  for value in values {
    last = if value > 2 { value / divisor } else { value }
  }

  Ok(last)
}

test test_value_block_in_a_loop_reports_its_failure { |ctx|
  assert value_block_quotient([1, 2], 0)? == 2
  assert value_block_quotient([8], 2)? == 4
  let output = test.run_script(
    ctx,
    r"""
proc quotient(divisor: Int) -> Int {
  var last = 0
  for value in range(4) {
    last = if value > 2 { value / divisor } else { value }
  }
  last
}
print $quotient(0)
""",
  )
  assert output.status != 0
  assert "division by zero" in output.stderr, output.stderr
  assert "value / divisor" in output.stderr, output.stderr
}
