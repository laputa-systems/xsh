# Generated from Xsh.Lists.Splice; do not edit the observations by hand.
test test_lean_list_splice_written_order {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [10]; 1 },
      @{ trace += [20]; [2, 3] },
      { trace += [30]; 4 }
    ]
  }
  assert outcome == Ok(())
  assert held == [1, 2, 3, 4]
  assert trace == [10, 20, 30]
}

test test_lean_list_splice_empty_splice {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [1]; 7 },
      @{ trace += [2]; let items = []; items },
      { trace += [3]; 8 }
    ]
  }
  assert outcome == Ok(())
  assert held == [7, 8]
  assert trace == [1, 2, 3]
}

test test_lean_list_splice_duplicates {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [11]; 4 },
      @{ trace += [12]; [4, 9, 4] }
    ]
  }
  assert outcome == Ok(())
  assert held == [4, 4, 9, 4]
  assert trace == [11, 12]
}

test test_lean_list_splice_nested_element {
  var trace = []
  var held = [[999]]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [4]; [5, 6] },
      @{ trace += [5]; [[7], [8, 9]] }
    ]
  }
  assert outcome == Ok(())
  assert held == [[5, 6], [7], [8, 9]]
  assert trace == [4, 5]
}

test test_lean_list_splice_element_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [31]; 1 },
      { trace += [32]; assert false, "splice witness failure 90"; 0 },
      @{ trace += [33]; [3] }
    ]
  }
  if let Err(failure) = outcome {
    assert "splice witness failure 90" in failure.message
  } else { assert false, "expected list construction failure" }
  assert held == [999]
  assert trace == [31, 32]
}

test test_lean_list_splice_splice_failure {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      @{ trace += [41]; [1, 2] },
      @{ trace += [42]; assert false, "splice witness failure 91"; [0] },
      { trace += [43]; 3 }
    ]
  }
  if let Err(failure) = outcome {
    assert "splice witness failure 91" in failure.message
  } else { assert false, "expected list construction failure" }
  assert held == [999]
  assert trace == [41, 42]
}

test test_lean_list_splice_failed_after_splice {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      @{ trace += [51]; [1, 2] },
      { trace += [52]; assert false, "splice witness failure 92"; 0 },
      { trace += [53]; 3 }
    ]
  }
  if let Err(failure) = outcome {
    assert "splice witness failure 92" in failure.message
  } else { assert false, "expected list construction failure" }
  assert held == [999]
  assert trace == [51, 52]
}

test test_lean_list_splice_hoisting_witness {
  var trace = []
  var held = [999]
  let outcome: Result[Unit] = try {
    held = [
      { trace += [61]; 1 },
      @{ trace += [62]; [2] }
    ]
  }
  assert outcome == Ok(())
  assert held == [1, 2]
  assert trace == [61, 62]
}
