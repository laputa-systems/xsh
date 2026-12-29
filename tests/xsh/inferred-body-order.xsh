# Functions with inferred parameters keep the evaluation order of annotated
# ones, whether an operand is read where it is used or held for later.
proc inferred_steps(flag) -> Result[Str] {
  var n = 1
  let sum = n + (if flag {
    n += 10
    n
  } else { 0 })
  let parts = [
    n,
    if flag {
      n += 10
      n
    } else {
      0
    },
    n,
  ]
  if n > 5 and parts.len() == 3 { n += 1 }
  let row = {count: n, first: parts[0]}
  Ok(f"{sum} {parts[0]} {parts[1]} {parts[2]} {row.count} {row.first} {-n} {n in [1, 22]}")
}

proc annotated_steps(flag: Bool) -> Result[Str] {
  var n = 1
  let sum = n + (if flag {
    n += 10
    n
  } else { 0 })
  let parts = [
    n,
    if flag {
      n += 10
      n
    } else {
      0
    },
    n,
  ]
  if n > 5 and parts.len() == 3 { n += 1 }
  let row = {count: n, first: parts[0]}
  Ok(f"{sum} {parts[0]} {parts[1]} {parts[2]} {row.count} {row.first} {-n} {n in [1, 22]}")
}

test test_inferred_bodies_read_operands_in_order {
  assert inferred_steps(true)? == "12 11 21 21 22 11 -22 true"
  assert inferred_steps(true)? == annotated_steps(true)?
  assert inferred_steps(false)? == annotated_steps(false)?
}

pure total(values) {
  var sum = 0
  for value in values { sum += value }
  sum
}

pure nulls(values) {
  var count = 0
  for value in values {
    if value == null { count += 1 } else { count += 0 }
  }

  count
}

pure extended(values, last) {
  var out = values
  for _ in range(3) { out = out + [last] }
  out
}

pure swapped(pair) {
  var left = pair[0]
  var right = pair[1]
  let kept = left
  left = right
  right = kept
  [left, right]
}

test test_inferred_loops_fold_their_items {
  let numbers: List[Int?] = [1, null, 3, null]
  let words = ["a", "b"]
  assert total([1, 2, 3]) == 6
  assert total([]) == 0
  assert nulls(numbers) == 2
  assert nulls(["a"]) == 0
  assert extended(words, "c") == ["a", "b", "c", "c", "c"]
  assert words == ["a", "b"]
  assert extended([1.5], 2.5).len() == 4
  assert swapped(["x", "y"]) == ["y", "x"]
  assert swapped([1, 2]) == [2, 1]
}

test test_inferred_operands_fail_where_they_are_evaluated { |ctx|
  let output = test.run_script(
    ctx,
    r"""
proc shown(value: Int) [io] -> Int {
  print f"operand {value}"
  value
}
proc quotient(value, divisor) [error, io] {
  var seen = 0
  for step in range(3) {
    seen += value / (divisor - step) + shown(step)
  }
  seen
}
print ${quotient(6, 1)?}
""",
  )
  assert output.status != 0
  assert output.stdout == "operand 0\n", output.stdout
  assert "division by zero" in output.stderr, output.stderr
}
