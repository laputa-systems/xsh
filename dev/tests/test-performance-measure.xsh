use performance.measure

test test_launch_captures_output_status_and_exact_environment { |ctx|
  let scratch = ctx.temp_root
  let launched = env ({MEASURE_DROPPED: "present"}) {
    measure.launch(
      ["sh", "-c", r"""pwd; echo "$KEPT/${MEASURE_DROPPED-unset}"; echo warn >&2; exit 3"""],
      scratch,
      {KEPT: "kept"},
      ["MEASURE_DROPPED"],
      10s,
      scratch,
    )?
  }?
  assert launched.status == 3
  assert launched.stdout == bytes.from_text(f"{scratch}\nkept/unset\n")
  assert launched.stderr == b"warn\n"
  assert launched.wall_ns > 0
  assert ! fp"{scratch}/launch".exists()?
}

test test_launch_times_out { |ctx|
  let scratch = ctx.temp_root
  let outcome = try { measure.launch(["sleep", "5"], scratch, {}, [], 1s, scratch)? }
  assert outcome is Err(_)
}

test test_median_and_describe {
  assert measure.median([3, 1, 2])? == 2.0
  assert measure.median([4, 1, 3, 2])? == 2.5
  assert measure.median([]) is Err(_)
  let described = measure.describe([5, 1, 9])?
  assert described.median == 5.0 and described.min == 1.0 and described.max == 9.0
}

test test_entries_and_write_json { |ctx|
  let scratch = ctx.temp_root
  assert measure.entries(fp"{scratch}/missing")?.is_empty()
  measure.write_json(fp"{scratch}/out.json", {b: 1, a: [true]})
  assert fp"{scratch}/out.json".read_text()? == "{\n  \"a\": [\n    true\n  ],\n  \"b\": 1\n}\n"
  let found = measure.entries(scratch)?
  assert found.keys() == ["out.json"]
  assert found["out.json"].size == 36
  assert measure.sha256_file(fp"{scratch}/out.json")? == hash.sha256(fp"{scratch}/out.json".read_bytes()?).hex()
}
