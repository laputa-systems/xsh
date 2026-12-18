use ci_shards as shards

pure units(count: Int) -> List[Str] {
  [f"unit-{index}" for index in range(count)]
}

pure timings(count: Int) -> Map[Int] {
  {[f"unit-{index}"]: (index * 37 % 101 + 1) * 1000 for index in range(count)}
}

pure flatten(parts: List[List[Str]]) -> List[Str] {
  collect {
    for part in parts {
      yield @part
    }
  }
}

pure load(part: List[Str], recorded: Map[Int]) -> Int {
  part |> map { |unit| recorded.get(unit) ?? 0 } |> sum()
}

test test_shard_names_are_one_based_index_over_count {
  assert shards.parse_shard("2/3")? == shards.Shard(index: 2, count: 3)
  for text in ["", "1", "0/3", "4/3", "a/3", "1/0", "1/2/3", "-1/2"] {
    assert shards.parse_shard(text) is Err(_), text
  }
}

test test_the_shards_cover_every_unit_exactly_once {
  for count in [1, 2, 3, 5, 8] {
    let all = units(40)
    let parts = shards.partition(all, timings(40), count)
    assert parts.len() == count
    assert shards.check_once(shards.Rust, all, flatten(parts)) is Ok(_)
  }
}

test test_the_partition_does_not_depend_on_the_order_of_the_units {
  let all = units(30)
  let reversed = [all[29 - index] for index in range(30)]
  assert shards.partition(all, timings(30), 4) == shards.partition(reversed, timings(30), 4)
}

test test_equal_weights_pack_in_name_order_whatever_the_input_order {
  let all = units(12)
  let reversed = [all[11 - index] for index in range(12)]
  let ties: Map[Int] = {"unit-3": 5000, "unit-9": 5000}
  assert shards.partition(all, {}, 5) == shards.partition(reversed, {}, 5)
  assert shards.partition(all, ties, 3) == shards.partition(reversed, ties, 3)
}

test test_the_heaviest_unit_gets_a_shard_of_its_own {
  let recorded: Map[Int] = {big: 500000, a: 1000, b: 2000, c: 3000}
  let parts = shards.partition(["a", "big", "c", "b"], recorded, 2)
  assert parts[0] == ["big"]
  assert parts[1] == ["a", "b", "c"]
}

test test_the_slowest_shard_is_within_one_unit_of_the_mean {
  let all = units(200)
  let recorded = timings(200)
  let parts = shards.partition(all, recorded, 7)
  let loads = [load(part, recorded) for part in parts]
  let heaviest = recorded.values() |> sort-by(desc: true) . |> take(1)
  let mean = (loads |> sum()) / 7
  assert (loads |> sort-by(desc: true) .)[0] <= mean + heaviest[0]
}

test test_units_without_records_weigh_the_median_and_none_at_all_means_equal_counts {
  let all = units(10)
  let parts = shards.partition(all, {}, 3)
  assert ([part.len() for part in parts] |> sort()) == [3, 3, 4]
  let partial = shards.partition(["x", "y", "z", "w"], {x: 4000, y: 4000}, 2)
  assert [part.len() for part in partial] == [2, 2]
}

test test_a_new_unit_lands_in_exactly_one_shard {
  let all = units(25)
  let recorded = timings(25)
  for count in [2, 3, 4] {
    let parts = shards.partition([@all, "brand-new"], recorded, count)
    let holders = [part for part in parts if "brand-new" in part]
    assert holders.len() == 1
    assert shards.check_once(shards.Native, [@all, "brand-new"], flatten(parts)) is Ok(_)
  }
}

test test_a_native_test_follows_its_file_and_new_tests_land_in_one_shard {
  let ids = ["a.xsh::one", "a.xsh::two", "b.xsh::one", "c.xsh::one", "c.xsh::two", "d.xsh::new"]
  let recorded: Map[Int] = {"a.xsh": 9000, "b.xsh": 1000, "c.xsh": 5000}
  let first = shards.native_selection(ids, recorded, shards.Shard(index: 1, count: 2))
  let second = shards.native_selection(ids, recorded, shards.Shard(index: 2, count: 2))
  assert shards.check_once(shards.Native, ids, first + second) is Ok(_)
  assert "a.xsh::one" in first and "a.xsh::two" in first
  assert [id for id in ids if id in first and id in second].is_empty()
  assert [id for id in second if shards.native_file(id) == "c.xsh"].len() in [0, 2]
}

test test_a_missing_repeated_or_unplanned_unit_is_named {
  let planned = ["a", "b", "c"]
  if let Err(shards.ShardError.Uncovered {unit, ..}) = shards.check_once(shards.Rust, planned, ["a", "b"]) {
    assert unit == "c"
  } else {
    test.fail("a unit that never ran passed")
  }
  if let Err(shards.ShardError.Repeated {unit, ..}) = shards.check_once(shards.Rust, planned, ["a", "b", "c", "b"]) {
    assert unit == "b"
  } else {
    test.fail("a unit that ran twice passed")
  }
  if let Err(shards.ShardError.Unplanned {unit, ..}) = shards.check_once(shards.Native, planned, ["a", "b", "c", "d"]) {
    assert unit == "d"
  } else {
    test.fail("an unplanned unit passed")
  }
}

proc write_job(ctx: TestContext, name: Str, suite: Str, index: Int, count: Int) [fs, error] -> Result[Path, Error] {
  let directory = test.temp_dir(ctx, name:)?
  json.write(directory / "shard.json", {suite: suite, index: index, count: count})
  directory
}

proc write_rust_job(ctx: TestContext, name: Str, index: Int, count: Int, planned: List[Str]) [fs, error] -> Result[Path, Error] {
  let directory = write_job(ctx, name, "rust", index, count)?
  json.write(directory / "rust-units.json", [{unit: unit, ms: 5} for unit in planned])
  directory
}

proc write_native_job(ctx: TestContext, name: Str, index: Int, count: Int, results: List[List[Str]]) [fs, error] -> Result[Path, Error] {
  let directory = write_job(ctx, name, "native", index, count)?
  let ids = [result[0] for result in results]
  let passed = [result for result in results if result[1] == "passed"].len()
  let skipped = [result for result in results if result[1] == "skipped"].len()
  let failed = results.len() - passed - skipped
  let status = if failed > 0 { 1 } else { 0 }
  let common: Map[Any] = {schema: 1, run_id: name}
  let rows: List[Map[Any]] = collect {
    yield {...common, event: "run_started", selected: ids, workers: 1}
    for result in results {
      let id = result[0]
      let outcome = result[1]
      let reason = match outcome {
        "passed" => null
        "skipped" => {kind: "test_skip", detail: "host setup not available"}
        else => {kind: "test_failure", detail: "assertion failed"}
      }
      yield {...common, event: "case_started", case_id: id, worker: 0, start_offset_ns: 0}
      yield {...common, event: "case_finished", case_id: id, outcome: outcome, reason: reason, duration_ns: 2000000}
    }
    yield {...common, event: "run_finished", status: status, reason: null, selected: ids.len(), completed: ids.len(),
      counts: {passed: passed, skipped: skipped, failed: failed, timed_out: 0, cancelled: 0, not_executed: 0}, duration_ns: 8000000}
  }
  (directory / "native-events.jsonl").write_lines([json.encode(row)? for row in rows])
  json.write(directory / "native-exit.json", status)
  directory
}

proc write_plan(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  let directory = test.temp_dir(ctx, name: "plan")?
  json.write(directory / "rust-units.json", ["a", "b", "c"])
  json.write(directory / "native-ids.json", ["x.xsh::one", "x.xsh::two", "y.xsh::one"])
  directory
}

test test_the_jobs_of_a_suite_pass_when_together_they_ran_the_plan_once [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let first = write_rust_job(ctx, "rust-1", 1, 2, ["a"])?
  let second = write_rust_job(ctx, "rust-2", 2, 2, ["b", "c"])?
  assert shards.verify(shards.Rust, plan, [first, second]) is Ok(_)
  let one = write_native_job(ctx, "native-1", 1, 2, [["x.xsh::one", "passed"], ["x.xsh::two", "skipped"]])?
  let two = write_native_job(ctx, "native-2", 2, 2, [["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [one, two]) is Ok(_)
}

test test_a_missing_job_a_repeated_unit_or_a_failed_test_fails_the_suite [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let first = write_rust_job(ctx, "rust-1", 1, 2, ["a", "b"])?
  let second = write_rust_job(ctx, "rust-2", 2, 2, ["b", "c"])?
  assert shards.verify(shards.Rust, plan, [first]) is Err(_)
  assert shards.verify(shards.Rust, plan, [first, second]) is Err(_)
  let lone = write_rust_job(ctx, "rust-lone", 2, 2, ["a", "b", "c"])?
  assert shards.verify(shards.Rust, plan, [lone]) is Err(_)
  let failed = write_native_job(ctx, "native-all", 1, 1, [["x.xsh::one", "passed"], ["x.xsh::two", "failed"], ["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [failed]) is Err(_)
  let short = write_native_job(ctx, "native-short", 1, 1, [["x.xsh::one", "passed"], ["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [short]) is Err(_)
}

test test_recorded_times_sum_the_cases_of_each_native_file [fs, error] { |ctx|
  let rust = write_rust_job(ctx, "rust-1", 1, 1, ["a", "b"])?
  let native = write_native_job(ctx, "native-1", 1, 1, [["x.xsh::one", "passed"], ["x.xsh::two", "passed"], ["y.xsh::one", "passed"]])?
  let times = shards.recorded_times([rust, native])?
  assert times.rust["a"] == 5 and times.rust["b"] == 5
  assert times.native["x.xsh"] == 5 and times.native["y.xsh"] == 3
}

test test_the_split_binary_runs_each_test_in_exactly_one_half {
  let held = "lint_format_invariance::layout"
  assert shards.check_split([held], ["other::one"]) is Ok(_)
  assert shards.check_split([held, "other::one"], ["other::two"]) is Err(_)
  assert shards.check_split([held], [held, "other::one"]) is Err(_)
}

test test_native_shard_verification_rejects_unproven_process_and_ledger_results [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let one = write_native_job(ctx, "native-proof-1", 1, 2, [["x.xsh::one", "passed"], ["x.xsh::two", "skipped"]])?
  let two = write_native_job(ctx, "native-proof-2", 2, 2, [["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [one, two]) is Ok(_)
  let status = two / "native-exit.json"
  status.remove()
  assert shards.verify(shards.Native, plan, [one, two]) is Err(_)
  json.write(status, 1)
  assert shards.verify(shards.Native, plan, [one, two]) is Err(_)
  json.write(status, 0)
  let events = two / "native-events.jsonl"
  let valid = events.read_lines()?
  events.write_lines(valid[..3])
  assert shards.verify(shards.Native, plan, [one, two]) is Err(_)
  events.write_lines([valid[0], valid[1], valid[2], valid[2], valid[3]])
  assert shards.verify(shards.Native, plan, [one, two]) is Err(_)
  let wrong = write_native_job(ctx, "native-wrong-roster", 2, 2, [["wrong.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [one, wrong]) is Err(_)
  let failed = write_native_job(ctx, "native-failed-ledger", 2, 2, [["y.xsh::one", "failed"]])?
  json.write(failed / "native-exit.json", 0)
  assert shards.verify(shards.Native, plan, [one, failed]) is Err(_)
}
