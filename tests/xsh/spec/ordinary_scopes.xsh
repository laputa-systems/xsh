# Generated from formal/tests/spec/ordinary_scopes.xsh by `lake --dir=.work --file=formal/lakefile.toml exe spec-cases`; do not edit.
# Lean (`Xsh.Semantics.SpecMachine`) computed each expected result.

let case_cleanup_drives_retry = {
  var attempts = 0
  var trace = 0
  let outcome: Result[Int] = retry [0ms] {
    attempts += 1
    errdefer { trace = trace * 10 + 5 }
    defer {
      trace = trace * 10 + 4
      assert attempts == 2, "cleanup asked to retry"
    }
    trace = trace * 10 + 1
    7
  }
  {attempts, trace, value: outcome ?? 0}
}
let exhausted_scope = {
  var attempts = 0
  var trace = 0
  let outcome: Result[Int] = try {
    errdefer { trace = trace * 10 + 8 }
    defer { trace = trace * 10 + 9 }
    let failed: Result[Int] = retry [0ms] {
      attempts += 1
      let outer = ctx "outer" {
        defer { trace = trace * 10 + 4 }
        let inner = ctx "inner" {
          errdefer { trace = trace * 10 + 3 }
          defer { trace = trace * 10 + 2 }
          trace = trace * 10 + 1
          assert false, if attempts == 1 { "first attempt" } else { "last attempt" }
          7
        }
        inner
      }
      outer
    }
    failed?
  }
  {outcome, attempts, trace}
}
let case_exhausted_scope_trace = {attempts: exhausted_scope.attempts, trace: exhausted_scope.trace}
let nested_scope = {
  var data_trace = 0
  let stored: Result[Int] = try { assert false, "stored failure"; 7 }
  let outcome = try {
    defer { data_trace = data_trace * 10 + 4 }
    errdefer { data_trace = data_trace * 10 + 3 }
    let data = ctx "unused context" {
      errdefer { data_trace = data_trace * 10 + 2 }
      defer { data_trace = data_trace * 10 + 1 }
      stored
    }
    data
  }
  {outcome, trace: data_trace}
}
let case_nested_data_trace = nested_scope.trace
let selector_matched = {
  var attempts = 0
  var trace = 0
  let outcome: Result[Int] = retry [0ms] on (_) {
    attempts += 1
    defer { trace = trace * 10 + 2 }
    trace = trace * 10 + 1
    assert false, "selected failure"
    7
  }
  {outcome, attempts, trace}
}
let case_matching_retry_selector_trace = {attempts: selector_matched.attempts, trace: selector_matched.trace}
let selector_missed = {
  var attempts = 0
  var trace = 0
  let outcome: Result[Int] = retry [0ms] on (is Timeout) {
    attempts += 1
    defer { trace = trace * 10 + 2 }
    trace = trace * 10 + 1
    assert false, "unselected failure"
    7
  }
  {outcome, attempts, trace}
}
let case_nonmatching_retry_selector_trace = {attempts: selector_missed.attempts, trace: selector_missed.trace}

test test_case_cleanup_drives_retry {
  assert case_cleanup_drives_retry == {attempts: 2, trace: 14514, value: 7}
}

test test_case_exhausted_scope_trace {
  assert case_exhausted_scope_trace == {attempts: 2, trace: 1234123498}
}

test test_case_nested_data_trace {
  assert case_nested_data_trace == 14
}

test test_case_matching_retry_selector_trace {
  assert case_matching_retry_selector_trace == {attempts: 2, trace: 1212}
}

test test_case_nonmatching_retry_selector_trace {
  assert case_nonmatching_retry_selector_trace == {attempts: 1, trace: 12}
}
