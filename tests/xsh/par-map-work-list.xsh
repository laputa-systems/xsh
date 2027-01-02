# A `for` loop over `QUEUE |> par-map(...)` is a work list: items run on at
# most `jobs` workers, the body sees each result as its item finishes, and the
# body may push more items into the queue. Tests that start children give them
# a sleep length no other process uses and look for it afterwards.

error WorkListError = Zero : InvalidData | Body : InvalidData

proc survivors(marker: Str) [process, error] -> Result[Int] {
  process.list()? |> where { |row| marker in row.argv } |> count()
}

proc wait_for(marker: Path) [fs, time, error] -> Result[Bool] {
  var waited = 0
  while !marker.exists()? and waited < 1000 {
    time.sleep(10ms)
    waited += 1
  }
  marker.exists()
}

proc wait_for_no_survivors(marker: Str) [process, time, error] -> Result[Int] {
  var waited = 0
  var left = survivors(marker)?
  while left != 0 and waited < 200 {
    time.sleep(10ms)
    waited += 1
    left = survivors(marker)?
  }
  Ok(left)
}

test test_a_queue_hands_out_items_in_the_order_they_were_pushed {
  let work = ["a", "b"].to_queue()
  var seen: List[Str] = []
  for item in work {
    seen += [item]
    if item == "a" {
      work.push("c")
    }
  }
  assert seen == ["a", "b", "c"]
}

test test_comprehension_queue_uses_the_projected_element_type { |ctx|
  let output = test.expect(ctx, r"""let numbers = [n for n in range(3)].to_queue()
let words = [word for word in ["a", "skip", "c"] if word != "skip"]
let filtered = words.to_queue()
for n in numbers { print ${n + 1} }
for word in filtered { print ${word + "!"} }
""", status: 0)?
  assert output.stdout == "1\n2\n3\na!\nc!\n", output.stdout
}

test test_comprehension_queue_still_rejects_a_mismatched_push { |ctx|
  test.expect(ctx, r"""let work = [n for n in range(3)].to_queue()
work.push("not a number")
""", status: 2, stderr: ["[check.type-mismatch]"])?
}

test test_other_generic_list_methods_still_accept_comprehensions {
  let collected = [n for n in range(3)].collect()
  let selected = [n for n in range(3)].get(1)?
  let set = [n for n in range(3)].to_set()
  let pushed = [n for n in range(2)].push(2)
  let extended = [n for n in range(2)].extend([2])
  assert collected == [0, 1, 2]
  assert selected == 1
  assert 2 in set
  assert pushed == [0, 1, 2]
  assert extended == [0, 1, 2]
}

test test_a_drained_queue_refuses_more_items { |ctx|
  test.expect(ctx, """
let work = [1].to_queue()
for item in work |> par-map(jobs: 2) { |n| n } {
  print $item
}
work.push(2)
""", status: 3, stdout: ["1"], stderr: ["stream-push", "already drained"])?
}

test test_leaving_a_work_list_early_cancels_its_queue { |ctx|
  test.expect(ctx, """
let work = [1, 2, 3].to_queue()
for item in work |> par-map(jobs: 1) { |n| n } {
  print $item
  break
}
work.push(4)
""", status: 3, stdout: ["1"], stderr: ["stream-canceled", "queue stream was canceled"])?
}

test test_only_a_queue_accepts_pushed_items { |ctx|
  test.expect(ctx, """
stream numbers() -> Stream[Int] {
  yield 1
}
let produced = numbers()
produced.push(2)
""", status: 3, stderr: ["stream-push", "List.to_queue"])?
}

test test_a_work_list_delivers_results_in_completion_order {
  let work = ["slow", "fast"].to_queue()
  var seen: List[Str] = []
  for name in work |> par-map(jobs: 2) { |name|
    if name == "slow" {
      time.sleep(300ms)
    }
    name
  } {
    seen += [name]
  }
  assert seen == ["fast", "slow"]
}

# An item sees what the loop body wrote before it was dispatched, also after an
# item on the same worker failed.
test test_each_item_starts_from_the_current_state {
  let work = [0].to_queue()
  var level = 0
  var seen: List[Str] = []
  for outcome in work |> par-map(jobs: 1, settle: true) { |n|
    assert n != 3, "three fails"
    f"{n}:{level}"
  } {
    seen += [outcome ?? { |failure| failure.message }]
    level += 1
    if level < 5 { work.push(level) }
  }
  assert seen.len() == 5, seen.join(",")
  assert seen[0..3] == ["0:0", "1:1", "2:2"], seen.join(",")
  assert "three fails" in seen[3], seen.join(",")
  assert seen[4] == "4:4", seen.join(",")
}

# The environment an item changes is its own: the next item and the caller see
# the environment the loop body was dispatched under.
test test_an_items_environment_is_its_own {
  let overlay = {XSH_TEST_ITEM_ENV: "caller"}
  let seen: List[Str] = env (overlay) {
    [1, 2, 3, 4] |> par-map(jobs: 2) { |n|
      let before = e"XSH_TEST_ITEM_ENV" ?? "unset"
      let inside = env ({XSH_TEST_ITEM_ENV: f"item{n}"}) { e"XSH_TEST_ITEM_ENV" ?? "unset" }
      f"{n}:{before}:{inside ?? "failed"}"
    }
  } ?? []
  assert seen == ["1:caller:item1", "2:caller:item2", "3:caller:item3", "4:caller:item4"], seen.join(",")
  assert (e"XSH_TEST_ITEM_ENV" ?? "unset") == "unset"
}

test test_a_par_map_over_a_list_stays_in_input_order {
  var seen: List[Int] = []
  for n in [3, 1, 2] |> par-map(jobs: 3) { |n|
    time.sleep(n * 50ms)
    n
  } {
    seen += [n]
  }
  assert seen == [3, 1, 2]
}

# A waits for a marker that only C writes, and C exists only once B has
# failed. With two workers, C must run in the slot B freed while A still runs.
test test_a_work_list_runs_a_pushed_item_in_a_freed_slot { |ctx|
  let root = test.temp_dir(ctx, name: "work-list-rolling")?
  let marker = fp"{root}/c-ran"
  let work = ["a", "b"].to_queue()
  var seen: List[Str] = []
  for outcome in work |> par-map(jobs: 2) { |name|
    if name == "a" {
      if wait_for(marker)? { "ok:a" } else { "starved:a" }
    } else if name == "b" {
      "failed:b"
    } else {
      marker.write("ran")?
      f"ok:{name}"
    }
  } {
    seen += [outcome]
    if outcome == "failed:b" {
      work.push("c")
    }
  }
  assert seen[0] == "failed:b", seen.join(",")
  assert seen.len() == 3, seen.join(",")
  assert "ok:a" in seen, seen.join(",")
  assert "ok:c" in seen, seen.join(",")
}

test test_a_work_list_never_runs_more_items_than_its_jobs { |ctx|
  let root = test.temp_dir(ctx, name: "work-list-bound")?
  let work = [1, 2, 3, 4].to_queue()
  var pushed = 4
  var peak = 0
  for running in work |> par-map(jobs: 2) { |n|
    let token = fp"{root}/running-{n}"
    token.write("x")?
    let running = root.glob("running-*")?.len()
    time.sleep(200ms)
    token.remove()?
    running
  } {
    if running > peak {
      peak = running
    }
    if pushed < 6 {
      pushed += 1
      work.push(pushed)
    }
  }
  assert pushed == 6
  assert peak <= 2, f"{peak} items ran at once"
  assert peak == 2, "the two workers never overlapped"
}

test test_a_work_list_callback_cannot_write_captured_state { |ctx|
  test.expect(ctx, """
var total = 0
let work = [1, 2].to_queue()
for n in work |> par-map(jobs: 2) { |n|
  total += n
  n
} {
  print $n
}
""", status: 2, stderr: ["check.par-map-captured-write"])?
  test.expect(ctx, """
var shared = 0
proc write(value: Int) -> Int {
  shared = value
  return value
}
let work = [1, 2].to_queue()
for n in work |> par-map(jobs: 2) { |n| write(n) } {
  print $n
}
""", status: 3, stderr: ["par-map-captured-write"])?
  test.expect(ctx, """
let work = [1, 2].to_queue()
for n in work |> par-map(jobs: 2) { |n|
  work.push(n + 10)
  n
} {
  print $n
}
""", status: 3, stderr: ["par-map-captured-write", "cannot push to a queue"])?
}

test test_a_work_list_hands_a_failing_result_to_the_body {
  let work = [2, 0, 4].to_queue()
  var oks: List[Int] = []
  var errs = 0
  for result in work |> par-map(jobs: 2) { |n|
    if n == 0 { Err(WorkListError.Zero("no zero")) } else { Ok(100 / n) }
  } {
    match result {
      Ok(value) => oks += [value]
      Err(_) => errs += 1
    }
  }
  assert oks.len() == 2
  assert 25 in oks and 50 in oks
  assert errs == 1
}

test test_a_failing_work_list_callback_stops_the_items_still_running { |ctx|
  let marker = "311.0414"
  let started = time.now()
  test.expect(ctx, f"""
let work = [1, 0, 2].to_queue()
for n in work |> par-map(jobs: 3) {{ |n|
  if n > 0 {{
    run sleep {marker}
  }}
  100 / n
}} {{
  print $n
}}
""", status: 3, stderr: ["par-map", "item 1 failed", "division by zero"])?
  assert time.now() - started < 10000
  assert wait_for_no_survivors(marker)? == 0
}

proc checked(n: Int, marker: Str) [process, error] -> Result[Int] {
  if n == 0 {
    return Err(WorkListError.Zero("zero"))
  }
  run sleep $marker
  Ok(n)
}

proc total(marker: Str) [process, error] -> Result[Int] {
  var sum = 0
  for n in [1, 0, 2].to_queue() |> par-map(jobs: 3) { |n| checked(n, marker)? } {
    sum += n
  }
  Ok(sum)
}

test test_a_propagated_work_list_failure_stops_the_items_still_running {
  let marker = "311.0505"
  let started = time.now()
  match total(marker) {
    Ok(_) => assert false
    Err(failure) => assert failure.message == "zero"
  }
  assert time.now() - started < 10000
  assert survivors(marker)? == 0
}

test test_a_break_from_a_work_list_stops_the_items_still_running {
  let marker = "311.0606"
  let started = time.now()
  var first = ""
  for name in ["slow", "fast", "slower"].to_queue() |> par-map(jobs: 3) { |name|
    if name != "fast" {
      run sleep $marker
    }
    name
  } {
    first = name
    break
  }
  assert first == "fast"
  assert time.now() - started < 10000
  assert survivors(marker)? == 0
}

# Hold the fast callback until the slow child is visible in the process table.
# The deadline identifies a broken handshake; elapsed time is not the oracle.
proc await_work_list_child(marker: Str) [process, time, error] {
  let deadline = time.monotonic()? + 10000000000
  while survivors(marker)? == 0 {
    assert time.monotonic()? < deadline, "slow child did not start"
    time.sleep(10ms)
  }
}

proc first_finished(marker: Str) [process, time, error] -> Result[Str] {
  for name in ["slow", "fast"].to_queue() |> par-map(jobs: 2) { |name|
    if name == "slow" {
      run sleep $marker
    } else {
      await_work_list_child(marker)?
    }
    name
  } {
    return Ok(name)
  }
  Ok("none")
}

proc body_failure() [error] -> Result[Str] {
  Err(WorkListError.Body("body failed after the slow child started"))
}

proc fail_in_body(marker: Str) [process, time, error] -> Result[Str] {
  for name in ["slow", "fast"].to_queue() |> par-map(jobs: 2) { |name|
    if name == "slow" {
      run sleep $marker
    } else {
      await_work_list_child(marker)?
    }
    name
  } {
    let _ = body_failure()?
  }
  Ok("none")
}

test test_leaving_a_work_list_early_stops_the_items_still_running {
  let stamp = time.monotonic()?
  let returned = f"311.1{stamp}"
  let failed = f"311.2{stamp}"
  assert first_finished(returned)? == "fast"
  match fail_in_body(failed) {
    Ok(_) => assert false, "expected the loop body to fail"
    Err(failure) => assert failure is WorkListError.Body, failure.message
  }
  assert survivors(returned)? == 0
  assert survivors(failed)? == 0
}

test test_a_work_list_under_a_deadline_leaves_no_child_running {
  let marker = "311.0909"
  let started = time.now()
  let result = within 200ms {
    var seen = 0
    for n in [1, 2, 3].to_queue() |> par-map(jobs: 2) { |n|
      run sleep $marker
      n
    } {
      seen += 1
    }
    seen
  }
  match result {
    Ok(_) => assert false
    Err(failure) => assert failure is Timeout
  }
  assert time.now() - started < 10000
  assert survivors(marker)? == 0
}
