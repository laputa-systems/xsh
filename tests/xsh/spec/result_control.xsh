# Generated from formal/tests/spec/result_control.xsh by `lake --dir=.work --file=formal/lakefile.toml exe spec-cases`; do not edit.
# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.

pure present() -> Int? { 7 }
pure missing() -> Int? { null }
pure ready() -> Result[Int] { Ok(7) }
pure replacement() -> Int { 9 }
proc unexpected() [error] -> Int {
    assert false, "unselected tail"
    9
}
pure refused() -> Result[Int] {
    assert false, "original error"
    Ok(0)
}
pure forwards() -> Result[Int] {
    let value = refused()?
    Ok(value + 1)
}
let case_assert_success_trace = {
    var trace = 0
    assert { trace = trace * 10 + 1; true }, { trace = trace * 10 + 2; "skipped" }
    trace = trace * 10 + 3
    trace
}
let case_assert_failure_trace = {
    var trace = 0
    let caught: Result[Int] = try {
        assert { trace = trace * 10 + 1; false }, { trace = trace * 10 + 2; "witness message" }
        trace = trace * 10 + 3
        0
    }
    let message_kept = match caught {
        Err(AssertionError.Failed {message}) => "witness message" in message
        Ok(_) => false
        else => false
    }
    {order: trace, message_kept}
}
let case_assert_short_circuit = {
    var trace = 0
    assert { trace = trace * 10 + 1; true } or { trace = trace * 10 + 2; false }
    assert !({ trace = trace * 10 + 3; false } and { trace = trace * 10 + 4; true })
    trace
}
let case_result_lazy = ready() ?? unexpected()
let case_optional_present = present() ?? unexpected()
let case_optional_null = missing() ?? replacement()
let case_fallback_plain_err = refused() ?? replacement()
let case_fallback_receives_error = {
    var trace = 0
    let failed: Result[Int] = try {
        trace = trace * 10 + 1
        refused()?
    }
    let value = failed ?? { |failure|
        trace = trace * 10 + 2
        var selected = 0
        if let AssertionError.Failed {message} = failure {
            if "original error" in message { selected = 9 }
        }
        selected
    }
    {value, order: trace}
}
let case_fallback_chain_stops = refused() ?? ready() ?? unexpected()
let case_fallback_chain_reaches_tail = refused() ?? missing() ?? replacement()
let case_question_success = {
    var trace = 0
    let value = { trace = trace * 10 + 2; ready() }?
    trace = trace * 10 + 3
    {value, order: trace}
}
let case_question_capture = {
    var trace = 0
    let caught: Result[Int] = try {
        let value = { trace = trace * 10 + 2; refused() }?
        trace = trace * 10 + 3
        value
    }
    let preserved = match caught {
        Err(AssertionError.Failed {message}) => "original error" in message
        Ok(_) => false
        else => false
    }
    trace = trace * 10 + 4
    {order: trace, preserved}
}
let case_question_returns_err = {
    let held = forwards()
    let preserved = match held {
        Err(AssertionError.Failed {message}) => "original error" in message
        Ok(_) => false
        else => false
    }
    preserved
}
pure handler_refuses() -> Result[Int] {
    assert false, "handler error"
    Ok(0)
}
let case_handler_question_escapes = {
    var trace = 0
    let caught: Result[Int] = try {
        { trace = trace * 10 + 1; refused() } ?? { |_|
            trace = trace * 10 + 2
            handler_refuses()?
        }
    }
    let preserved = match caught {
        Err(AssertionError.Failed {message}) => "handler error" in message and !("original error" in message)
        Ok(_) => false
        else => false
    }
    {order: trace, preserved}
}

test test_case_assert_success_trace {
  assert case_assert_success_trace == 13
}

test test_case_assert_failure_trace {
  assert case_assert_failure_trace == {order: 12, message_kept: true}
}

test test_case_assert_short_circuit {
  assert case_assert_short_circuit == 13
}

test test_case_assert_uncaught { |ctx|
  let output = test.run_script(ctx, "pure present() -> Int? { 7 }\npure missing() -> Int? { null }\npure ready() -> Result[Int] { Ok(7) }\npure replacement() -> Int { 9 }\nproc unexpected() [error] -> Int {\n    assert false, \"unselected tail\"\n    9\n}\npure refused() -> Result[Int] {\n    assert false, \"original error\"\n    Ok(0)\n}\npure forwards() -> Result[Int] {\n    let value = refused()?\n    Ok(value + 1)\n}\nlet case_assert_success_trace = {\n    var trace = 0\n    assert { trace = trace * 10 + 1; true }, { trace = trace * 10 + 2; \"skipped\" }\n    trace = trace * 10 + 3\n    trace\n}\nlet case_assert_failure_trace = {\n    var trace = 0\n    let caught: Result[Int] = try {\n        assert { trace = trace * 10 + 1; false }, { trace = trace * 10 + 2; \"witness message\" }\n        trace = trace * 10 + 3\n        0\n    }\n    let message_kept = match caught {\n        Err(AssertionError.Failed {message}) => \"witness message\" in message\n        Ok(_) => false\n        else => false\n    }\n    {order: trace, message_kept}\n}\nlet case_assert_short_circuit = {\n    var trace = 0\n    assert { trace = trace * 10 + 1; true } or { trace = trace * 10 + 2; false }\n    assert !({ trace = trace * 10 + 3; false } and { trace = trace * 10 + 4; true })\n    trace\n}\nlet case_assert_uncaught = {\n    assert false, \"uncaught assertion witness\"\n    8\n}\n")?
  assert ! output.success, output.stderr
  assert "err: AssertionError.Failed:" in output.stderr, output.stderr
}

test test_case_result_lazy {
  assert case_result_lazy == 7
}

test test_case_optional_present {
  assert case_optional_present == 7
}

test test_case_optional_null {
  assert case_optional_null == 9
}

test test_case_fallback_plain_err {
  assert case_fallback_plain_err == 9
}

test test_case_fallback_receives_error {
  assert case_fallback_receives_error == {value: 9, order: 12}
}

test test_case_fallback_chain_stops {
  assert case_fallback_chain_stops == 7
}

test test_case_fallback_chain_reaches_tail {
  assert case_fallback_chain_reaches_tail == 9
}

test test_case_question_success {
  assert case_question_success == {value: 7, order: 23}
}

test test_case_question_capture {
  assert case_question_capture == {order: 24, preserved: true}
}

test test_case_question_returns_err {
  assert case_question_returns_err == true
}

test test_case_handler_question_escapes {
  assert case_handler_question_escapes == {order: 12, preserved: true}
}
