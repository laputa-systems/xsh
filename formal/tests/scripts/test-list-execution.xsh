# Generated from Xsh.Semantics.ListExecution; do not edit the observations by hand.
test test_lean_list_comprehension_dependent_inner_order {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert true, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert true, "filter failed"; true }
    ]
  }
  assert outcome == Ok(())
  assert held == [11, 22, 33]
  assert trace == ["o", "i:1", "f0:1:1", "f1:1:1", "p:1:1", "f0:1:11", "i:2", "f0:2:2", "f1:2:2", "p:2:2", "f0:2:12", "i:3", "f0:3:3", "f1:3:3", "p:3:3", "f0:3:13"]
}

test test_lean_list_comprehension_empty_outer {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = []; selected }
      for b in { trace += [f"i:{a}"]; assert a != 1, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert true, "filter failed"; true }
    ]
  }
  assert outcome == Ok(())
  assert held == []
  assert trace == ["o"]
}

test test_lean_list_comprehension_reject_all {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert true, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; false }
      if { trace += [f"f1:{a}:{b}"]; assert a != 1, "filter failed"; true }
    ]
  }
  assert outcome == Ok(())
  assert held == []
  assert trace == ["o", "i:1", "f0:1:1", "f0:1:11", "i:2", "f0:2:2", "f0:2:12", "i:3", "f0:3:3", "f0:3:13"]
}

test test_lean_list_comprehension_outer_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert false, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert true, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert true, "filter failed"; true }
    ]
  }
  if let Err(failure) = outcome {
    assert "outer failed" in failure.message
  } else { assert false, "expected comprehension failure" }
  assert held == [999]
  assert trace == ["o"]
}

test test_lean_list_comprehension_inner_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert a != 2, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert true, "filter failed"; true }
    ]
  }
  if let Err(failure) = outcome {
    assert "inner failed" in failure.message
  } else { assert false, "expected comprehension failure" }
  assert held == [999]
  assert trace == ["o", "i:1", "f0:1:1", "f1:1:1", "p:1:1", "f0:1:11", "i:2"]
}

test test_lean_list_comprehension_filter_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert true, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert true, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert a != 2, "filter failed"; true }
    ]
  }
  if let Err(failure) = outcome {
    assert "filter failed" in failure.message
  } else { assert false, "expected comprehension failure" }
  assert held == [999]
  assert trace == ["o", "i:1", "f0:1:1", "f1:1:1", "p:1:1", "f0:1:11", "i:2", "f0:2:2", "f1:2:2"]
}

test test_lean_list_comprehension_projection_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [f"p:{a}:{b}"]; assert a != 2, "projection failed"; a * 10 + b }
      for a in { trace += ["o"]; assert true, "outer failed"; let selected = [1, 2, 3]; selected }
      for b in { trace += [f"i:{a}"]; assert true, "inner failed"; [a, a + 10] }
      if { trace += [f"f0:{a}:{b}"]; a == b }
      if { trace += [f"f1:{a}:{b}"]; assert true, "filter failed"; true }
    ]
  }
  if let Err(failure) = outcome {
    assert "projection failed" in failure.message
  } else { assert false, "expected comprehension failure" }
  assert held == [999]
  assert trace == ["o", "i:1", "f0:1:1", "f1:1:1", "p:1:1", "f0:1:11", "i:2", "f0:2:2", "f1:2:2", "p:2:2"]
}
