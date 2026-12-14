# Generated from formal/tests/spec/ordinary_iteration.xsh by `lake --dir=.work --file=formal/lakefile.toml exe spec-cases`; do not edit.
# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.

let case_list_order = {
    var seen = 0
    for item in [3, 1, 3, 2] { seen = seen * 10 + item + 3 }
    seen
}
let case_list_snapshot = {
    var source = [2, 4, 6]
    var seen = 0
    for item in source {
        seen = seen * 10 + item + 3
        source = [9]
    }
    {seen, source}
}
let case_list_source_once = {
    var trace = 0
    for item in { trace = trace * 10 + 1; [2, 3] } {
        trace = trace * 10 + item
    }
    trace
}
pure supplied() -> Result[List[Int]] { Ok([3, 1, 3]) }
pure empty() -> Result[List[Int]] { Ok([]) }
pure refused() -> Result[List[Int]] {
    assert false, "iteration source witness"
    Ok([])
}
let case_result_list_order = {
    var seen = 0
    for item in supplied() { seen = seen * 10 + item + 3 }
    seen
}
let case_result_list_snapshot = {
    var source = supplied()
    var seen = 0
    for item in source {
        seen = seen * 10 + item + 3
        source = empty()
    }
    seen
}
let case_result_empty = {
    var seen = 0
    for item in empty() { seen = seen * 10 + item + 3 }
    seen
}
let case_result_error_skips_body = {
    var trace = 0
    let caught: Result[Int] = try {
        for item in { trace = trace * 10 + 1; refused() } {
            trace = trace * 10 + item
        }
        trace = trace * 10 + 9
        trace
    }
    let preserved = match caught {
        Err(AssertionError.Failed {message}) => "iteration source witness" in message
        Ok(_) => false
        else => false
    }
    trace = trace * 10 + 2
    {trace, preserved}
}
let case_range_count = {
    var seen = 0
    for item in range(4) { seen = seen * 10 + item + 3 }
    seen
}
let case_range_negative_count = {
    var seen = 0
    for item in range(-3) { seen = seen * 10 + item + 3 }
    seen
}
let case_range_ascending = {
    var seen = 0
    for item in range(2, 5) { seen = seen * 10 + item + 3 }
    seen
}
let case_range_descending = {
    var seen = 0
    for item in range(2, -2) { seen = seen * 10 + item + 3 }
    seen
}
pure range_size() -> Int { 0 }
let case_range_empty = {
    var seen = 0
    for item in range(range_size()) { seen = seen * 10 + item + 3 }
    seen
}
let case_range_bounds_once = {
    var trace = 0
    for item in range({ trace = trace * 10 + 1; 4 }, { trace = trace * 10 + 2; 6 }) {
        trace = trace * 10 + item
    }
    trace
}
let case_range_bound_snapshot = {
    var stop = 4
    var seen = 0
    for item in range(1, stop) {
        seen = seen * 10 + item + 3
        stop = 1
    }
    {seen, stop}
}
let case_range_transfers = {
    var seen = 0
    for item in range(1, 6) {
        continue when item == 2
        break when item == 4
        seen = seen * 10 + item + 3
    }
    seen
}
pure first(input: List[Int]) -> Int {
    for item in input { return item }
    0
}
let case_list_return = first([7, 8])

test test_case_list_order {
  assert case_list_order == 6465
}

test test_case_list_snapshot {
  assert case_list_snapshot == {seen: 579, source: [9]}
}

test test_case_list_source_once {
  assert case_list_source_once == 123
}

test test_case_result_list_order {
  assert case_result_list_order == 646
}

test test_case_result_list_snapshot {
  assert case_result_list_snapshot == 646
}

test test_case_result_empty {
  assert case_result_empty == 0
}

test test_case_result_error_skips_body {
  assert case_result_error_skips_body == {trace: 12, preserved: true}
}

test test_case_range_count {
  assert case_range_count == 3456
}

test test_case_range_negative_count {
  assert case_range_negative_count == 321
}

test test_case_range_ascending {
  assert case_range_ascending == 567
}

test test_case_range_descending {
  assert case_range_descending == 5432
}

test test_case_range_empty {
  assert case_range_empty == 0
}

test test_case_range_bounds_once {
  assert case_range_bounds_once == 1245
}

test test_case_range_bound_snapshot {
  assert case_range_bound_snapshot == {seen: 456, stop: 1}
}

test test_case_range_transfers {
  assert case_range_transfers == 46
}

test test_case_list_return {
  assert case_list_return == 7
}
