# Generated from Xsh.Records.Update; do not edit the observations by hand.
test test_lean_record_update_nested_sibling {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      build.jobs: { trace += [41]; 1 }
    }
  }
  assert outcome == Ok(())
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":1},\"name\":\"original\"}"
  assert trace == [90, 41]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_ordered_disjoint {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      build.jobs: { trace += [41]; 1 },
      build.flags.debug: { trace += [73]; true }
    }
  }
  assert outcome == Ok(())
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":true,\"optimize\":true},\"jobs\":1},\"name\":\"original\"}"
  assert trace == [90, 41, 73]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_reverse_disjoint {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      build.flags.debug: { trace += [73]; true },
      build.jobs: { trace += [41]; 1 }
    }
  }
  assert outcome == Ok(())
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":true,\"optimize\":true},\"jobs\":1},\"name\":\"original\"}"
  assert trace == [90, 73, 41]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_nested_disjoint {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      build.flags.debug: { trace += [11]; true },
      build.flags.optimize: { trace += [22]; false },
      name: { trace += [33]; "renamed" }
    }
  }
  assert outcome == Ok(())
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":true,\"optimize\":false},\"jobs\":0},\"name\":\"renamed\"}"
  assert trace == [90, 11, 22, 33]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_replacement_failure {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      build.jobs: { trace += [41]; 1 },
      build.flags.debug: { trace += [73]; assert false, "record update witness failure 7"; false },
      name: { trace += [99]; "later" }
    }
  }
  if let Err(failure) = outcome {
    assert "record update witness failure 7" in failure.message
  } else { assert false, "expected record update failure" }
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert trace == [90, 41, 73]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_base_failure {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; if trace.len() == 1 { assert false, "record update witness failure 8" }; source },
      build.jobs: { trace += [41]; 1 }
    }
  }
  if let Err(failure) = outcome {
    assert "record update witness failure 8" in failure.message
  } else { assert false, "expected record update failure" }
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert trace == [90]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
}

test test_lean_record_update_snapshot_and_live_source {
  var trace = []
  var source = {build: {jobs: 0, flags: {debug: false, optimize: true}}, name: "original"}
  let alias = source
  var held = source
  let outcome: Result[Unit] = try {
    held = {
      ...{ trace += [90]; source },
      name: { trace += [11]; source = {build: {jobs: 0, flags: {debug: true, optimize: false}}, name: "changed"}; "renamed" },
      build.flags.optimize: { trace += [22]; source.build.flags.debug }
    }
  }
  assert outcome == Ok(())
  assert json.encode(held)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"renamed\"}"
  assert trace == [90, 11, 22]
  assert json.encode(alias)? == "{\"build\":{\"flags\":{\"debug\":false,\"optimize\":true},\"jobs\":0},\"name\":\"original\"}"
  assert json.encode(source)? == "{\"build\":{\"flags\":{\"debug\":true,\"optimize\":false},\"jobs\":0},\"name\":\"changed\"}"
}
