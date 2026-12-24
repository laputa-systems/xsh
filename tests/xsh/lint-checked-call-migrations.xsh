# Public CLI counterparts of the checked call-migration refusal cases in lint.rs.
# Three checker-rejected original sources stay in Rust.
type Captured = {status: Status, stdout: Str, stderr: Str}

proc lint(file: Path, rule: Str, flags: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @flags $file
  }?
}

proc assert_checked(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

proc assert_unchanged(file: Path, rule: Str, source: Str, advised: Bool) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  let reported = lint(file, rule, [])?
  let fixed = lint(file, rule, ["--fix"])?
  if advised {
    assert reported.status.exited_with(1), reported.stderr
    assert reported.stderr.split(f"warn[{rule}]").len() == 2, reported.stderr
    assert "help:" not in reported.stderr, reported.stderr
    assert fixed.status.exited_with(1), fixed.stderr
    assert fixed.stderr.split(f"warn[{rule}]").len() == 2, fixed.stderr
  } else {
    assert reported.status.exited_with(0), reported.stderr
    assert rule not in reported.stderr, reported.stderr
    assert fixed.status.exited_with(0), fixed.stderr
  }

  assert file.read_text()? == source, source
}

proc assert_output(file: Path, args: List[Str], output: Str) [process, env, error] {
  let ran = run.capture --text "xsh" $file @args
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stderr == "", ran.stderr
  assert ran.stdout == output, ran.stdout
}

proc assert_repaired(file: Path, rule: Str, expected: Str) [fs, process, env, error] {
  let reported = lint(file, rule, [])?
  assert reported.status.exited_with(1), reported.stderr
  assert reported.stderr.split(f"warn[{rule}]").len() == 2, reported.stderr
  assert "help:" in reported.stderr, reported.stderr
  let fixed = lint(file, rule, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == expected
  assert_checked(file)
  let again = lint(file, rule, [])?
  assert again.status.exited_with(0), again.stderr
}

test test_value_pipeline_refuses_effect_order_mutable_inputs_optional_calls_and_annotations { |ctx|
  let root = test.temp_dir(ctx, name: "value-pipeline-refusal")?
  let file = fp"{root}/case.xsh"
  for source in [
    r"""proc mark(value: Int) [] -> Int { print $value; value }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let selected = outer(mark(1), mark(2))
""",
    r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
var prefix = 1
let selected = outer(prefix, inner(2))
""",
    r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let temporary: Int = inner(2)
let selected = outer(10, temporary)
""",
    r"""pure other() -> Str { "other" }
let receiver: Str? = null
let selected = receiver?.replace("x", with: other())
""",
  ] {
    assert_unchanged(file, "lint.prefer-value-pipeline", source, advised: false)
  }

  # A commented argument still earns advice, but no edit.
  assert_unchanged(
    file,
    "lint.prefer-value-pipeline",
    r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let selected = outer(10, # keep this explanation
  inner(2))
""",
    advised: true,
  )

  # Observe the evaluation order and optional short-circuit in bounded scripts.
  assert_unchanged(
    file,
    "lint.prefer-value-pipeline",
    r"""proc mark(value: Int) [] -> Int { print $value; value }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let selected = outer(mark(1), mark(2))
print $selected
""",
    advised: false,
  )
  assert_output(file, [], "1\n2\n3\n")
  assert_unchanged(
    file,
    "lint.prefer-value-pipeline",
    r"""proc other() -> Str { print "called"; "other" }
let receiver: Str? = null
let selected = receiver?.replace("x", with: other())
print (selected ?? "missing")
""",
    advised: false,
  )
  assert_output(file, [], "missing\n")
}

test test_value_pipeline_positive_controls_preserve_values_and_converge { |ctx|
  let root = test.temp_dir(ctx, name: "value-pipeline-positive")?
  let file = fp"{root}/case.xsh"
  file.write(r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let selected = outer(10, inner(2))
print $selected
""")
  assert_checked(file)
  assert_output(file, [], "13\n")
  assert_repaired(
    file,
    "lint.prefer-value-pipeline",
    r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let selected = inner(2) |> outer(10, _)
print $selected
""",
  )
  assert_output(file, [], "13\n")

  file.write(r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let prefix = 1
let selected = outer(prefix, inner(2))
print $selected
""")
  assert_checked(file)
  assert_output(file, [], "4\n")
  assert_repaired(
    file,
    "lint.prefer-value-pipeline",
    r"""pure inner(value: Int) -> Int { value + 1 }
pure outer(prefix: Int, value: Int) -> Int { prefix + value }
let prefix = 1
let selected = inner(2) |> outer(prefix, _)
print $selected
""",
  )
  assert_output(file, [], "4\n")
}

test test_signature_cli_preserves_comments_advanced_options_and_entry_context { |ctx|
  let root = test.temp_dir(ctx, name: "signature-cli-refusal")?
  let file = fp"{root}/case.xsh"
  assert_unchanged(
    file,
    "lint.prefer-signature-cli",
    r"""type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  # Preserve the options explanation.
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", default: 4, help: "Int, default: 4"}})?
  print $jobs
}
""",
    advised: true,
  )
  let reported = lint(file, "lint.prefer-signature-cli", [])?
  assert "no automatic fix: the entry contains documentation or comments" in reported.stderr, reported.stderr
  for source in [
    r"""type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", short: "j", default: 4, help: "Int, default: 4"}})?
  print $jobs
}
""",
    r"""type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  # Preserve the options explanation.
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", default: 4, help: "Int, default: 4"}})?
  print ${argv.len()} $jobs
}
""",
    r"""let initialized = time.now()
type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  # Preserve the options explanation.
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", default: 4, help: "Int, default: 4"}})?
  print $jobs
}
""",
    r"""type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  # Preserve the options explanation.
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", default: 4, help: "Number of workers"}})?
  print $jobs
}
""",
  ] {
    assert_unchanged(file, "lint.prefer-signature-cli", source, advised: false)
  }
}

test test_signature_cli_positive_control_preserves_default_and_explicit_option { |ctx|
  let root = test.temp_dir(ctx, name: "signature-cli-positive")?
  let file = fp"{root}/case.xsh"
  file.write(r"""type Options = {jobs: Int}
proc main(...argv: List[Str]) [error] {
  let {jobs}: Options = cli.parse(argv, {jobs: {kind: "Int", default: 4, help: "Int, default: 4"}})?
  print $jobs
}
""")
  assert_checked(file)
  assert_output(file, [], "4\n")
  assert_output(file, ["--jobs", "7"], "7\n")
  assert_repaired(
    file,
    "lint.prefer-signature-cli",
    r"""type Options = {jobs: Int}
cli main(jobs: Int = 4) [error] {  print $jobs
}
""",
  )
  assert_output(file, [], "4\n")
  assert_output(file, ["--jobs", "7"], "7\n")
}
