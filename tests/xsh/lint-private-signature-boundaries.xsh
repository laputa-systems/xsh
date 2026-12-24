# Public CLI counterparts of the private signature boundary cases in lint.rs.
# The checker-rejected Unit expression, undocumented export and dynamic
# callable contract stay in Rust. Recursive witness bodies are never run.
type Captured = {status: Status, stdout: Str, stderr: Str}

proc project(ctx: TestContext) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name: "signature-boundaries")?
  fp"{root}/xsht-config.ini".write(
    "[lint]\nprefer-inferred-pure-returns = true\nprefer-inferred-private-effects = true\n",
  )
  Ok(fp"{root}/case.xsh")
}

proc lint(file: Path, rule: Str, arguments: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @arguments $file
  }?
}

proc assert_checked(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

proc assert_retained(file: Path, rule: Str, source: Str) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  let reported = lint(file, rule, [])?
  assert reported.status.exited_with(0), reported.stderr
  assert rule not in reported.stderr, reported.stderr
  let fixed = lint(file, rule, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == source, source
}

proc assert_output(file: Path, output: Str) [process, env, error] {
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stderr == "", ran.stderr
  assert ran.stdout == output, ran.stdout
}

proc assert_inferred(file: Path, rule: Str, source: Str, expected: Str, output: Str) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  assert_output(file, output)
  let reported = lint(file, rule, [])?
  assert reported.status.exited_with(1), reported.stderr
  assert reported.stderr.split(f"warn[{rule}]").len() == 2, reported.stderr
  let fixed = lint(file, rule, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == expected, source
  assert_checked(file)
  assert_output(file, output)
  let again = lint(file, rule, [])?
  assert again.status.exited_with(0), again.stderr
}

test test_inferred_pure_return_keeps_context_conversions_recursion_and_exports { |ctx|
  let file = project(ctx)?
  for source in [
    r"""pure empty() -> List[Int] { [] }
let values = empty()
""",
    r"""type Item = {name: Str}
pure item() -> Item { {name: "ready"} }
let selected = item()
""",
    r"""type Item = {name: Str}
pure items() -> List[Item] { [{name: "ready"}] }
let selected = items()
""",
    r"""pure structural() -> Record { {name: "ready"} }
let selected = structural()
""",
    r"""pure wrapped() -> Result[Int] { 1 }
let selected = wrapped()
""",
    r"""pure converted() -> Path { "." }
let selected = converted()
""",
    r"""pure recursive(value: Int) -> Int { recursive(value) }
let selected = recursive(1)
""",
    r"""##! Public result.
## Returns the visible value.
export pure visible() -> Int { 1 }
""",
  ] {
    assert_retained(file, "lint.prefer-inferred-pure-return", source)
  }
}

test test_inferred_private_effects_keep_bounds_entrypoints_exports_and_cycles { |ctx|
  let file = project(ctx)?
  for source in [
    r"""proc deliberate() [time] -> Int { 42 }
""",
    r"""proc main() [time] -> Int { let _ = time.now(); 42 }
""",
    r"""cli main(count: Int) [time] { let _ = time.now(); print $count }
""",
    r"""test registered [error] { assert true, "checked" }
""",
    r"""##! Public boundary.
## Clock.
export proc published() [time] -> Int { let _ = time.now(); 42 }
""",
    r"""proc spin(count: Int) [time] -> Int {
  if count == 0 { return 0 }
  spin(count - 1)
}
""",
    r"""proc ping(count: Int) [time] -> Int {
  if count == 0 { return 0 }
  pong(count - 1)
}
proc pong(count: Int) -> Int { ping(count) }
""",
  ] {
    assert_retained(file, "lint.prefer-inferred-private-effects", source)
  }
}

test test_private_signature_positive_controls_preserve_execution_and_converge { |ctx|
  let file = project(ctx)?
  assert_inferred(
    file,
    "lint.prefer-inferred-pure-return",
    r"""pure assertion() -> Unit { let _ = false }
assertion()
""",
    r"""pure assertion() { let _ = false }
assertion()
""",
    "",
  )
  assert_inferred(
    file,
    "lint.prefer-inferred-pure-return",
    r"""pure concrete() -> Path { p"." }
let selected = concrete()
print $selected
""",
    r"""pure concrete() { p"." }
let selected = concrete()
print $selected
""",
    ".\n",
  )
  assert_inferred(
    file,
    "lint.prefer-inferred-pure-return",
    r"""pure visible() -> Int { 1 }
print (visible())
""",
    r"""pure visible() { 1 }
print (visible())
""",
    "1\n",
  )
  assert_inferred(
    file,
    "lint.prefer-inferred-private-effects",
    r"""proc deliberate() [time] -> Int { let _ = time.now(); 42 }
print (deliberate())
""",
    r"""proc deliberate() -> Int { let _ = time.now(); 42 }
print (deliberate())
""",
    "42\n",
  )
}
