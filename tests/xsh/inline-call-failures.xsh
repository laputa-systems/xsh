# A call that the direct scalar route cannot complete fails (or runs) on the
# frame route. Embedded in a larger expression it must do exactly what it does
# when its result is bound first: same status, same diagnostic, same traceback.

pure shapes_helper_source() -> Str {
  """##! Failing helpers.

## Divides ten.
export pure divide(value: Int) -> Int { 10 / value }

## Divides ten into a list.
export pure pair(value: Int) -> List[Int] { [10 / value, 1] }

## Divides ten, optionally.
export pure maybe(value: Int) -> Int? { 10 / value }

## Always absent.
export pure absent(value: Int) -> Int? { null }
"""
}

pure local_helpers() -> Str {
  """pure divide(value: Int) -> Int { 10 / value }
pure pair(value: Int) -> List[Int] { [10 / value, 1] }
pure maybe(value: Int) -> Int? { 10 / value }
pure absent(value: Int) -> Int? { null }
"""
}

type Form = {name: Str, inline: Str, bound: Str, call: Str}

pure forms() -> List[Form] {
  [
    {name: "left operand", call: "divide(v)", inline: "{c} + 1", bound: "r + 1"},
    {name: "right operand", call: "divide(v)", inline: "1 + {c}", bound: "1 + r"},
    {name: "both operands", call: "divide(v)", inline: "{c} + {c}", bound: "r + r"},
    {name: "nested operand", call: "divide(v)", inline: "({c} + 1) * 2", bound: "(r + 1) * 2"},
    {name: "deep operand", call: "divide(v)", inline: "1 + 2 * ({c} - 3)", bound: "1 + 2 * (r - 3)"},
    {name: "method receiver", call: "divide(v)", inline: "{c}.float()", bound: "r.float()"},
    {name: "method argument", call: "divide(v)", inline: "5.bit_and({c})", bound: "5.bit_and(r)"},
    {name: "index base", call: "pair(v)", inline: "{c}[0] + 1", bound: "r[0] + 1"},
    {name: "index key", call: "divide(v)", inline: "xs[{c}] + 1", bound: "xs[r] + 1"},
    {name: "fallback left", call: "maybe(v)", inline: "{c} ?? 3", bound: "r ?? 3"},
    {name: "fallback right", call: "divide(v)", inline: "absent(v) ?? {c}", bound: "absent(v) ?? r"},
    {name: "fallback operand", call: "maybe(v)", inline: "({c} ?? 3) + 1", bound: "(r ?? 3) + 1"},
  ]
}

pure program(use_line: Str, helpers: Str, body: Str) -> Str {
  f"""{use_line}
{helpers}pure fail(v: Int, xs: List[Int]) {{ {body} }}
print f"{{fail(0, [1, 2, 3])}}"
"""
}

proc compare_forms(ctx, imported: Bool) {
  let modules = test.temp_dir(ctx, name: "inline-call-failures")?
  let script_name = regex.compile("inline-form-[0-9]+")?
  fp"{modules}/helper.xsh".write(shapes_helper_source())
  for form in forms() {
    let prefix = if imported { "helper." } else { "" }
    let call = f"{prefix}{form.call}"
    let use_line = if imported { "use helper\n" } else { "" }
    let helpers = if imported { "" } else { local_helpers() }
    let inline = program(use_line, helpers, form.inline.replace("{c}", with: call).replace("absent(", with: f"{prefix}absent("))
    let bound = program(use_line, helpers, f"let r = {call}; {form.bound}".replace("absent(", with: f"{prefix}absent("))
    let left = test.run_xsh(ctx, inline, env: {XSH_MODULE_PATH: modules}, name: "inline-form")?
    let right = test.run_xsh(ctx, bound, env: {XSH_MODULE_PATH: modules}, name: "inline-form")?
    assert left.status == 3, f"{form.name}: status {left.status}: {left.stderr}"
    assert left.status == right.status, f"{form.name}: {left.status} != {right.status}"
    assert "panicked" not in left.stderr, f"{form.name}: {left.stderr}"
    assert "division by zero" in left.stderr, f"{form.name}: {left.stderr}"
    let left_stderr = script_name.replace(left.stderr, with: "inline-form")
    let right_stderr = script_name.replace(right.stderr, with: "inline-form")
    assert left_stderr == right_stderr, f"{form.name}:\n{left_stderr}\n---\n{right_stderr}"
    assert left.stdout == right.stdout, form.name
  }
}

test test_failing_imported_call_inside_an_expression_matches_the_bound_form { |ctx|
  compare_forms(ctx, true)?
}

test test_failing_local_call_inside_an_expression_matches_the_bound_form { |ctx|
  compare_forms(ctx, false)?
}

test test_failing_imported_call_as_a_binary_operand_reports_the_callee { |ctx|
  let modules = test.temp_dir(ctx, name: "inline-call-failures-repro")?
  fp"{modules}/helper.xsh".write("##! Helper.\n\n## Divides ten.\nexport pure divide(value: Int) -> Int { 10 / value }\n")
  let output = test.expect(
    ctx,
    """use helper
pure fail(value: Int) -> Int { helper.divide(value) + 1 }
print (fail(0))
""",
    status: 3,
    stderr: ["runtime.error", "division by zero", "helper.xsh:4:41"],
    env: {XSH_MODULE_PATH: modules},
  )?
  assert output.stdout == "", output.stdout
}

test test_succeeding_calls_inside_expressions_are_unchanged { |ctx|
  let modules = test.temp_dir(ctx, name: "inline-call-successes")?
  fp"{modules}/helper.xsh".write(shapes_helper_source())
  let output = test.expect(
    ctx,
    """use helper
pure total(v: Int, xs: List[Int]) {
  helper.divide(v) + 1 + 10 * (1 + helper.divide(v)) + 100 * (helper.pair(v)[0] + xs[helper.divide(v) - 1]) + 1000 * ((helper.maybe(v) ?? 3) + 1)
}
print (total(5, [1, 2, 3]))
""",
    status: 0,
    env: {XSH_MODULE_PATH: modules},
  )?
  assert output.stdout == "3433\n", output.stdout
}

test test_failing_imported_call_through_procedures_keeps_the_traceback { |ctx|
  let modules = test.temp_dir(ctx, name: "inline-call-failures-frames")?
  fp"{modules}/helper.xsh".write(shapes_helper_source())
  let script_name = regex.compile("inline-form-[0-9]+")?
  for shape in [
    {inline: "helper.divide(v) + 1", bound: "r + 1"},
    {inline: "xs[helper.divide(v)] + 1", bound: "xs[r] + 1"},
    {inline: "5.bit_and(helper.divide(v))", bound: "5.bit_and(r)"},
  ] {
    var outcomes = []
    for body in [shape.inline, f"let r = helper.divide(v); {shape.bound}"] {
      let source = f"""use helper
proc inner(v: Int, xs: List[Int]) -> Int {{ {body} }}
proc outer(v: Int, xs: List[Int]) -> Int {{ inner(v, xs) + 0 }}
print f"{{outer(0, [1, 2, 3])}}"
"""
      let result = test.run_xsh(ctx, source, env: {XSH_MODULE_PATH: modules}, name: "inline-form")?
      assert result.status == 3, f"{shape.inline}: {result.status}: {result.stderr}"
      outcomes += [script_name.replace(result.stderr, with: "inline-form")]
    }
    assert outcomes[0] == outcomes[1], f"{shape.inline}:\n{outcomes[0]}\n---\n{outcomes[1]}"
  }
}
