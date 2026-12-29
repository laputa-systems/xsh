error Fault = Missing(path: Str) : NotFound | Denied(path: Str) | Slow

type Report = {fault: Fault}

pure by_pattern(fault: Fault) -> Result[Int, Fault] {
  if let .Missing {path} = fault { return Err(if path == "" { .Slow() } else { fault }) }
  Ok(1)
}

pure by_test(fault: Fault) -> Result[Int, Fault] {
  return Err(fault) when fault is .Slow
  Ok(2)
}

pure by_facet(fault: Fault) -> Result[Int, Fault] {
  return Err(fault) when fault is NotFound
  Ok(3)
}

pure by_guard(fault: Fault) -> Result[Int, Fault] {
  guard fault is .Denied else { return Ok(4) }
  Err(fault)
}

pure by_field(report: Report) -> Result[Int, Fault] {
  if let .Denied = report.fault { return Err(report.fault) }
  Ok(5)
}

pure by_literal(fault: Fault) -> Result[Int, Fault] {
  if let .Denied {path: "/a"} = fault { return Err(fault) }
  Ok(6)
}

pure after_a_write(fault: Fault) -> Result[Int, Fault] {
  var current = fault
  if let .Missing {path} = current {
    current = .Denied(path:)
    return Err(current)
  }

  Ok(7)
}

let missing = Fault.Missing(path: "/m")
let denied = Fault.Denied(path: "/a")
let other = Fault.Denied(path: "/b")

test test_a_tested_error_keeps_its_value {
  assert by_pattern(missing) == Err(missing)
  assert by_pattern(denied) == Ok(1)
  assert by_test(.Slow()) == Err(Fault.Slow())
  assert by_test(missing) == Ok(2)
  assert by_facet(missing) == Err(missing)
  assert by_facet(denied) == Ok(3)
  assert by_guard(denied) == Err(denied)
  assert by_guard(missing) == Ok(4)
  assert by_field({fault: denied}) == Err(denied)
  assert by_field({fault: missing}) == Ok(5)
}

test test_a_refusing_field_pattern_names_no_variant {
  assert by_literal(denied) == Err(denied)
  assert by_literal(other) == Ok(6)
}

test test_a_write_ends_what_the_test_said {
  assert after_a_write(missing) == Err(Fault.Denied(path: "/m"))
  assert after_a_write(denied) == Ok(7)
}
