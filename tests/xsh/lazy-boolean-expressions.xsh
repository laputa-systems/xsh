## Lazy `and`/`or` in expression values short-circuit: the right operand runs
## only when the left does not decide the result.
enum E { A, B }

proc boom() -> Result[Bool, Error] {
  Err(error.failure("evaluated"))
}

pure pick(e: E, x: Int) -> Bool {
  match e {
    A => x == 1 or x == 2,
    B => false,
  }
}

test test_lazy_boolean_values_short_circuit {
  let kept = true or boom()?
  assert kept
  let dropped = false and boom()?
  assert !dropped
  let shorted = pick(A, 2) or boom()?
  assert shorted
  let combined = if pick(A, 2) and pick(A, 1) { "yes" } else { "no" }
  assert combined == "yes"
  let skipped = pick(B, 2) and boom()?
  assert !skipped
}

test test_lazy_boolean_values_decide_both_sides {
  let a = false or true
  let b = true and false
  let c = 1 == 2 or 2 == 2
  let d = 1 == 1 and 2 == 1
  assert a
  assert !b
  assert c
  assert !d
  let both = pick(A, 1) and pick(A, 2)
  let either = pick(B, 1) or pick(A, 1)
  let neither = pick(B, 1) or pick(B, 2)
  assert both
  assert either
  assert !neither
  let as_list = [false or true, true and false, pick(A, 1), pick(B, 1)]
  assert as_list == [true, false, true, false]
}
