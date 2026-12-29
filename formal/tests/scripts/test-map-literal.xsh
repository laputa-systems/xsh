# Generated from Xsh.Maps.Literal; do not edit the observations by hand.
test test_lean_map_literal_key_value_order {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k1"]; "é" }]: { trace += ["v1"]; 90 },
      [{ trace += ["k2"]; "a" }]: { trace += ["v2"]; 12 },
      [{ trace += ["k3"]; "z" }]: { trace += ["v3"]; 13 }
    }
  }
  assert outcome == Ok(())
  assert held.keys() == ["a", "z", "é"]
  let expected: List[Int?] = [12, 13, 90]
  assert held.values() == expected
  assert trace == ["k1", "v1", "k2", "v2", "k3", "v3"]
}

test test_lean_map_literal_duplicate_entry {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k4"]; "a" }]: { trace += ["v4"]; 10 },
      [{ trace += ["k5"]; "a" }]: { trace += ["v5"]; 11 }
    }
  }
  assert outcome == Ok(())
  assert held.keys() == ["a"]
  let expected: List[Int?] = [11]
  assert held.values() == expected
  assert trace == ["k4", "v4", "k5", "v5"]
}

test test_lean_map_literal_spread_replaces_entry {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k6"]; "a" }]: { trace += ["v6"]; 10 },
      [{ trace += ["k7"]; "é" }]: { trace += ["v7"]; 12 },
      ...{ trace += ["s8"]; {["a"]: 20, ["z"]: 21} }
    }
  }
  assert outcome == Ok(())
  assert held.keys() == ["a", "z", "é"]
  let expected: List[Int?] = [20, 21, 12]
  assert held.values() == expected
  assert trace == ["k6", "v6", "k7", "v7", "s8"]
}

test test_lean_map_literal_entry_replaces_spread {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += ["s9"]; {["a"]: 31, ["é"]: 32} },
      [{ trace += ["k10"]; "a" }]: { trace += ["v10"]; 33 }
    }
  }
  assert outcome == Ok(())
  assert held.keys() == ["a", "é"]
  let expected: List[Int?] = [33, 32]
  assert held.values() == expected
  assert trace == ["s9", "k10", "v10"]
}

test test_lean_map_literal_null_is_present {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k11"]; "a" }]: { trace += ["v11"]; 40 },
      ...{ trace += ["s12"]; {["a"]: null} },
      [{ trace += ["k13"]; "z" }]: { trace += ["v13"]; 41 }
    }
  }
  assert outcome == Ok(())
  assert held.keys() == ["a", "z"]
  let expected: List[Int?] = [null, 41]
  assert held.values() == expected
  assert trace == ["k11", "v11", "s12", "k13", "v13"]
}

test test_lean_map_literal_key_failure {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k14"]; "a" }]: { trace += ["v14"]; 50 },
      [{ trace += ["k15"]; assert false, "map literal failure k15"; "a" }]: { trace += ["v15"]; 51 },
      [{ trace += ["k16"]; "é" }]: { trace += ["v16"]; 52 }
    }
  }
  if let Err(failure) = outcome {
    assert "map literal failure k15" in failure.message
  } else { assert false, "expected map construction failure" }
  assert held == sentinel
  assert trace == ["k14", "v14", "k15"]
}

test test_lean_map_literal_value_failure {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k17"]; "a" }]: { trace += ["v17"]; 60 },
      [{ trace += ["k18"]; "z" }]: { trace += ["v18"]; assert false, "map literal failure v18"; 0 },
      ...{ trace += ["s19"]; {["é"]: 61} }
    }
  }
  if let Err(failure) = outcome {
    assert "map literal failure v18" in failure.message
  } else { assert false, "expected map construction failure" }
  assert held == sentinel
  assert trace == ["k17", "v17", "k18", "v18"]
}

test test_lean_map_literal_spread_failure {
  var trace = []
  let sentinel: Map[Int?] = {z: 999}
  var held = sentinel
  let outcome: Result[Unit] = try {
    held = {
      [{ trace += ["k20"]; "a" }]: { trace += ["v20"]; 70 },
      ...{ trace += ["s21"]; assert false, "map literal failure s21"; {a: 0} },
      [{ trace += ["k22"]; "z" }]: { trace += ["v22"]; 71 }
    }
  }
  if let Err(failure) = outcome {
    assert "map literal failure s21" in failure.message
  } else { assert false, "expected map construction failure" }
  assert held == sentinel
  assert trace == ["k20", "v20", "s21"]
}
