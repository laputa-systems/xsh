# A par-map stage runs its workers on threads that the calling thread keeps
# for later stages. Each stage still starts its items from the caller's
# current state, contains a failed item, keeps input order, stops at a
# deadline and runs every cleanup, however many stages used those threads
# before it. Tests that start children give them a sleep length no other
# process uses and look for it afterwards.

pure faulty(n: Int) -> Int {
  let cells = [10, 20]
  match n {
    1 => cells[n + 5]
    2 => 10 / (n - 2)
    else => n
  }
}

proc outcome(result: Result[Int]) -> Str {
  match result {
    Ok(value) => f"ok {value}"
    Err(failure) => failure.message
  }
}

proc survivors(marker: Str) [process, error] -> Result[Int] {
  process.list()? |> where { |row| marker in row.argv } |> count()
}

test test_repeated_settled_stages_contain_each_failed_item {
  for round in range(50) {
    let settled = [1, 2, 3] |> par-map(jobs: 1, settle: true) { |n| faulty(n) }
    let outcomes = [outcome(result) for result in settled]
    assert outcomes == ["list index", "division by zero", "ok 3"], f"round {round}: {outcomes.join(", ")}"
  }
}

test test_each_stage_starts_from_the_callers_current_state {
  var level = 0
  for round in range(20) {
    let settled = [round] |> par-map(jobs: 1, settle: true) { |n|
      assert n % 3 != 1, "every third round fails"
      level + n
    }
    if round % 3 == 1 {
      assert "every third round fails" in outcome(settled[0]), outcome(settled[0])
    } else {
      assert settled[0] == Ok(2 * round), f"round {round}: {outcome(settled[0])}"
    }
    level += 1
  }
}

test test_repeated_stages_keep_input_order {
  for round in range(30) {
    let values = range(40) |> par-map(jobs: 4) { |i| i * round }
    assert values == [i * round for i in range(40)], f"round {round}"
  }
}

proc stopping_stage(root: Path, round: Int) [fs, error] -> Result[List[Int]] {
  let values = range(5) |> par-map(jobs: 1) { |n|
    defer fp"{root}/cleanup-{round}-{n}".write("x")
    if n == 2 {
      fail f"item 2 failed in round {round}"
    }
    n
  }
  Ok(values)
}

# A failed item still ends its stage after earlier stages reused the thread:
# no later item starts, and every item that started runs its cleanup.
test test_a_failed_item_ends_a_stage_on_a_reused_thread { |ctx|
  let root = test.temp_dir(ctx, name: "repeated-stop")?
  for round in range(10) {
    match stopping_stage(root, round) {
      Ok(_) => assert false, f"round {round} succeeded"
      Err(failure) => assert failure.message == f"item 2 failed in round {round}", failure.message
    }
    for n in range(5) {
      assert fp"{root}/cleanup-{round}-{n}".exists()? == (n <= 2), f"round {round} item {n}"
    }
  }
}

# A stage given up at a deadline stops its child, and the threads it used run
# the next stage.
test test_a_stage_given_up_at_a_deadline_leaves_its_threads_usable {
  let marker = "313.0101"
  for round in range(3) {
    let result = within 200ms {
      [1, 2] |> par-map(jobs: 2) { |n|
        run sleep $marker
        n
      } |> count()
    }
    match result {
      Ok(_) => assert false, f"round {round} finished"
      Err(failure) => assert failure is Timeout
    }
    assert survivors(marker)? == 0
    assert ([1, 2] |> par-map(jobs: 2) { |n| n * 10 }) == [10, 20], f"round {round}"
  }
}

test test_repeated_stages_leave_no_extra_threads { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("thread counts come from /proc")
    return
  }
  test.expect(ctx, """
let tasks = p"/proc/self/task"
let first = range(8) |> par-map(jobs: 4) { |i| i } |> count()
assert first == 8
let after_one = fs.children(tasks)? |> count()
for _ in range(100) {
  let settled = range(8) |> par-map(jobs: 4, settle: true) { |i| 10 / (i % 3) }
  assert settled.len() == 8
}
let after_many = fs.children(tasks)? |> count()
assert after_many == after_one, f"{after_one} threads after one stage, {after_many} after 101"
""", status: 0)?
}

# A thread inherits capability state, CPU affinity and its priority from the
# thread that starts it. After the caller changes them, its next stage runs
# on threads that have the new values, as newly started threads would.
test test_a_stage_after_a_thread_state_change_sees_the_new_state { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("per-thread kernel state is Linux behavior")
    return
  }
  test.expect(ctx, """
proc state() [process, error] -> Result[Str] {
  let privileges = linux.privileges()?
  Ok(f"{privileges.no_new_privs} {process.priority()?} {process.affinity()?.len()}")
}

proc stage_states() [process, error] -> Result[List[Str]] {
  let states = [0, 1] |> par-map(jobs: 2) { |_| state()? }
  Ok(states)
}

assert stage_states()? == [state()?, state()?]
linux.set_no_new_privs()?
assert stage_states()? == [state()?, state()?], "no_new_privs"
let raised = process.nice(1)?
assert stage_states()? == [state()?, state()?], f"nice {raised}"
process.set_priority(0, raised + 1)?
assert stage_states()? == [state()?, state()?], "set_priority"
process.set_affinity(0, [process.affinity()?[0]])?
assert stage_states()? == [state()?, state()?], "set_affinity"
print "same"
""", status: 0, stdout: ["same"])?
}

# A worker that changes its own thread's inherited state leaves that thread
# out of later stages, which run with the caller's state.
test test_a_worker_state_change_stays_out_of_later_stages { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("per-thread kernel state is Linux behavior")
    return
  }
  test.expect(ctx, """
proc state() [process, error] -> Result[Str] {
  let privileges = linux.privileges()?
  Ok(f"{privileges.no_new_privs} {process.priority()?} {process.affinity()?.len()} {privileges.parent_death_signal}")
}

let caller = state()?
let changed = [0, 1] |> par-map(jobs: 2) { |_|
  let _ = process.nice(3)?
  process.set_affinity(0, [process.affinity()?[0]])?
  linux.set_no_new_privs()?
  linux.set_parent_death_signal(15)?
  state()?
}
assert changed != [caller, caller], "the workers changed their state"
for round in range(3) {
  let later = [0, 1] |> par-map(jobs: 2) { |_| state()? }
  assert later == [caller, caller], f"round {round}: {later.join(" | ")}"
}
assert state()? == caller
print "same"
""", status: 0, stdout: ["same"])?
}

proc install_tools(root: Path) [fs, error] {
  for dir in ["d1", "d2"] {
    fp"{root}/{dir}".mkdir()
  }
  fp"{root}/d1/tool".write("#!/bin/sh\necho one\n", mode: 0o755)
  fp"{root}/d2/tool".write("#!/bin/sh\necho two\n", mode: 0o755)
}

proc tool_outputs(root: Path) [env, process, error] -> Result[List[Str]] {
  let outputs = env ({PATH: f"{root}/d1:{root}/d2"}) {
    range(4) |> par-map(jobs: 4) { |_| run.text tool |> trim() }
  }?
  Ok(outputs)
}

# A later stage finds the executable `PATH` names now, not one its threads
# found in an earlier stage.
test test_a_later_stage_finds_executables_as_they_are_now { |ctx|
  let root = test.temp_dir(ctx, name: "repeated-lookup")?
  install_tools(root)
  assert tool_outputs(root)? == ["one", "one", "one", "one"]
  fp"{root}/d1/tool".remove()
  assert tool_outputs(root)? == ["two", "two", "two", "two"], "removed from d1"
  fp"{root}/d1/tool".write("#!/bin/sh\necho three\n", mode: 0o755)
  assert tool_outputs(root)? == ["three", "three", "three", "three"], "added to d1"
}

# A command run again after the executable it found was removed finds the
# next one on `PATH`.
test test_a_removed_executable_is_looked_up_again { |ctx|
  let root = test.temp_dir(ctx, name: "sequential-lookup")?
  install_tools(root)
  let outputs = env ({PATH: f"{root}/d1:{root}/d2"}) {
    let first = run.text tool |> trim()
    fp"{root}/d1/tool".remove()
    let second = run.text tool |> trim()
    [first, second]
  }?
  assert outputs == ["one", "two"]
}

test test_relative_and_empty_path_entries_follow_the_working_directory { |ctx|
  let root = test.temp_dir(ctx, name: "lookup-cwd")?
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  for dir in [first, second] {
    dir.mkdir()
    fp"{dir}/bin".mkdir()
  }
  let first_tool = fp"{first}/bin/tool"
  let second_tool = fp"{second}/bin/tool"
  first_tool.write("#!/bin/sh\nprintf one\n", mode: 0o755)
  second_tool.write("#!/bin/sh\nprintf two\n", mode: 0o755)

  for entry in ["bin", ""] {
    env ({PATH: entry}) {
      cd (if entry == "" { fp"{first}/bin" } else { first }) {
        let output = run.text tool
        assert output == "one", output
        assert process.which("tool")? == first_tool
      }
      cd (if entry == "" { fp"{second}/bin" } else { second }) {
        let output = run.text tool
        assert output == "two", output
        assert process.which("tool")? == second_tool
      }
    }
  }
}

test test_a_newly_executable_earlier_path_entry_beats_a_live_later_one { |ctx|
  let root = test.temp_dir(ctx, name: "path-precedence")?
  install_tools(root)
  let earlier = fp"{root}/d1/tool"
  let later = fp"{root}/d2/tool"
  earlier.remove()

  env ({PATH: f"{root}/d1:{root}/d2"}) {
    let first = run.text tool |> trim()
    assert first == "two", first
    assert process.which("tool")? == later

    earlier.write("#!/bin/sh\necho three\n", mode: 0o644)
    assert process.which("tool")? == later
    earlier.chmod(0o755)
    assert process.which("tool")? == earlier
    let refreshed = run.text tool |> trim()
    assert refreshed == "three", refreshed

    earlier.remove()
    assert process.which("tool")? == later
    earlier.write("#!/bin/sh\necho four\n", mode: 0o755)
    assert process.which("tool")? == earlier
    let replacement = run.text tool |> trim()
    assert replacement == "four", replacement
  }
}
