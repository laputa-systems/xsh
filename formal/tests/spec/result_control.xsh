# SPEC 8.2–8.4 runtime result-control cases. The observable trace is a
# decimal sequence of local writes. No case requires a host operation.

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

let case_assert_uncaught = {
    assert false, "uncaught assertion witness"
    8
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
