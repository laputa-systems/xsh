## Enum values built by `if` expressions, matched by helpers, carried in lists
## and records, and copied through bindings keep their variant and payload.
enum Mode { Fast, Slow }
enum Step { Done, Value(Int) }

pure is_fast(mode: Mode) -> Bool {
  match mode { Fast => true, Slow => false }
}

pure step_value(step: Step) -> Int {
  match step {
    Done => 0,
    Value(n) => n,
  }
}

test test_enum_values_from_expressions_keep_their_variant {
  var fast = 0
  for i in range(10) {
    let mode = if i % 2 == 0 { Fast } else { Slow }
    if mode == Fast { fast += 1 }
    if is_fast(mode) and mode != Slow { fast += 0 }
  }
  assert fast == 5, f"{fast}"

  let picked: Mode = if is_fast(Fast) { Fast } else { Slow }
  assert picked == Fast
  assert !(picked == Slow)
}

test test_enum_payload_values_survive_bindings_and_collections {
  let steps = [Done, Value(1), Value(2)]
  let values = [step_value(step) for step in steps]
  assert values == [0, 1, 2]

  var total = 0
  for i in range(4) {
    let step = if i == 0 { Done } else { Value(i) }
    total += step_value(step)
  }
  assert total == 6, f"{total}"

  let record = {mode: if total > 0 { Fast } else { Slow }, step: Value(total)}
  assert record.mode == Fast
  assert step_value(record.step) == 6
}

test test_enum_values_match_the_same_in_statements_and_expressions {
  let seen = collect {
    for i in range(4) {
      let mode = if i < 2 { Fast } else { Slow }
      let label = match mode { Fast => "f", Slow => "s" }
      yield label
      match mode {
        Fast => yield "F"
        Slow => yield "S"
      }
    }
  }
  assert seen == ["f", "F", "f", "F", "s", "S", "s", "S"]
}
