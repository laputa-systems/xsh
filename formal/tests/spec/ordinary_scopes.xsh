# §8.7–§8.8 scope composition. Retry delays are all zero.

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
  let outcome: Result[Int] = retry [0ms] on (AssertionError.Failed {..}) {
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
