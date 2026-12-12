use performance.m1
use performance.stats_shape as shape

# The behaviors that `dev/performance/test_stats_shape.py` pinned, plus the
# command line and the report. Cycles are `int(cpu * 100)` as in Python.

# A stand-in `xsh` that prints its fresh-source setting.
const FAKE_XSH = r"""#!/bin/sh
printf '%s\n' "${XSH_PREPARED_CACHE-unset}"
"""

pure sample(seconds: Float, cycles: Int?) -> shape.Sample {
  shape.Sample(stdout: "same\n", cpu: seconds, cycles:)
}

# Three samples per variant, at 1.0, 1.1 and 1.2 seconds.
pure samples(cycles = true) -> Map[List[shape.Sample]] {
  let rows = [
    sample(1.0, if cycles { 100 } else { null }),
    sample(1.1, if cycles { 110 } else { null }),
    sample(1.2, if cycles { 120 } else { null }),
  ]
  {name: rows for name in shape.VARIANTS}
}

test test_cliff_requires_ratio_and_disjoint_ranges {
  var data = samples()
  data["renamed"] = [sample(1.4, 140), sample(1.5, 150), sample(1.6, 160)]
  assert shape.evaluate(data)?.verdict == "cliff shown"
  data["renamed"] = [sample(1.2, 120), sample(1.5, 150), sample(1.6, 160)]
  assert shape.evaluate(data)?.verdict == "no cliff"
  data["renamed"] = [sample(1.21, 121), sample(1.25, 125), sample(1.3, 130)]
  assert shape.evaluate(data)?.verdict == "no cliff"
}

test test_cpu_fallback {
  var data = samples(cycles: false)
  data["extra"] = [sample(1.4, null), sample(1.5, null), sample(1.6, null)]
  let result = shape.evaluate(data)?
  assert result.metric == "cpu"
  assert result.verdict == "cliff shown"
  assert result.variants["exact"].cycles == null
}

test test_output_mismatch {
  var data = samples()
  data["fewer"] = [sample(1.0, 100), shape.Sample("different\n", 1.0, 100), sample(1.2, 120)]
  if let Err(error) = shape.evaluate(data) {
    assert "output mismatch" in error.message, error.message
  } else {
    test.fail("a mismatched output was accepted")
  }
}

test test_non_counterfactual_does_not_trigger {
  var data = samples()
  data["exact-blob"] = [sample(5.0, 500), sample(5.0, 500), sample(5.0, 500)]
  assert shape.evaluate(data)?.verdict == "no cliff"
}

test test_incomplete_or_partial_samples_fail {
  var mixed = samples()
  mixed["extra"] = [sample(1.0, null), sample(1.1, 110), sample(1.2, 120)]
  var short = samples()
  short["fewer"] = [sample(1.0, 100)]
  let partial = {name: rows for {key: name, value: rows} in samples() if name != "renamed"}
  let cases = [
    {data: mixed, message: "incomplete cycle measurements"},
    {data: short, message: "fewer: unequal sample count"},
    {data: partial, message: "expected samples for every variant"},
  ]
  for case in cases {
    if let Err(error) = shape.evaluate(case.data) {
      assert error.message == case.message, error.message
    } else {
      test.fail(f"accepted: {case.message}")
    }
  }
}

test test_ratios_use_the_metric_and_report_lines_match_python {
  let result = shape.evaluate(samples())?
  assert result.metric == "cycles"
  assert result.variants["renamed"].ratio == 1.0
  let lines = shape.report_lines(result, 3)
  assert lines[0] == "3 interleaved runs; output: same"
  assert lines[1] == "exact: CPU seconds 1.100000 [1.000000, 1.200000]; cycles:u 110 [100, 120]; cycles ratio 1.000x", lines[1]
  assert lines[-1] == "verdict: no cliff (cycles)"
  let cpu_only = shape.report_lines(shape.evaluate(samples(cycles: false))?, 3)
  assert cpu_only[2] == "exact-blob: CPU seconds 1.100000 [1.000000, 1.200000]; cpu ratio 1.000x", cpu_only[2]
}

test test_json_omits_cycles_without_counts {
  let counted = json.encode(shape.json_value(shape.evaluate(samples())?))?
  assert "\"cycles\":{" in counted
  let text = json.encode(shape.json_value(shape.evaluate(samples(cycles: false))?))?
  assert "cycles" not in text, text
  assert "\"verdict\":\"no cliff\"" in text
}

test test_child_gets_fresh_source_whatever_the_caller_sets { |ctx|
  let directory = test.temp_dir(ctx, name: "stats-shape-fresh")?
  let xsh = fp"{directory}/xsh"
  xsh.write(FAKE_XSH, mode: 0o755)
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    let done = env ({XSH_PREPARED_CACHE: caller}) {
      shape.command([f"{xsh}"], directory, directory)?
    }?
    assert done.stdout == "off\n", done.stdout
  }
}

test test_failed_child_names_its_argv_and_exit { |ctx|
  let directory = test.temp_dir(ctx, name: "stats-shape-exit")?
  let failing = fp"{directory}/fails"
  failing.write("#!/bin/sh\necho broken >&2\nexit 4\n", mode: 0o755)
  if let Err(error) = shape.command([f"{failing}", "x"], directory, directory) {
    assert error.message == f"['{failing}', 'x']: exit 4\nbroken\n", error.message
  } else {
    test.fail("a failed child was accepted")
  }
}

test test_usage_errors_match_argparse {
  let cases = [
    {argv: ["--repeats", "0"], message: "--repeats must be positive"},
    {argv: ["--repeats", "x"], message: "argument --repeats: invalid int value: 'x'"},
    {argv: ["--json"], message: "argument --json: expected one argument"},
    {argv: ["--x"], message: "ambiguous option: --x could match --xsh, --xsht"},
    {argv: ["extra"], message: "unrecognized arguments: extra"},
  ]
  for case in cases {
    if let Err(m1.UsageError.Invalid {message}) = shape.parse_args(case.argv) {
      assert message == case.message, message
    } else {
      test.fail(f"{case.argv.join(" ")}: not a usage error")
    }
  }

  assert shape.parse_args(["--help"]) is Err(m1.UsageError.Help {..})
  let options = shape.parse_args(["--rep=3", "--xsh", "a"])?
  assert options.repeats == 3 and options.xsh == "a" and options.xsht == null and options.json == null
  assert shape.parse_args([])?.repeats == 7
}
