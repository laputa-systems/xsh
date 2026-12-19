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

pure matched(ids: List[Str], filters: List[Str]) -> List[Str] {
  [id for id in ids if ! [filter for filter in filters if filter in id].is_empty()]
}

test test_a_native_test_follows_its_file_and_new_tests_land_in_one_shard {
  let ids = ["a.xsh::one", "a.xsh::two", "b.xsh::one", "c.xsh::one", "c.xsh::two", "d.xsh::new"]
  let recorded: Map[Int] = {"a.xsh": 9000, "b.xsh": 1000, "c.xsh": 5000}
  let first = matched(ids, shards.native_filters(ids, recorded, shards.Shard(index: 1, count: 2)))
  let second = matched(ids, shards.native_filters(ids, recorded, shards.Shard(index: 2, count: 2)))
  assert shards.check_once(shards.Native, ids, [@first, @second]) is Ok(_)
  assert "a.xsh::one" in first and "a.xsh::two" in first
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
  let started = json.encode({event: "run_started", run_id: "run", schema: 1, selected: [result[0] for result in results], workers: 4})?
  let finished = [json.encode({event: "case_finished", case_id: result[0], outcome: result[1], duration_ns: 2000000, run_id: "run", worker: 0})? for result in results]
  let scheduled = [json.encode({event: "case_started", case_id: result[0]})? for result in results]
  let status = if results |> any { .[1] == "failed" } { 1 } else { 0 }
  let summary = json.encode({event: "run_finished", selected: results.len(), completed: results.len(), status: status})?
  let lines = [started, @scheduled, @finished, summary]
  (directory / "native-events.jsonl").write_lines(lines)
  directory
}

pure corpus_files() -> List[Str] {
  ["a.xsh", "b.xsh", "c.xsh", "d.xsh", "e.xsh"]
}

# The records of slices 1 to `LINT_SLICES`, which covered `covered[0]` to `covered[LINT_SLICES - 1]` of `corpus`.
pure slice_records(corpus: List[Str], covered: List[List[Str]]) -> List[shards.LintSliceRecord] {
  [
    shards.LintSliceRecord(index: index + 1, count: shards.LINT_SLICES, corpus:, covered: covered[index])
    for index in range(shards.LINT_SLICES)
  ]
}

pure even_slices() -> List[shards.LintSliceRecord] {
  slice_records(corpus_files(), [["a.xsh"], ["b.xsh", "c.xsh"], ["d.xsh"], ["e.xsh"]])
}

proc write_slices(directory: Path, records: List[shards.LintSliceRecord]) [fs, error] {
  let slices = directory / shards.LINT_SLICE_DIRECTORY
  slices.mkdir()
  for record in records {
    json.write(slices / f"{record.index}of{record.count}.json", record)
  }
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
  let slices = even_slices()
  write_slices(first, slices[..2])
  write_slices(second, slices[2..])
  assert shards.verify(shards.Rust, plan, [first, second]) is Ok(_)
  let one = write_native_job(ctx, "native-1", 1, 2, [["x.xsh::one", "passed"], ["x.xsh::two", "skipped"]])?
  let two = write_native_job(ctx, "native-2", 2, 2, [["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [one, two]) is Ok(_)
}

test test_native_receipts_must_match_the_weighted_shard_plan [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let weighted_timings: Map[Int] = {"x.xsh": 1, "y.xsh": 50}
  let x = [["x.xsh::one", "passed"], ["x.xsh::two", "skipped"]]
  let y = [["y.xsh::one", "passed"]]
  let one = write_native_job(ctx, "planned-1", 1, 2, y)?
  let two = write_native_job(ctx, "planned-2", 2, 2, x)?
  assert shards.verify(shards.Native, plan, [two, one], native_timings: weighted_timings) is Ok(_)

  let swapped_one = write_native_job(ctx, "swapped-1", 1, 2, x)?
  let swapped_two = write_native_job(ctx, "swapped-2", 2, 2, y)?
  if let Err(shards.ShardError.BadShape {detail}) = shards.verify(shards.Native, plan, [swapped_one, swapped_two], native_timings: weighted_timings) {
    assert detail == "native shard 1 ran x.xsh::one, which belongs to shard 2"
  } else {
    test.fail("two complete, disjoint receipts passed in the wrong shards")
  }
}

test test_a_missing_job_a_repeated_unit_or_a_failed_test_fails_the_suite [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let first = write_rust_job(ctx, "rust-1", 1, 2, ["a", "b"])?
  let second = write_rust_job(ctx, "rust-2", 2, 2, ["b", "c"])?
  write_slices(first, even_slices())
  assert shards.verify(shards.Rust, plan, [first]) is Err(_)
  assert shards.verify(shards.Rust, plan, [first, second]) is Err(_)
  let lone = write_rust_job(ctx, "rust-lone", 2, 2, ["a", "b", "c"])?
  write_slices(lone, even_slices())
  assert shards.verify(shards.Rust, plan, [lone]) is Err(_)
  let whole = write_rust_job(ctx, "rust-whole", 1, 1, ["a", "b", "c"])?
  assert shards.verify(shards.Rust, plan, [whole]) is Err(_), "a job that kept no slice records passed"
  write_slices(whole, even_slices()[..3])
  assert shards.verify(shards.Rust, plan, [whole]) is Err(_), "a missing slice passed"
  write_slices(whole, even_slices())
  assert shards.verify(shards.Rust, plan, [whole]) is Ok(_)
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
  let held = "lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus"
  assert shards.check_split([held], ["other::one"]) is Ok(_)
  assert shards.check_split([held, "other::one"], ["other::two"]) is Err(_)
  assert shards.check_split([held], [held, "other::one"]) is Err(_)
}

test test_the_lint_slices_pass_when_together_they_cover_the_corpus_once {
  assert shards.check_lint_slices(even_slices()) is Ok(_)
  assert shards.lint_slice_units().len() == shards.LINT_SLICES
  assert shards.lint_slice_units().to_set().len() == shards.LINT_SLICES
  for unit in shards.lint_slice_units() {
    assert unit.starts_with(shards.SPLIT_FOCUSED), unit
  }
}

test test_a_lint_slice_that_misses_repeats_or_invents_a_file_is_named {
  let corpus = corpus_files()
  let missed = slice_records(corpus, [["a.xsh"], ["b.xsh", "c.xsh"], ["d.xsh"], []])
  if let Err(shards.ShardError.Uncovered {unit, ..}) = shards.check_lint_slices(missed) {
    assert unit == "e.xsh"
  } else {
    test.fail("a corpus file that no slice covered passed")
  }
  let repeated = slice_records(corpus, [["a.xsh", "b.xsh"], ["b.xsh", "c.xsh"], ["d.xsh"], ["e.xsh"]])
  if let Err(shards.ShardError.Repeated {unit, ..}) = shards.check_lint_slices(repeated) {
    assert unit == "b.xsh"
  } else {
    test.fail("a corpus file that two slices covered passed")
  }
  let invented = slice_records(corpus, [["a.xsh"], ["b.xsh", "c.xsh"], ["d.xsh"], ["e.xsh", "z.xsh"]])
  if let Err(shards.ShardError.Unplanned {unit, ..}) = shards.check_lint_slices(invented) {
    assert unit == "z.xsh"
  } else {
    test.fail("a covered file outside the corpus passed")
  }
}

test test_a_new_corpus_file_lands_in_exactly_one_lint_slice {
  let grown = [@corpus_files(), "new.xsh"]
  let once = slice_records(grown, [["a.xsh"], ["b.xsh", "c.xsh"], ["d.xsh", "new.xsh"], ["e.xsh"]])
  assert shards.check_lint_slices(once) is Ok(_)
  let none = slice_records(grown, [["a.xsh"], ["b.xsh", "c.xsh"], ["d.xsh"], ["e.xsh"]])
  assert shards.check_lint_slices(none) is Err(shards.ShardError.Uncovered {unit: "new.xsh", ..})
  let twice = slice_records(grown, [["a.xsh", "new.xsh"], ["b.xsh", "c.xsh"], ["d.xsh", "new.xsh"], ["e.xsh"]])
  assert shards.check_lint_slices(twice) is Err(shards.ShardError.Repeated {unit: "new.xsh", ..})
}

test test_lint_slices_that_are_missing_or_disagree_about_the_corpus_fail {
  let slices = even_slices()
  assert shards.check_lint_slices([]) is Err(_)
  assert shards.check_lint_slices(slices[..3]) is Err(_)
  assert shards.check_lint_slices([@slices, slices[0]]) is Err(_)
  let empty = slice_records([], [[], [], [], []])
  assert shards.check_lint_slices(empty) is Err(_)
  let other = [
    slices[0],
    slices[1],
    slices[2],
    shards.LintSliceRecord(index: 4, count: shards.LINT_SLICES, corpus: ["a.xsh", "b.xsh", "c.xsh", "d.xsh"], covered: ["e.xsh"]),
  ]
  assert shards.check_lint_slices(other) is Err(_)
  let wrong_count = [
    slices[0],
    slices[1],
    slices[2],
    shards.LintSliceRecord(index: 4, count: shards.LINT_SLICES + 1, corpus: corpus_files(), covered: ["e.xsh"]),
  ]
  assert shards.check_lint_slices(wrong_count) is Err(_)
}

test test_native_shard_rejects_incomplete_and_unknown_lifecycle_rows [fs, error] { |ctx|
  let plan = write_plan(ctx)?
  let job = write_native_job(ctx, "native-lifecycle", 1, 1, [["x.xsh::one", "passed"], ["x.xsh::two", "skipped"], ["y.xsh::one", "passed"]])?
  assert shards.verify(shards.Native, plan, [job]) is Ok(_)
  let log = job / "native-events.jsonl"
  let lines = log.read_lines()?.collect()
  let last = lines.len() - 1
  for bad in [
    lines[..last],
    lines[1..],
    [@lines[..last], "{\"event\":\"undocumented\"}", lines[last]],
    [@lines, lines[last]],
    [@lines[..last], "{\"event\":\"run_finished\",\"selected\":3,\"completed\":3,\"status\":1}"],
    [@lines[..last], "{\"event\":\"run_finished\",\"selected\":3,\"completed\":2,\"status\":0}"],
  ] {
    log.write_lines(bad)
    assert shards.verify(shards.Native, plan, [job]) is Err(_), bad.join("\n")
  }
}
