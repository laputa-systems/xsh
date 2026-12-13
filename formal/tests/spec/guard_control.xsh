# SPEC 8.6. These observations use only local values and finite list loops.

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
