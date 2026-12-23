##! State passed through a function keeps value semantics when it changes in place.

type State = {n: Int, items: List[Int], names: Map[Int]}

## Lazy operands are numbered apart from the reads, so some of these carry the
## number of the read in one of the `same` functions.
const NUMBERED = r"""SAMES
pure any(xs: List[Int], left: Bool, n: Int) -> Int {
  LETS
  let all = [HITS]
  [hit for hit in all if hit].len() * 10 + xs.len()
}

let xs = [1, 2, 3]
print f"{same0(xs).len() + same1(xs).len() + same2(xs).len() + same3(xs).len()} {any(xs, false, 3)}"
"""

pure start() -> State {
  State(0, [i for i in range(20)], {first: 1})
}

pure add(state: State, item: Int) -> State {
  var next = state
  next.items += [item]
  next.names[f"k{item}"] = item
  next.n += 1
  next
}

pure add_twice(state: State, item: Int) -> State {
  let once = add(state, item)
  add(once, item + state.n)
}

pure passed_on(state: State, item: Int) -> State {
  let next = add(state, item)
  next
}

pure filled(state: State) -> State {
  var last = start()
  for item in range(3) { last = passed_on(state, item) }
  last
}

pure listed(state: State) -> List[State] {
  [passed_on(state, item) for item in range(3)]
}

pure mapped(state: State) -> List[Int] {
  [1, 2, 3] |> map { |item| passed_on(state, item).items[-1] }
}

pure kept(state: State) -> List[Int] {
  [1, 2, 3] |> where { |item| passed_on(state, item).items.len() == 21 }
}

pure ordered(state: State) -> List[Int] {
  [1, 2, 3] |> sort-by { |item| passed_on(state, -item).items[-1] }
}

pure totalled(state: State) -> Int {
  [1, 2, 3] |> fold(0) { |sum, item| sum + passed_on(state, item).items.len() }
}

pure while_short(state: State) -> Int {
  var turns = 0
  while turns < 3 and passed_on(state, turns).items.len() == 21 { turns += 1 }
  turns
}

pure checked(state: State, item: Int) -> Result[State, Error] {
  var next = state
  next.items += [item]
  return Err(error.failure("odd")) when item % 2 == 1
  Ok(next)
}

pure either(state: State, first: Bool) -> State {
  if first {
    var next = state
    next.n = 100
    return next
  }

  state
}

test test_earlier_holders_of_a_threaded_state_keep_their_value {
  var state = start()
  let before = state
  var held = [state]
  for item in range(30) {
    state = add(state, item)
    held += [state] when item % 10 == 0
  }

  assert before == start()
  assert [entry.items.len() for entry in held] == [20, 21, 31, 41]
  assert [entry.names.len() for entry in held] == [1, 2, 12, 22]
  assert state.n == 30 and state.items.len() == 50 and state.names["k29"] == 29
}

test test_a_parameter_read_again_is_not_given_away {
  var state = start()
  state = add_twice(state, 5)
  assert state.items[20..] == [5, 5]
  state = add_twice(state, 7)
  assert state.items[20..] == [5, 5, 7, 9]
  let other = either(state, true)
  assert other.n == 100 and state.n == 4
  assert either(state, false) == state
}

test test_a_parameter_read_in_a_loop_is_not_given_away {
  let state = start()
  assert filled(state).items[20..] == [2]
  assert [entry.items[20..] for entry in listed(state)] == [[0], [1], [2]]
  assert mapped(state) == [1, 2, 3] and kept(state) == [1, 2, 3]
  assert ordered(state) == [3, 2, 1] and totalled(state) == 63
  assert while_short(state) == 3
  assert state == start()
}

test test_the_other_arguments_see_the_state_before_the_call {
  var state = start()
  for _ in range(3) { state = add(state, state.items.len() + state.names.len()) }
  assert state.items[20..] == [21, 23, 25]
}

test test_a_caught_failure_leaves_the_old_state {
  var state = start()
  for item in range(6) {
    let result: Result[Unit] = try { state = checked(state, item)? }
    assert result is Err(_) == (item % 2 == 1)
  }

  assert state.items[20..] == [0, 2, 4]
  state = checked(state, 7) ?? state
  assert state.items.len() == 23
}

test test_a_repeated_attempt_starts_from_the_old_state {
  var state = start()
  var attempts = 0
  let result = retry [0ms, 0ms] {
    attempts += 1
    state = checked(state, if attempts < 3 { 1 } else { 2 })?
    Ok(state.items.len())
  }?
  assert result == 21 and attempts == 3
}

proc slow(state: State) [time, error] -> State {
  time.sleep(2s)
  add(state, 1)
}

proc within_limit() [time, error] -> Int {
  var state = start()
  let result: Result[Unit] = within 20ms { state = slow(state) }
  assert result is Err(_)
  state.items.len()
}

test test_a_timeout_leaves_the_old_state {
  assert within_limit() == 20
}

proc logged(ctx: TestContext) [fs, error] -> Result[Int] {
  var state = start()
  let log = fp"{test.temp_dir(ctx, name: "state")?}/log"
  defer log.write(f"{state.items.len()}")
  state = checked(state, 4)?
  state = checked(state, 3)?
  Ok(state.n)
}

test test_cleanup_reads_the_state_the_failed_call_was_given { |ctx|
  assert logged(ctx) is Err(_)
}

type Counts = {by_name: Map[Int], cells: List[Int?]}

pure count(state: Counts, name: Str, value: Int) -> Counts {
  var next = state
  next.by_name[name] = value
  next.cells[value % 10] = value
  next
}

pure total(counts: Map[Int]) -> Int { counts.values() |> fold(0) { |sum, n| sum + n } }

test test_a_checked_map_and_list_are_changed_one_entry_at_a_time {
  var state = Counts({}, [null for _ in range(10)])
  for n in range(40) { state = count(state, f"n{n % 12}", n) }
  assert state.by_name.len() == 12 and [cell ?? 0 for cell in state.cells] == [n for n in range(30, 40)]
  assert total(state.by_name) == 402
}

test test_a_snapshot_of_a_checked_map_keeps_its_entries {
  var state = Counts({[f"n{n}"]: n for n in range(12)}, [n for n in range(10)])
  let {by_name: before, cells} = state
  state = count(state, "n3", 100)
  assert total(before) == 66 and total(state.by_name) == 163
  assert cells[0] == 0 and state.cells[0] == 100
}

test test_a_lazy_operand_is_not_taken_for_a_parameter_read { |ctx|
  let sames = [f"""pure same{n}(xs: List[Int]) -> List[Int] {{
  var ys = xs
  for item in range(3) {{ ys += [item] }}
  ys
}}""" for n in range(4)].join("\n")
  let lets = [f"let b{n} = left or n > 1" for n in range(40)].join("\n  ")
  let hits = [f"b{n}" for n in range(40)].join(", ")
  let source = NUMBERED.replace("SAMES", with: sames).replace("LETS", with: lets).replace("HITS", with: hits)
  let output = test.expect(ctx, source, status: 0)
  assert output.stdout == "24 403\n"
}

pure appended(xs: List[Int], n: Int) -> List[Int] {
  var ys = xs
  ys += [n]
  ys
}

error Skipped = Matched(message: Str)

pure when_not(n: Int, skipped: Int) -> Result[Int, Skipped] {
  if n == skipped { Err(Skipped.Matched("skipped")) } else { Ok(n) }
}

pure break_in_if() -> List[Int] {
  var xs = [1, 2]
  for i in range(3) { xs = appended(xs, if i == 1 { break } else { i }) }
  xs
}

pure continue_in_if() -> List[Int] {
  var xs = [1, 2]
  for i in range(3) { xs = appended(xs, if i == 1 { continue } else { i }) }
  xs
}

pure break_in_match() -> List[Int] {
  var xs = [1, 2]
  for i in range(3) {
    xs = appended(xs, match i {
      1 => { break }
      else => i
    })
  }
  xs
}

pure break_in_fallback() -> List[Int] {
  var xs = [1, 2]
  for i in range(3) { xs = appended(xs, when_not(i, 1) ?? { |_| break }) }
  xs
}

pure continue_in_while() -> List[Int] {
  var xs = [1, 2]
  var i = 0
  while i < 3 {
    i += 1
    xs = appended(xs, if i == 2 { continue } else { i })
  }
  xs
}

pure break_with_a_record() -> Counts {
  var state = Counts({}, [null for _ in range(10)])
  for n in range(4) { state = count(state, f"n{n}", if n == 2 { break } else { n }) }
  state
}

pure compared_after_break() -> Bool {
  var xs = [1, 2]
  for i in range(3) { xs = appended(xs, if i == 1 { break } else { i }) }
  xs == [1, 2, 0]
}

test test_an_argument_that_leaves_the_loop_keeps_the_state {
  assert compared_after_break()
  assert break_in_if() == [1, 2, 0]
  assert continue_in_if() == [1, 2, 0, 2]
  assert break_in_match() == [1, 2, 0]
  assert break_in_fallback() == [1, 2, 0]
  assert continue_in_while() == [1, 2, 1, 3]
  let state = break_with_a_record()
  assert total(state.by_name) == 1 and state.by_name.len() == 2 and state.cells[1] == 1
}
