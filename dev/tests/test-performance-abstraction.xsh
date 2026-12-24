use performance.abstraction as ab
use performance.m1

# These tests cover measurements, the command line, perf counters, profile
# checks and the JSON report. The
# route test feeds a decoded report to `routes_from` instead of patching the
# launch, and the stderr test runs a stand-in executable.

const FIXTURES = "dev/performance/abstraction"

# A stand-in `xsh` that prints its fresh-source setting.
const FAKE_XSH = r"""#!/bin/sh
printf '%s\n' "${XSH_PREPARED_CACHE-unset}"
"""

pure sample(output: Str, seconds: Float, wall = 3.0, execution = 1.0, preparation = 1.0) -> ab.Sample {
  ab.Sample(
    stdout: output,
    wall:,
    cpu: seconds,
    preparation:,
    execution:,
    run_inclusive: 3.0,
    alloc_count: 10,
    alloc_bytes: 256,
    peak_bytes: 128,
    instructions: null,
  )
}

pure counted(instructions: Int) -> ab.Sample {
  ab.Sample(
    stdout: "ok",
    wall: 1.0,
    cpu: 1.0,
    preparation: 1.0,
    execution: 1.0,
    run_inclusive: 1.0,
    alloc_count: 1,
    alloc_bytes: 1,
    peak_bytes: 1,
    instructions:,
  )
}

proc message_of(result: Result[ab.Row, Error]) [] -> Str {
  match result {
    Ok(_) => ""
    Err(error) => error.message
  }
}

test test_ratio_and_zero_denominator {
  assert ab.ratio(6.0, 2.0)? == 3.0
  assert ab.ratio(1.0, 0.0) is Err(_)
}

test test_rank_uses_median_paired_cpu_ratio {
  let first = ab.evaluate("first", "a", "b", "ok",
    [sample("ok", 1.0), sample("ok", 100.0), sample("ok", 100.0)],
    [sample("ok", 3.0), sample("ok", 100.0), sample("ok", 100.0)])?
  let second = ab.evaluate("second", "a", "b", "ok", [sample("ok", 2.0)], [sample("ok", 4.0)])?
  assert first.cpu_ratio.median == 1.0
  assert [row.name for row in ab.rank([first, second])] == ["second", "first"]
  let tied = ab.evaluate("tied", "a", "b", "ok", [sample("ok", 1.0)], [sample("ok", 2.0)])?
  assert [row.name for row in ab.rank([tied, second, first])] == ["tied", "second", "first"]
}

test test_equal_wrong_outputs_fail {
  let found = message_of(ab.evaluate("pair", "a", "b", "correct", [sample("wrong", 1.0)], [sample("wrong", 1.0)]))
  assert found == "pair: expected output 'correct'", found
}

test test_nonfinal_mismatch_fails {
  let found = message_of(ab.evaluate("pair", "a", "b", "ok\n", [sample("wrong", 1.0), sample("ok\n", 1.0)],
    [sample("ok\n", 1.0), sample("ok\n", 1.0)]))
  assert found == r"pair: expected output 'ok\n'", found
}

test test_oracles_at_small_sizes {
  for n in range(10) {
    var inline = 0
    var branch = 0
    var boolean = 0
    var above = 0
    var generic = 0
    var pipeline = 0
    var stage = 0
    var byte_sum = 0
    for i in range(n) {
      inline += 2 * i + 1
      branch += if i % 2 == 0 { i } else { -i }
      boolean += if i % 2 == 0 { 1 } else { 0 }
      above += 17 * i
      generic += i
      pipeline += if (2 * i + 1) % 3 != 0 { 2 * i + 1 } else { 0 }
      stage += i + 1
      byte_sum += i % 4 + 1
    }

    assert ab.expected_output("inline", n)? == f"{inline}\n"
    assert ab.expected_output("branch", n)? == f"{branch}\n"
    assert ab.expected_output("boolean", n)? == f"{boolean}\n"
    assert ab.expected_output("above-limit", n)? == f"{above}\n"
    assert ab.expected_output("bytes", n)? == f"{byte_sum}\n"
    assert ab.expected_output("generic", n)? == f"{generic}\n"
    assert ab.expected_output("pipeline", n)? == f"{pipeline}\n"
    assert ab.expected_output("stage", n)? == f"{stage}\n"
  }

  assert ab.expected_output("nonesuch", 1) is Err(_)
}

test test_route_measurement_rejects_missing_or_impossible_counts {
  let script = p"/scratch/helper.xsh"
  for counter in ["", ", \"scalar_plan_calls\": 2", ", \"scalar_plan_calls\": true"] {
    let site = f"{{\"kind\": \"pure\", \"name\": \"step\", \"file\": \"/scratch/helper.xsh\", \"line\": 1, \"calls\": 1, \"call_site_span\": null{counter}}}"
    let report = json.decode(f"{{\"sites\": [{site}]}}")?
    if let Err(error) = ab.routes_from(report, script) {
      assert "missing or invalid scalar plan count" in error.message, error.message
    } else {
      test.fail(f"accepted {counter}")
    }
  }

  let site = """{"kind": "pure", "name": "/scratch/step", "file": "/scratch/helper.xsh", "line": 4, "calls": 3, "scalar_plan_calls": 2, "call_site_span": {"file": "/scratch/main.xsh", "line": 9}}"""
  let other = """{"kind": "builtin", "name": "print", "file": "/x.xsh", "line": 1, "calls": 1, "call_site_span": null}"""
  let routes = ab.routes_from(json.decode(f"{{\"sites\": [{site}, {other}]}}")?, script)?
  assert routes.len() == 1
  assert routes[0].name == "step" and routes[0].file == "helper.xsh" and routes[0].scalar_plan_calls == 2
  assert json.encode(routes[0].call_site_span)? == """{"file":"main.xsh","line":9}"""
}

test test_original_fixture_outputs {
  let outputs = [
    ["inline", "40000000000\n"], ["import", "40000000000\n"], ["generic", "19999900000\n"],
    ["callable", "40000000000\n"], ["bindings", "40000000000\n"], ["pipeline", "26666533333\n"],
    ["record", "40000000000\n"], ["stage", "20000100000\n"],
  ]
  for case in outputs {
    assert ab.expected_output(case[0], 200000)? == case[1], case[0]
  }
}

test test_diagnostics_fail_even_on_success { |ctx|
  let directory = test.temp_dir(ctx, name: "abstraction-stderr")?
  let warns = fp"{directory}/xsh"
  warns.write("#!/bin/sh\nprintf ok\nprintf warning >&2\n", mode: 0o755)
  if let Err(error) = ab.execute([f"{warns}"], directory, directory) {
    assert error.message == f"['{warns}']: stderr: warning", error.message
  } else {
    test.fail("stderr was accepted")
  }
}

test test_contexts_wrap_statements_after_declarations {
  let source = "pure step(value: Int) -> Int { value }\nvar total = 0\nprint $total\n"
  let ready = p"/scratch/child-ready"
  for context in ab.CONTEXTS {
    let text = ab.with_context(source, context, ready)?
    let lines = text.lines()
    assert lines[0] == "pure step(value: Int) -> Int { value }"
    assert "  var total = 0" in lines
    assert "  print $total" in lines
    if context == "deadline" {
      assert "within 1h {" in lines
    } else {
      assert "within 1h {" not in text
    }

    let hooked = "on USR1 [] {" in text
    assert hooked == (context == "hook")
    if context == "child" {
      assert "let context_ready = Path(\"/scratch/child-ready\")" in text
      assert text.ends_with("context_child.cancel(signal: \"TERM\", kill_after: 1s)?\n")
    }
  }

  assert ab.with_context(source, "network", ready) is Err(_)
}

proc gap_row(context: Str, a: Int, b: Int) [error] -> Result[ab.Row, Error] {
  var made = ab.evaluate("pair", "a", "b", "ok", [counted(a)], [counted(b)])?
  made.context = context
  made
}

test test_context_gaps_compare_each_side_with_no_context {
  let gaps = ab.context_gaps([gap_row("none", 100, 200)?, gap_row("hook", 103, 200)?, gap_row("child", 100, 300)?])
  var cell = {[f"{gap.side} {gap.context}"]: gap.gap for gap in gaps}
  assert (cell["a hook"] - 0.03).abs() < 1.0e-9
  assert (cell["b child"] - 0.5).abs() < 1.0e-9
  assert cell["a none"] == 0.0
  assert [f"{gap.side} {gap.context}" for gap in gaps] == ["a none", "a hook", "a child", "b none", "b hook", "b child"]
  assert ab.context_gaps([gap_row("hook", 1, 1)?]) == []
}

test test_context_preserves_whole_fixture_declarations {
  for name in ["local-return-b", "record-b", "import-b"] {
    let original = fp"{FIXTURES}/{name}.xsh".read_text()?
    let parts = original.split("var total", maxsplit: 1)
    let wrapped = ab.with_context(original, "deadline", p"/scratch/child-ready")?
    assert wrapped.starts_with(parts[0] + "within 1h {\n"), wrapped
    assert f"  var total{parts[1].lines()[0]}" in wrapped, wrapped
  }
}

test test_context_ignores_delimiters_in_comments_and_strings {
  let declarations = "type Input = {\n  text: Str,\n}\nproc format(input: Input) [] -> Str { # {\n  let suffix = r\"}\"\n  input.text + suffix\n}\n"
  let wrapped = ab.with_context(declarations + "let _ = format(Input(text: \"entry\"))\n", "deadline", p"/scratch/child-ready")?
  assert wrapped == declarations + "within 1h {\n  let _ = format(Input(text: \"entry\"))\n}\n", wrapped
}

test test_explanation_requires_cited_cause {
  let unexplained = ab.evaluate("pair", "a", "b", "ok", [sample("ok", 1.0)], [sample("ok", 2.0)])?
  let cause = ab.Cause(description: "helper frame", citation: "profile.json")
  let explained = ab.evaluate("pair", "a", "b", "ok", [sample("ok", 1.0)], [sample("ok", 2.0)], cause:)?
  assert unexplained.status == "unexplained" and unexplained.explanation == null
  assert explained.status == "explained" and explained.explanation == cause
  let missing = ab.Cause(description: "helper frame", citation: "")
  let found = message_of(ab.evaluate("pair", "a", "b", "ok", [sample("ok", 1.0)], [sample("ok", 2.0)], cause: missing))
  assert found == "pair: explanation requires a cause and citation", found
}

test test_instructions_only_when_every_sample_counted_them {
  let all_counted = ab.evaluate("pair", "a", "b", "ok", [counted(100)], [counted(200)])?
  assert all_counted.a.instructions != null
  let partly = ab.evaluate("pair", "a", "b", "ok", [counted(100)], [sample("ok", 1.0, wall: 1.0)])?
  assert partly.a.instructions == null and partly.b.instructions == null
  let text = json.encode(ab.json_value([partly]))?
  assert "instructions\":{" not in text and "\"context\"" not in text and "\"call_routes\"" not in text, text
  assert "\"explanation\":null" in text
}

test test_user_instructions_parse_perf_csv { |ctx|
  let directory = test.temp_dir(ctx, name: "abstraction-perf")?
  let stat = fp"{directory}/perf.csv"
  stat.write("# started on x\n\n<not counted>,,instructions:u,0,100.00,,\n12345,,instructions:u,1000,100.00,,\n")
  assert ab.user_instructions(stat)? == 12345
  stat.write("12,,cycles:u,1,1,,\n")
  assert ab.user_instructions(stat) is Err(_)
}

test test_profile_report_checks_the_benchmark_contract { |ctx|
  let directory = test.temp_dir(ctx, name: "abstraction-profile")?
  let report = fp"{directory}/profile.json"
  let site = """{"kind": "pure", "name": "step", "file": "a.xsh", "line": 1, "exclusive_ns": 1, "alloc_bytes": 0, "calls": 1}"""
  let valid = f"{{\"format\": \"xsht-profile/1\", \"complete\": true, \"execution_status\": 0, \"completeness\": {{\"dropped\": 0, \"mode\": \"attribution\", \"opaque_regions\": []}}, \"sites\": [{site}], \"critical_path\": [], \"stages\": [], \"edges\": [{{\"caller\": 0, \"callee\": 0, \"calls\": 1}}], \"critical_path_kind\": \"dominant-aggregate-stack\", \"unobserved\": []}}"
  report.write(valid)
  assert ab.profile_report(report, false)? == 1
  let cases = [
    {text: valid.replace("\"mode\": \"attribution\"", with: "\"mode\": \"sampling\""), message: "invalid or incomplete profile report"},
    {text: valid.replace("\"complete\": true", with: "\"complete\": false"), message: "invalid or incomplete profile report"},
    {text: valid.replace("\"opaque_regions\": []", with: "\"opaque_regions\": [{}]"), message: "invalid profile opaque regions"},
    {text: valid.replace("\"callee\": 0", with: "\"callee\": 1"), message: "invalid profile call graph"},
    {text: valid.replace("\"unobserved\": []", with: "\"unobserved\": [1]"), message: "invalid profile call graph"},
    {text: valid.replace(f"[{site}]", with: "[]").replace("[{\"caller\": 0, \"callee\": 0, \"calls\": 1}]", with: "[]"), message: "profile has no attribution sites"},
  ]
  for case in cases {
    report.write(case.text)
    if let Err(error) = ab.profile_report(report, false) {
      assert error.message == case.message, error.message
    } else {
      test.fail(f"accepted: {case.message}")
    }
  }

  assert ab.profile_report(report, true)? == 0
  report.write("{")
  if let Err(error) = ab.profile_report(report, true) {
    assert error.message.starts_with("invalid profile report: "), error.message
  } else {
    test.fail("accepted malformed JSON")
  }
}

test test_report_lines_match_the_python_layout {
  var row = ab.evaluate("pair", "inline", "helper", "6\n", [sample("6\n", 1.0)], [sample("6\n", 2.0)])?
  row.context = "hook"
  let lines = ab.report_lines([row], 1, 3, false)
  assert lines[0] == "1 interleaved pairs, size 3; seconds: median [min, max]"
  assert lines[1] == "1. pair [hook]: inline -> helper; paired CPU B/A 2.0000 [2.0000, 2.0000], paired wall B/A 1.0000 [1.0000, 1.0000]; unexplained", lines[1]
  assert lines[3] == "     managed execution bytes allocated 256, peak 128", lines[3]
  assert lines[-1] == "   expected output: 6"
}

test test_usage_errors_match_argparse {
  let choices = "'inline', 'import', 'generic', 'callable', 'bindings', 'pipeline', 'record', 'stage', 'local-return', 'branch', 'boolean', 'record-return', 'nested', 'higher-order', 'constrained', 'import-constrained', 'at-limit', 'above-limit', 'bytes'"
  let cases = [
    {argv: ["--repeats", "0"], message: "--repeats must be positive"},
    {argv: ["--size", "0"], message: "--size must be between 1 and 1000000"},
    {argv: ["--size", "1000001"], message: "--size must be between 1 and 1000000"},
    {argv: ["--case", "nope"], message: f"argument --case: invalid choice: 'nope' (choose from {choices})"},
    {argv: ["--context", "network"], message: "argument --context: invalid choice: 'network' (choose from 'none', 'hook', 'deadline', 'child')"},
    {argv: ["--routes=1"], message: "argument --routes: ignored explicit argument '1'"},
    {argv: ["--x"], message: "ambiguous option: --x could match --xsh, --xsht"},
    {argv: ["--rep", "0", "extra"], message: "unrecognized arguments: extra"},
  ]
  for case in cases {
    if let Err(m1.UsageError.Invalid {message}) = ab.parse_args(case.argv) {
      assert message == case.message, message
    } else {
      test.fail(f"{case.argv.join(" ")}: not a usage error")
    }
  }

  let options = ab.parse_args(["--case", "inline", "--case=stage", "--context", "none", "--routes", "--instructions"])?
  assert options.cases == ["inline", "stage"] and options.contexts == ["none"]
  assert options.routes and options.instructions and options.repeats == 7 and options.size == 200000
  assert ab.parse_args(["-h"]) is Err(m1.UsageError.Help {..})
}

test test_child_gets_fresh_source_whatever_the_caller_sets { |ctx|
  let directory = test.temp_dir(ctx, name: "abstraction-fresh")?
  let xsh = fp"{directory}/xsh"
  xsh.write(FAKE_XSH, mode: 0o755)
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    let done = env ({XSH_PREPARED_CACHE: caller}) {
      ab.execute([f"{xsh}"], directory, directory)?
    }?
    assert done.stdout == "off\n", done.stdout
  }
}
