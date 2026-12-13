# Generated from formal/tests/spec/guard_control.xsh by `lake --dir=.work --file=formal/lakefile.toml exe spec-cases`; do not edit.
# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.

pure choose(flag: Bool) -> Int {
    guard flag else { return 2 }
    7
}
let case_boolean_guard_success = choose(true)
let case_boolean_guard_failure = choose(false)
pure read(input: Result[Int]) -> Int {
    guard let item = input else { return 2 }
    item + 3
}
pure refused() -> Result[Int] {
    assert false, "guard witness"
    Ok(0)
}
let case_result_guard_binding = read(Ok(7))
let case_result_guard_failure = read(refused())
pure read_handler(input: Result[Int]) -> Int {
    guard let item = input else { |failure|
        if let AssertionError.Failed {message} = failure {
            return 3 when "guard witness" in message
        }
        return 2
    }
    item + 3
}
let case_guard_handler_error = read_handler(refused())
pure read_optional_payload(input: Result[Int?]) -> Int {
    guard let item = input else { return 2 }
    item ?? 9
}
let case_guard_ok_null_binds = read_optional_payload(Ok(null))
let case_guard_continue = {
    var trace = 0
    for item in [1, 2, 3] {
        guard item != 2 else { continue }
        trace = trace * 10 + item
    }
    trace
}
let case_guard_break = {
    var trace = 0
    for item in [1, 2, 3] {
        guard item < 2 else { break }
        trace = trace * 10 + item
    }
    trace
}
let case_guard_result_continue = {
    var trace = 0
    for item in [Ok(1), refused(), Ok(3)] {
        guard let value = item else { continue }
        trace = trace * 10 + value
    }
    trace
}
let case_guard_break_innermost = {
    var trace = 0
    for outer in [1, 2] {
        for inner in [3, 4] {
            guard inner < 4 else { break }
            trace = trace * 10 + inner
        }
        trace = trace * 10 + outer
    }
    trace
}
pure break_value(flag: Bool) -> Int {
    let value = loop {
        guard flag else { break 7 }
        break 9
    }
    value
}
let case_guard_break_value = break_value(false)

test test_case_boolean_guard_success {
  assert case_boolean_guard_success == 7
}

test test_case_boolean_guard_failure {
  assert case_boolean_guard_failure == 2
}

test test_case_result_guard_binding {
  assert case_result_guard_binding == 10
}

test test_case_result_guard_failure {
  assert case_result_guard_failure == 2
}

test test_case_guard_handler_error {
  assert case_guard_handler_error == 3
}

test test_case_guard_ok_null_binds {
  assert case_guard_ok_null_binds == 9
}

test test_case_guard_continue {
  assert case_guard_continue == 13
}

test test_case_guard_break {
  assert case_guard_break == 1
}

test test_case_guard_result_continue {
  assert case_guard_result_continue == 13
}

test test_case_guard_break_innermost {
  assert case_guard_break_innermost == 3132
}

test test_case_guard_break_value {
  assert case_guard_break_value == 7
}
