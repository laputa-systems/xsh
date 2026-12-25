type Box = {n: Int}

pure early_return(fill: Bool) -> Box {
  var x: Box? = null
  if fill {
    x = {n: 1}
  }

  if x == null {
    let empty = Box(0)
    return empty
  }

  x
}

proc assigned_in_a_block(fill: Bool) [fs, error] -> Result[Box] {
  var x: Box? = null
  if fill {
    tempdir scratch {
      x = {n: if scratch.exists() { 1 } else { 2 }}
    }?
  }

  if x == null {
    let empty = Box(0)
    return Ok(empty)
  }

  x
}

pure larger_in_map(attempt: Int?, seen: Int) -> Map[Int] {
  var m: Map[Int] = {}
  if attempt != null {
    m = m.set("a", if attempt > seen { attempt } else { seen })
  }

  m
}

pure from_branches(attempt: Int?, seen: Int) -> Int {
  let absent = 0
  if attempt != null {
    let first = if seen > 0 { attempt } else { seen }
    let second = if seen > 0 { seen } else { attempt }
    let third = {
      let _ = seen
      attempt
    }
    return first * 100 + second * 10 + third
  }

  absent
}

pure lookup(value: Any, name: Str) -> Any {
  if value is Map[Any] and name in value { value[name] } else { null }
}

pure lookup_reassigned(source: Any, name: Str) -> Any {
  var value = source
  value = if value is Map[Any] and name in value { value[name] } else { null }
  value
}

pure starts_with_one(source: Any) -> Bool {
  var value = source
  while value is List[Int] and value.len() > 1 { value = value[0..1] }
  value is List[Int] and 1 in value and value[0] == 1
}

pure outside_or_missing(value: Any, name: Str) -> Bool {
  !(value is Map[Any]) or name not in value
}

pure present(value: Any, name: Str) -> Bool {
  guard value is Map[Any] else { return false }
  name in value
}

test test_a_type_test_narrows_the_rest_of_its_condition {
  assert lookup({a: 1}, "a").require(Int)? == 1
  assert lookup({a: 1}, "b") == null
  assert lookup([1], "a") == null
  assert lookup_reassigned({a: {a: 2}}, "a").require(Map[Int])?["a"] == 2
  assert lookup_reassigned("a", "a") == null
  assert starts_with_one([1, 2, 3])
  assert !starts_with_one([2, 1])
  assert !starts_with_one("1")
  assert outside_or_missing(1, "a") and outside_or_missing({b: 1}, "a")
  assert !outside_or_missing({a: 1}, "a")
  assert present({a: 1}, "a") and !present({a: 1}, "b") and !present("a", "a")
}

test test_a_record_read_after_an_early_return_is_narrowed {
  assert early_return(true).n == 1
  assert early_return(false).n == 0
  assert assigned_in_a_block(true)?.n == 1
  assert assigned_in_a_block(false)?.n == 0
}

test test_a_narrowed_value_from_a_branch_or_block_has_the_payload_type {
  assert (larger_in_map(3, 1).get("a") ?? 0) == 3
  assert (larger_in_map(3, 7).get("a") ?? 0) == 7
  assert larger_in_map(null, 7).is_empty()
  assert from_branches(3, 1) == 313
  assert from_branches(null, 1) == 0
}
