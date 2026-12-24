# CLI-observable loop refusal cases from crates/xsht/tests/lint.rs.
# Parser-only shadowing, return and unknown-method controls remain in Rust.
type Captured = {status: Status, stdout: Str, stderr: Str}

proc lint(file: Path, rule: Str, args: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @args $file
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

proc assert_output(file: Path, expected: Str) [process, env, error] {
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stderr == "", ran.stderr
  assert ran.stdout == expected, ran.stdout
}

proc assert_repaired(file: Path, rule: Str, source: Str, expected: Str, output: Str) [fs, process, env, error] {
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

test test_list_comprehension_refuses_nested_accumulator_dependencies_and_layout { |ctx|
  let root = test.temp_dir(ctx, name: "loop-refusal")?
  let file = fp"{root}/case.xsh"
  for source in [
    r"""let groups = [[1, 2]]
var values: List[Int] = []
for batch in groups {
  for value in values {
    values = values.push(value)
  }
}
""",
    r"""let groups = [[1, 2]]
var values: List[Int] = []
for batch in groups {
  for value in batch {
    print $value
    values = values.push(value)
  }
}
""",
    r"""let groups = [[1, 2]]
var values: List[Int] = []
for batch in groups {
  for value in batch {
    # résumé
    values = values.push(value)
  }
}
""",
    r"""let groups = [[1, 2]]
var values: List[Int] = []
for batch in groups {
  for value in batch {
    if values.len() == 0 {
      values = values.push(value)
    }
  }
}
""",
  ] {
    assert_retained(file, "lint.prefer-list-comp", source)
  }
}

test test_map_entry_iteration_refuses_mutability_annotations_and_comments { |ctx|
  let root = test.temp_dir(ctx, name: "map-entry-refusal")?
  let file = fp"{root}/case.xsh"
  for source in [
    r"""var counts = map.empty().set("one", 1)
for key in counts.keys() {
    let count = counts.get(key)?
    counts["other"] = count
}
""",
    r"""var counts = map.empty().set("one", 1)
for key in counts.keys() {
    let count: Int = counts.get(key)?
    print $count
}
""",
    r"""var counts = map.empty().set("one", 1)
for key in counts.keys() {
    let count = counts.get(key)? # explains lookup
    print $count
}
""",
    r"""let counts: Map[Int] = map.empty().set("one", 1)
for key in counts.keys() {
    let count: Int = counts.get(key)?
    print $count
}
""",
    r"""let counts: Map[Int] = map.empty().set("one", 1)
for key in counts.keys() {
    let count = counts.get(key)? # explains lookup
    print $count
}
""",
  ] {
    assert_retained(file, "lint.prefer-map-entry-iteration", source)
  }
}

test test_loop_lint_positive_controls_preserve_execution_and_converge { |ctx|
  let root = test.temp_dir(ctx, name: "loop-positive")?
  let file = fp"{root}/case.xsh"
  assert_repaired(
    file,
    "lint.prefer-list-comp",
    r"""let groups = [[1, 2]]
var values: List[Int] = []
for batch in groups {
  for value in batch {
    values = values.push(value)
  }
}
print (values.len()) (values[0]) (values[1])
""",
    r"""let groups = [[1, 2]]
var values: List[Int] = [
  value
  for batch in groups
  for value in batch
]
print (values.len()) (values[0]) (values[1])
""",
    "2 1 2\n",
  )
  assert_repaired(
    file,
    "lint.prefer-map-entry-iteration",
    r"""let counts: Map[Int] = map.empty().set("one", 1)
for key in counts.keys() {
    let count = counts.get(key)?
    print $count
}
""",
    r"""let counts: Map[Int] = map.empty().set("one", 1)
for {key, value: count} in counts {
    print $count
}
""",
    "1\n",
  )
}
