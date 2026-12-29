# CLI-observable counterparts of lint_needless_annotation_tests.rs.
# The source-only and synthetic checked-facts tests remain in Rust.
type Captured = {status: Status, stdout: Str, stderr: Str}

const rule = "lint.needless-annotation"

proc lint(file: Path, arguments: List[Str]) [process, env, error] -> Result[Captured] {
  cd (file.parent()) {
    run.capture --text "xsht" lint --only $rule @arguments $file
  }?
}

proc assert_checked(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

proc assert_removals(file: Path, source: Str, expected: Str, reported_lines: List[Str]) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  let reported = lint(file, [])?
  assert reported.status.exited_with(1), reported.stderr
  assert reported.stderr.split("warn[lint.needless-annotation]").len() == reported_lines.len() + 1, reported.stderr
  assert reported.stderr.split("help: remove needless annotation\n").len() == reported_lines.len() + 1, reported.stderr
  for line in reported_lines {
    assert line in reported.stderr, reported.stderr
  }

  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == expected, source
  assert_checked(file)
  let again = lint(file, [])?
  assert again.status.exited_with(0), again.stderr
}

proc assert_retained(file: Path, source: Str) [fs, process, env, error] {
  file.write(source)
  assert_checked(file)
  let reported = lint(file, [])?
  assert reported.status.exited_with(0), reported.stderr
  assert rule not in reported.stderr, reported.stderr
  let fixed = lint(file, ["--fix"])?
  assert fixed.status.exited_with(0), fixed.stderr
  assert file.read_text()? == source, source
}

test test_needless_annotation_distinguishes_inferred_bindings_and_widening { |ctx|
  let root = test.temp_dir(ctx, name: "annotation-widening")?
  let file = fp"{root}/case.xsh"
  let source = r"""proc show(count: Int, name: Str) {
  let total: Int = count + 1
  let label: Str = name.trim()
  print $total $label
}
"""
  let expected = source.replace("total: Int", with: "total").replace("label: Str", with: "label")
  assert_removals(file, source, expected, ["let total: Int = count + 1", "let label: Str = name.trim()"])
  assert_retained(
    file,
    r"""type Port = Int range 1..=65535

proc show(port: Port, ports: List[Port], names: NonEmpty[Str], rel: RelPath) {
  let number: Int = port
  let numbers: List[Int] = ports
  let listed: List[Str] = names
  let place: Path = rel
  let maybe: Int? = number
  let either: Union[Int, Str] = number
  print $number (numbers.len()) (listed.len()) $place (maybe ?? 0) (either is Int)
}
""",
  )
}

test test_needless_annotation_preserves_dynamic_handles_and_typed_discards { |ctx|
  let root = test.temp_dir(ctx, name: "annotation-handles")?
  let file = fp"{root}/case.xsh"
  assert_retained(
    file,
    r"""proc greet() {
  print "hi"
}

pure twice(count: Int) -> Int {
  count * 2
}

let action: Proc = greet
let scale: Pure = twice
let _ = action.call()
let _ = scale.call(2)
""",
  )
  assert_retained(
    file,
    r"""let names = ["printf"]
let paths = [p"printf"]
let _: Command = process.command_argv("printf", names)
let _: Command = process.command_argv(p"printf", paths)
""",
  )
  let source = r"""let names = ["printf"]
let command: Command = process.command_argv("printf", names)
"""
  assert_removals(
    file,
    source,
    source.replace("command: Command", with: "command"),
    ["let command: Command = process.command_argv"],
  )
}

test test_needless_annotation_preserves_dynamic_list_call_boundary { |ctx|
  let root = test.temp_dir(ctx, name: "annotation-list-boundary")?
  let file = fp"{root}/case.xsh"
  let source = r"""pure row() -> Record { {value: 1} }
pure measure(rows: List[Any]) -> Int { rows.len() }
pure lookup() -> Int {
  let raw: Any = 1
  let one: List[Any] = [raw]
  let rows: List[Any] = [row()]
  measure(rows) + one.len()
}
"""
  let expected = source.replace("one: List[Any]", with: "one")
  assert_removals(file, source, expected, ["let one: List[Any] = [raw]"])
  file.write(source.replace("let rows: List[Any]", with: "let rows"))
  let rejected = run.capture --text "xsht" check $file
  assert rejected.status.exited_with(2), rejected.stderr
  assert "err[check.type-mismatch]" in rejected.stderr, rejected.stderr
  assert "expected List[Any], found List[Record]" in rejected.stderr, rejected.stderr
}
