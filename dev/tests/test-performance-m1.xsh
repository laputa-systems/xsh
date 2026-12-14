use performance.m1

# The behaviors that `dev/performance/test_m1.py` pinned. The runner test
# replaces Python's patched `execute` with stand-in `xsh` and `xsht`
# executables that log their calls.

const SUMMARY = "sources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\nsources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\n"

const PROGRESS = "sources cached musl a\nsources cached zlib b\n"

const EXPECTED = [["sources cached musl a"], ["sources cached zlib b"]]

const SITE = """{"kind": "function", "name": "fetch", "file": "fetch.xsh", "line": 1, "exclusive_ns": 4, "alloc_bytes": 2, "calls": 1}"""

const STAGE = """{"file": "fetch.xsh", "line": 1, "items": 8, "imbalance": 1.1, "buffered_results": 8}"""

# A stand-in `xsh`: the expected-inventory oracle prints both phases, the
# workload prints the summaries and progress. Each call logs its arguments
# and fresh-source setting.
const FAKE_XSH = r"""#!/bin/sh
dir=$(dirname "$0")
printf '%s cache=%s\n' "$*" "${XSH_PREPARED_CACHE-unset}" >>"$dir/calls"
case "$1" in
  *m1_expected.xsh) printf 'phase sources\nsources cached musl a\nphase crates\nsources cached zlib b\n' ;;
  *) printf 'sources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\nsources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\n'
     printf 'sources cached musl a\nsources cached zlib b\n' >&2 ;;
esac
"""

# A stand-in `xsht profile --quiet --json PATH ...`: the first call writes an
# incomplete report that dropped 17 records, later calls write none.
const FAKE_XSHT = r"""#!/bin/sh
dir=$(dirname "$0")
printf '%s cache=%s\n' "$*" "${XSH_PREPARED_CACHE-unset}" >>"$dir/calls"
if [ ! -e "$dir/reported" ]; then
  : >"$dir/reported"
  printf '%s' '{"format": "xsht-profile/1", "complete": false, "execution_status": 0, "completeness": {"dropped": 17, "opaque_regions": []}, "sites": [], "critical_path": [], "stages": []}' >"$4"
fi
printf 'sources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\nsources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\n'
printf 'sources cached musl a\nsources cached zlib b\n' >&2
"""

proc sample(stdout: Str = SUMMARY, stderr: Str = PROGRESS, status: Int = 0) [] -> m1.Run {
  m1.Run(status:, stdout:, stderr:, seconds: 1.0)
}

# The JSON text of a profile report like the Python test's `report()`.
pure report_text(complete = true, dropped = 0, workers = 4, overlapping = true) -> Str {
  var regions = """{"kind": "parallel-wait", "wall_ns": 5, "count": 1, "overlapping": false}"""
  if workers != 0 {
    regions += f", {{\"kind\": \"parallel-workers\", \"wall_ns\": 9, \"count\": {workers}, \"overlapping\": {overlapping}}}"
  }

  f"{{\"format\": \"xsht-profile/1\", \"complete\": {complete}, \"execution_status\": 0, "
    + f"\"completeness\": {{\"dropped\": {dropped}, \"opaque_regions\": [{regions}]}}, "
    + f"\"sites\": [{SITE}], \"critical_path\": [], \"stages\": [{STAGE}]}}"
}

proc report(complete = true, dropped = 0, workers = 4, overlapping = true) [error] -> Result[Any, Error] {
  json.decode(report_text(complete:, dropped:, workers:, overlapping:))
}

# `report` with `key` replaced by `value` (JSON text), or removed when
# `value` is null, like `report() | {key: value}`.
proc with_key(original: Any, key: Str, value: Str?) [error] -> Result[Any, Error] {
  let source = original.require(Map[Any])?
  var object = {name: item for {key: name, value: item} in source if name != key}
  if value != null {
    object[key] = json.decode(value)?
  }

  let changed: Any = object
  Ok(changed)
}

proc failures(plain: List[m1.Run], profiled: List[m1.Run], reports: List[Any]) [] -> List[Str] {
  m1.evaluate(plain, profiled, reports, EXPECTED)
}

test test_faithful_profile_passes {
  assert failures([sample()], [sample()], [report()?]) == []
}

test test_progress_order_may_differ_between_runs {
  let reordered = "sources cached zlib b\nsources cached musl a\n"
  assert failures([sample()], [sample(stderr: reordered)], [report()?]) == []
}

test test_every_pair_checks_summary_progress_and_report {
  let pairs = [sample(), sample()]
  let changed = SUMMARY.replace("1 cached", with: "12 cached")
  for second in [sample(stdout: changed), sample(stderr: "")] {
    assert ! failures(pairs, [sample(), second], [report()?, report()?]).is_empty()
  }

  assert ! failures(pairs, pairs, [report(complete: false, dropped: 17)?, report()?]).is_empty()
}

test test_runner_keeps_each_report_even_when_the_next_is_missing { |ctx|
  let tools = test.temp_dir(ctx, name: "m1-runner")?
  fp"{tools}/xsh".write(FAKE_XSH, mode: 0o755)
  fp"{tools}/xsht".write(FAKE_XSHT, mode: 0o755)
  let measurement = m1.run_measurement(tools, tools, f"{tools}/xsh", f"{tools}/xsht", "test", 2)?
  let calls = fp"{tools}/calls".read_lines()?
  let profiles = [call for call in calls if call.starts_with("profile ")]
  assert profiles.len() == 2, calls.join("\n")
  assert profiles |> all { .starts_with("profile --quiet --json ") }
  let paths = [call.fields()[3] for call in profiles]
  assert paths[0] != paths[1], paths.join(" ")
  assert measurement.expected == EXPECTED
  let found = m1.evaluate(measurement.plain, measurement.profiled, measurement.reports, measurement.expected)
  assert "repetition 1: profile is incomplete: dropped 17" in found, found.join("\n")
  assert "repetition 2: missing or unsupported profile report" in found, found.join("\n")
}

test test_malformed_reports_fail_in_their_own_repetition {
  let base = report()?
  let bad = [
    with_key(base, "completeness", "null")?,
    with_key(base, "stages", "[{}]")?,
    with_key(base, "sites", """["unknown"]""")?,
    with_key(base, "critical_path", "[null]")?,
  ]
  for data in bad {
    let found = failures([sample(), sample()], [sample(), sample()], [data, report()?])
    assert ! found.is_empty()
    assert found |> all { .starts_with("repetition 1: ") }, found.join("\n")
  }
}

test test_attribution_rejects_string_counts_lines_and_invalid_ranges {
  let site_cases = [
    ["calls", "\"1\""], ["line", "\"1\""], ["calls", "-1"], ["line", "-1"],
    ["exclusive_ns", "true"], ["alloc_bytes", "-1"],
  ]
  for case in site_cases {
    let site = with_key(json.decode(SITE)?, case[0], case[1])?
    let data = with_key(report()?, "sites", f"[{json.encode(site)?}]")?
    assert ! failures([sample()], [sample()], [data]).is_empty(), case.join("=")
  }

  let stage_cases = [
    ["line", "\"1\""], ["items", "\"8\""], ["line", "-1"], ["items", "-1"],
    ["buffered_results", "-1"], ["imbalance", "-1.5"], ["imbalance", "\"1.1\""],
  ]
  for case in stage_cases {
    let stage = with_key(json.decode(STAGE)?, case[0], case[1])?
    let data = with_key(report()?, "stages", f"[{json.encode(stage)?}]")?
    assert ! failures([sample()], [sample()], [data]).is_empty(), case.join("=")
  }

  # JSON has no NaN, so a NaN imbalance can only come from a built value.
  var stage = json.decode(STAGE)?.require(Map[Any])?
  stage["imbalance"] = 0.0 / 0.0
  let stages: List[Any] = [stage]
  var data = report()?.require(Map[Any])?
  data["stages"] = stages
  assert ! m1.valid_attribution(data)
  assert ! failures([sample()], [sample()], [data]).is_empty()
}

test test_warm_work_rejects_missing_phase_missing_items_and_wrong_counts {
  let first = SUMMARY.lines()[0] + "\n"
  let cases = [
    sample(stdout: first, stderr: "sources cached musl a\n"),
    sample(stderr: "sources cached musl a\n"),
    sample(stdout: SUMMARY.replace("summary 1 cached", with: "summary 2 cached")),
    sample(stdout: SUMMARY.replace("0 fetched", with: "1 fetched")),
    sample(stdout: SUMMARY.replace("0 failed", with: "1 failed")),
    sample(stdout: SUMMARY.replace("summary 1 cached", with: "summary 0 cached")),
  ]
  for case in cases {
    assert ! failures([case], [case], [report()?]).is_empty(), case.stdout
  }
}

test test_identical_runs_cannot_omit_a_source_and_reduce_its_count {
  let expected = [["sources cached musl a", "sources cached extra c"], EXPECTED[1]]
  assert ! m1.evaluate([sample()], [sample()], [report()?], expected).is_empty()
}

test test_missing_sites_or_inconsistent_execution_status_fail {
  let base = report()?
  let cases = [
    with_key(base, "execution_status", null)?,
    with_key(base, "sites", "[]")?,
    with_key(base, "execution_status", "1")?,
    with_key(base, "execution_status", "\"0\"")?,
    with_key(base, "execution_status", "-1")?,
    with_key(base, "execution_status", "true")?,
    with_key(base, "execution_status", "256")?,
  ]
  for data in cases {
    assert ! failures([sample()], [sample()], [data]).is_empty(), json.encode(data)?
  }

  let found = failures([sample()], [sample()], [with_key(base, "execution_status", "1")?])
  assert found |> any { "execution status" in . }, found.join("\n")
}

test test_every_pair_checks_complete_stdout {
  let found = failures([sample(), sample()], [sample(), sample(stdout: SUMMARY + "unexpected\n")], [report()?, report()?])
  assert found |> any { |failure| "stdout" in failure and "2" in failure }, found.join("\n")
}

test test_empty_or_mismatched_samples_fail {
  assert ! failures([], [], []).is_empty()
  assert ! failures([sample()], [], [report()?]).is_empty()
  assert ! failures([sample()], [sample()], []).is_empty()
}

test test_changed_summary_fails {
  let changed = SUMMARY.replace("summary 1 cached", with: "summary 2 cached")
  assert "profiled summary differs from the plain run" in failures([sample()], [sample(stdout: changed)], [report()?])
}

test test_changed_progress_fails {
  for changed in ["sources cached musl a\n", "sources cached musl a\nsources cached zlib b"] {
    let found = failures([sample()], [sample(stderr: changed)], [report()?])
    assert "profiled progress lines differ from the plain run" in found, changed
  }
}

test test_failed_run_fails {
  assert "profiled run exited 2" in failures([sample()], [sample(status: 2)], [report()?])
}

test test_completeness_claimed_after_dropping_fails {
  let found = failures([sample()], [sample()], [report(complete: true, dropped: 3)?])
  assert "profile claims completeness after dropping 3 records" in found
}

test test_incomplete_profile_fails {
  assert "profile is incomplete: dropped 1" in failures([sample()], [sample()], [report(complete: false, dropped: 1)?])
}

test test_missing_stages_fails {
  let removals: List[Str?] = [null, "[]"]
  for stages in removals {
    let data = with_key(report()?, "stages", stages)?
    assert "no parallel stages in profile" in failures([sample()], [sample()], [data])
  }
}

test test_serialized_stage_fails {
  let expected = "no parallel-worker region: the fetch stage did not run in parallel"
  assert expected in failures([sample()], [sample()], [report(workers: 0)?])
  assert expected in failures([sample()], [sample()], [report(workers: 1)?])
  assert expected in failures([sample()], [sample()], [report(overlapping: false)?])
}

test test_report_details_match_the_python_lines {
  let details = m1.report_details(report()?, 10)
  assert details == [
    "   0.000s       0.0MB      1 function fetch fetch.xsh:1",
    "stage fetch.xsh:1: 8 items, imbalance 1.10, buffered 8",
    "opaque parallel-wait: 0.000s over 1, overlapping=False",
    "opaque parallel-workers: 0.000s over 4, overlapping=True",
  ], details.join("\n")
  let site = """{"kind": "proc", "name": "x", "file": "/a/b.xsh", "line": 3, "exclusive_ns": 1234567891, "alloc_bytes": 98765432, "calls": 123456789}"""
  let critical = """{"kind": "proc", "name": "x", "file": "f", "line": 1, "inclusive_ns": 5000000000}"""
  let wide = with_key(with_key(report()?, "sites", f"[{site}]")?, "critical_path", f"[{critical}]")?
  let lines = m1.report_details(wide, 10)
  assert lines[0..2] == ["   1.235s      98.8MB 123456789 proc x b.xsh:3", "dominant stack proc x: 5.000s"], lines.join("\n")
}

test test_expected_items_reject_malformed_inventories {
  assert m1.expected_items("phase sources\nsources cached a x\nphase crates\n")? == [["sources cached a x"], []]
  for bad in ["", "phase crates\n", "phase sources\nphase crates\n", "phase sources\nsources cached a x\n",
    "phase sources\nsources cached a x\nphase crates\nphase crates\n", "phase sources\nother\nphase crates\n"] {
    assert m1.expected_items(bad) is Err(_), bad
  }
}

test test_usage_errors_match_argparse {
  let cases = [
    {argv: ["--repeats", "0"], message: "the following arguments are required: --laputa-root"},
    {argv: ["--laputa-root", "x", "--repeats", "0"], message: "--repeats must be positive"},
    {argv: ["--laputa-root", "x", "--repeats", "x"], message: "argument --repeats: invalid int value: 'x'"},
    {argv: ["--laputa-root"], message: "argument --laputa-root: expected one argument"},
    {argv: ["--laputa-root", "x", "extra"], message: "unrecognized arguments: extra"},
    {argv: ["--x"], message: "ambiguous option: --x could match --xsh-root, --xsh, --xsht"},
  ]
  for case in cases {
    if let Err(m1.UsageError.Invalid {message}) = m1.parse_args(case.argv) {
      assert message == case.message, message
    } else {
      test.fail(f"{case.argv.join(" ")}: not a usage error")
    }
  }

  assert m1.parse_args(["--laputa-root", "x", "-h"]) is Err(m1.UsageError.Help {..})
  let options = m1.parse_args(["--laputa-r=x", "--rep", "-2"])
  assert options is Err(m1.UsageError.Invalid {..})
  let parsed = m1.parse_args(["--laputa-root=/l", "--repeats=5", "--json", "out.json"])?
  assert parsed.laputa_root == p"/l" and parsed.repeats == 5 and parsed.target == "x86_64-linux-musl"
}

test test_child_environment_gets_fresh_source_whatever_the_caller_sets { |ctx|
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    let tools = test.temp_dir(ctx, name: "m1-fresh")?
    fp"{tools}/xsh".write(FAKE_XSH, mode: 0o755)
    fp"{tools}/xsht".write(FAKE_XSHT, mode: 0o755)
    env ({XSH_PREPARED_CACHE: caller}) {
      let _ = m1.run_measurement(tools, tools, f"{tools}/xsh", f"{tools}/xsht", "musl", 1)?
    }

    let calls = fp"{tools}/calls".read_lines()?
    assert calls.len() == 3, calls.join("\n")
    assert calls |> all { .ends_with(" cache=off") }, calls.join("\n")
  }
}

# Python's `splitlines` also breaks at \v, \f, FS, GS, RS, NEL, LS and PS, and
# `str` of a list or dict is its `repr`; a path name ignores `.` components.
test test_text_helpers_follow_python_line_boundaries_and_reprs {
  assert m1.split_lines("a\x0bb\x0cc\u{85}d\u{2028}e\u{2029}f\x1cg\x1dh\x1ei\r\nj\nk\rl") == ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]
  assert m1.split_lines("x\n") == ["x"] and m1.split_lines("").is_empty()
  assert m1.summary_lines("sources summary 1\u{2028}sources summary 2\nother\n") == ["sources summary 1", "sources summary 2"]
  let shown = json.decode("""{"a": ["x", 1, null, true], "n": 2}""")?
  assert m1.python_text(shown) == "{'a': ['x', 1, None, True], 'n': 2}"
  assert m1.python_text(json.decode("""["it's"]""")?) == """["it's"]"""
  assert m1.python_text(null) == "None" and m1.python_text(true) == "True" and m1.python_text(12) == "12"
  let site = """{"kind": "proc", "name": "x", "file": "a/b/.", "line": 3, "exclusive_ns": 1, "alloc_bytes": 2, "calls": 1}"""
  let lines = m1.report_details(with_key(report()?, "sites", f"[{site}]")?, 10)
  assert lines[0] == "   0.000s       0.0MB      1 proc x b:3", lines.join("\n")
}
