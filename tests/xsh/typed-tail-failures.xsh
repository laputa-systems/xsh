pure helper_source(export_prefix: Str) -> Str {
  let source = r"""##! Typed tail helpers.

## Sums sixteen copies of a value and one scaled copy.
{export}pure wide(value: Int, scale: Int) -> Int {
  value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
}

## Sums sixteen copies of a value and one divided copy.
{export}pure divided(value: Int, divisor: Int) -> Int {
  value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value / divisor
}

## Sums sixteen copies of a value and one remainder.
{export}pure remainder(value: Int, divisor: Int) -> Int {
  value % divisor + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value
}

## Tests divisibility and one scaled copy.
{export}pure predicate(value: Int, scale: Int) -> Bool {
  (value % 2 == 0 and value * scale > 0 and value % 3 == 0 and value % 5 == 0 and value % 7 == 0) or value % 11 == 1
}

## Adds the wide sum to the divided sum.
{export}proc outer(value: Int, scale: Int, divisor: Int) -> Int {
  wide(value, scale) + divided(value, divisor) + 1
}

## A point.
{export}type Point = {x: Int, y: Int}

## Sums sixteen indexed copies and one copy at an offset index.
{export}pure indexed(values: List[Int], index: Int, offset: Int) -> Int {
  values[index] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index + offset] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index] + values[index]
}

## Sums sixteen field copies and one scaled field.
{export}pure fields(point: Point) -> Int {
  point.x + point.x + point.x + point.x + point.x + point.x + point.x + point.x + point.x * point.y + point.x + point.x + point.x + point.x + point.x + point.x + point.x + point.x
}
"""
  source.replace("{export}", with: export_prefix)
}

type Failure = {call: Str, report: Str}

pure failures() -> List[Failure] {
  [
    {
      call: "wide(2, 9223372036854775807)",
      report: """err[runtime.error]: integer overflow
  HELPERS:5:67
    value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
                                                                    ^^^^^^^^^^^^^
err: integer-overflow: integer overflow
at HELPERS:5:67-5:80
""",
    },
    {
      call: "divided(2, 0)",
      report: """err[runtime.error]: division by zero
  HELPERS:10:131
    value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value / divisor
                                                                                                                                    ^^^^^^^^^^^^^^^
err: division-by-zero: division by zero
at HELPERS:10:131-10:146
""",
    },
    {
      call: "remainder(2, 0)",
      report: """err[runtime.error]: division by zero
  HELPERS:15:3
    value % divisor + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value
    ^^^^^^^^^^^^^^^
err: division-by-zero: division by zero
at HELPERS:15:3-15:18
""",
    },
    {
      call: "predicate(4611686018427387904, 2)",
      report: """err[runtime.error]: integer overflow
  HELPERS:20:23
    (value % 2 == 0 and value * scale > 0 and value % 3 == 0 and value % 5 == 0 and value % 7 == 0) or value % 11 == 1
                        ^^^^^^^^^^^^^
err: integer-overflow: integer overflow
at HELPERS:20:23-20:36
""",
    },
    {
      call: "outer(2, 9223372036854775807, 1)",
      report: """err[runtime.error]: integer overflow
  HELPERS:5:67
    value + value + value + value + value + value + value + value + value * scale + value + value + value + value + value + value + value + value
                                                                    ^^^^^^^^^^^^^
err: integer-overflow: integer overflow
at HELPERS:5:67-5:80
""",
    },
    {
      call: "outer(2, 1, 0)",
      report: """err[runtime.error]: division by zero
  HELPERS:10:131
    value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value + value / divisor
                                                                                                                                    ^^^^^^^^^^^^^^^
err: division-by-zero: division by zero
at HELPERS:10:131-10:146
""",
    },
    {
      call: "indexed([1, 2, 3], 1, 5)",
      report: """err[runtime.error]: list index
  HELPERS:33:131
  … + values[index] + values[index] + values[index] + values[index] + values[index + offset] + values[index] + values[index] + values[index] + values[index] + …
                                                                      ^^^^^^^^^^^^^^^^^^^^^^
err: index-out-of-range: list index
at HELPERS:33:131-33:153
""",
    },
    {
      call: "fields({x: 2, y: 9223372036854775807})",
      report: """err[runtime.error]: integer overflow
  HELPERS:38:83
  …oint.x + point.x + point.x + point.x + point.x + point.x + point.x + point.x * point.y + point.x + point.x + point.x + point.x + point.x + point.x + point.x…
                                                                        ^^^^^^^^^^^^^^^^^
err: integer-overflow: integer overflow
at HELPERS:38:83-38:100
""",
    },
  ]
}

pure without_executable(stderr: Str) -> Str {
  var report = ""
  for line in stderr.lines() {
    if !line.starts_with("executable: ") {
      report += line + "\n"
    }
  }
  report
}

proc check_failures(ctx, caller: Str) -> Result[Unit] {
  let modules = test.temp_dir(ctx, name: "typed-tail-failures")?
  fp"{modules}/typed_tails.xsh".write(helper_source("export "))
  let script = regex.compile("[^ ]*typed-tail-[0-9]+")?
  for imported in [false, true] {
    for failure in failures() {
      let call = if imported { "typed_tails." + failure.call } else { failure.call }
      let body = caller.replace("{call}", with: call)
      let source = if imported { "use typed_tails\n" + body } else { helper_source("") + body }
      let result = test.run_xsh(ctx, source, env: {XSH_MODULE_PATH: modules}, name: "typed-tail")?
      let stderr = if imported {
        result.stderr.replace(f"{modules}/typed_tails.xsh", with: "HELPERS")
      } else {
        script.replace(result.stderr, with: "HELPERS")
      }
      let report = without_executable(stderr)
      let form = f"{failure.call} imported={imported}"
      assert result.status == 3, f"{form}: {result.status}\n{result.stderr}"
      assert result.stdout == "", f"{form}: {result.stdout}"
      assert report == failure.report, f"{form}:\n{report}\n---\n{failure.report}"
    }
  }
  Ok()
}

test test_typed_tail_failures_report_the_failing_operator { |ctx|
  check_failures(ctx, "print \${{call}}\n")?
}

test test_typed_tail_failures_inside_nested_procedures_report_the_failing_operator { |ctx|
  check_failures(ctx, "proc middle() -> Str {\n  let value = {call}\n  f\"{value}\"\n}\nproc top() -> Str {\n  middle() + \"!\"\n}\nprint \${top()}\n")?
}

test test_typed_tail_results_match_local_and_imported { |ctx|
  let modules = test.temp_dir(ctx, name: "typed-tail-results")?
  fp"{modules}/typed_tails.xsh".write(helper_source("export "))
  let calls = "print \${{p}wide(3, 5)} \${{p}divided(34, 2)} \${{p}remainder(7, 4)} \${{p}predicate(420, 2)} \${{p}predicate(12, 1)} \${{p}predicate(7, 3)} \${{p}outer(1, 2, 1)} \${{p}indexed([1, 2, 3], 1, 1)} \${{p}fields({x: 2, y: 3})}\n"
  let local = test.run_xsh(ctx, helper_source("") + calls.replace("{p}", with: ""), name: "typed-tail")?
  let imported = test.run_xsh(ctx, "use typed_tails\n" + calls.replace("{p}", with: "typed_tails."), env: {XSH_MODULE_PATH: modules}, name: "typed-tail")?
  for output in [local, imported] {
    assert output.status == 0, output.stderr
    assert output.stdout == "63 561 115 true true false 36 35 38\n", output.stdout
  }
}

pure deep_chain(early: Int, late: Int) -> Str {
  var terms = []
  for position in range(70) {
    if position == early {
      terms += ["value * scale"]
    } else if position == late {
      terms += ["value / divisor"]
    } else {
      terms += ["value"]
    }
  }
  terms.join(" + ")
}

test test_deep_typed_chains_report_the_failing_operator_at_any_depth { |ctx|
  for shape in [{early: 1, late: 66}, {early: 66, late: 1}] {
    let chain = deep_chain(shape.early, shape.late)
    let scaled = chain.find("value * scale") ?? -1
    let divided = chain.find("value / divisor") ?? -1
    let program = f"pure deep(value: Int, scale: Int, divisor: Int) -> Int {{\n  {chain}\n}}\n"
    let ok = test.run_xsh(ctx, program + "print \${deep(2, 3, 2)}\nlet v = 2\nlet direct = " + chain.replace("value", with: "v").replace("scale", with: "3").replace("divisor", with: "2") + "\nprint \$direct\n", name: "typed-tail")?
    assert ok.status == 0, ok.stderr
    assert ok.stdout == "143\n143\n", f"{shape.early}: {ok.stdout}"
    test.expect(
      ctx,
      program + "print \${deep(2, 9223372036854775807, 1)}\n",
      status: 3,
      stderr: ["err: integer-overflow: integer overflow", f":2:{scaled + 3}-2:{scaled + 16}"],
    )?
    test.expect(
      ctx,
      program + "print \${deep(2, 1, 0)}\n",
      status: 3,
      stderr: ["err: division-by-zero: division by zero", f":2:{divided + 3}-2:{divided + 18}"],
    )?
  }
}
