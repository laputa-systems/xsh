type OutputPolicy = {kind: Str, value: Str?}

type Example = {
  path: Str,
  args: List[Str]?,
  expected_status: Int,
  stdout: OutputPolicy,
  stderr: OutputPolicy,
  trace: Bool?,
  requires_net: Bool?,
  skip: Bool?,
}

type Catalog = {examples: List[Any]}

proc output_policy(raw: Any) [error] -> OutputPolicy {
  let kind = json.get(raw, ["kind"])?.require(Str)?
  let value = if kind in ["exact", "contains"] { json.get(raw, ["value"])?.require(Str)? } else { null }
  OutputPolicy(kind:, value:)
}

proc example(raw: Any) [error] -> Example {
  let args = json.get(raw, ["args"], []).require(List[Str])?
  Example(
    path: json.get(raw, ["path"])?.require()?,
    args:,
    expected_status: json.get(raw, ["expected_status"])?.require()?,
    stdout: output_policy(json.get(raw, ["stdout"])?),
    stderr: output_policy(json.get(raw, ["stderr"])?),
    trace: json.get(raw, ["trace"], false).require(Bool)?,
    requires_net: json.get(raw, ["requires_net"], false).require(Bool)?,
    skip: json.get(raw, ["skip"], false).require(Bool)?,
  )
}

pure known_policy(policy: OutputPolicy) -> Bool {
  match policy.kind {
    "exact" | "contains" => policy.value != null
    "empty" | "any" => true
    else => false
  }
}

proc catalog() [fs, error] -> List[Example] {
  let items = json.read(p"examples/catalog.json")?.require(Catalog)?.examples
  var cases: List[Example] = []
  for item in items { cases = cases + [example(item)] }
  var paths = []
  for case in cases {
    assert case.path.starts_with("examples/") and case.path.ends_with(".xsh"), case.path
    assert ! (case.path in paths), case.path
    assert fp"{case.path}".is_file()?, case.path
    assert case.expected_status >= 0 and case.expected_status <= 2147483647, case.path
    assert known_policy(case.stdout) and known_policy(case.stderr), case.path
    paths = [@paths, case.path]
  }

  let disk = fs.children(p"examples", stat: false, ordered: true)?
    |> where .name.ends_with(".xsh")
    |> map { |entry| f"examples/{entry.name}" }
    |> collect()
  assert (paths |> sort) == disk
  cases
}

pure matches_output(policy: OutputPolicy, actual: Str) -> Bool {
  match policy.kind {
    "exact" => (policy.value ?? "") == actual
    "contains" => (policy.value ?? "") in actual
    "empty" => actual == ""
    "any" => true
    else => false
  }
}

pure script_arguments(case: Example, scratch: Path) -> List[Str] {
  let extra = case.args ?? []
  return [case.path] when extra.is_empty()
  # Preserve the database option while keeping the demonstration's writes
  # in this case's own scratch directory, including when two tests run at once.
  if case.path == "examples/sqlite-settings.xsh" {
    let isolated = extra |> map { |arg|
      if arg == "target/sqlite-settings.sqlite" { f"{scratch}" } else { arg }
    } |> collect()
    return [case.path, "--", @isolated]
  }

  [case.path, "--", @extra]
}

test test_example_corpus_runs_with_expected_output { |ctx|
  let scratch = test.temp_path(ctx, name: "sqlite-settings.sqlite")
  cd (ctx.file.parent().parent().parent()) {
    for case in catalog() {
      continue when case.skip ?? false
      let output = run.capture --bytes ${ctx.xsh_bin} @(script_arguments(case, scratch))
      assert output.status.exited_with(case.expected_status), f"{case.path}: {output.stderr.utf8() ?? output.stderr.base64()}"
      assert matches_output(case.stdout, output.stdout as Str), case.path
      assert matches_output(case.stderr, output.stderr as Str), case.path
    }
  }
}

test test_examples_have_timed_trace_output { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let scratch = test.temp_path(ctx, name: "sqlite-settings.sqlite")
  cd (ctx.file.parent().parent().parent()) {
    for case in catalog() {
      guard case.trace ?? false else { continue }
      let output = run.capture --bytes $xsht trace @(script_arguments(case, scratch))
      assert output.status.exited_with(0), case.path
      let stderr = output.stderr as Str
      assert "trace summary" in stderr, case.path
      assert "script duration" in stderr, case.path
      assert "function calls (duration µs)" in stderr, case.path
      assert "hot commands (top 10 by total µs)" in stderr, case.path
      assert "┌" in stderr and "│" in stderr, case.path
      assert "p50" in stderr or "none" in stderr, case.path
      assert ! ("kind=script.enter" in stderr), case.path
    }
  }
}

test test_example_corpus_is_formatted { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  cd (ctx.file.parent().parent().parent()) {
    let paths = catalog() |> map .path |> collect()
    let output = run.capture --bytes $xsht fmt --check @paths
    assert output.status.exited_with(0), output.stderr.utf8() ?? output.stderr.base64()
    assert output.stdout == b""
    assert output.stderr == b""
  }
}

test test_example_corpus_lints_without_warnings { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  cd (ctx.file.parent().parent().parent()) {
    let paths = catalog() |> map .path |> collect()
    let output = run.capture --bytes $xsht lint @paths
    assert output.status.exited_with(0), output.stderr.utf8() ?? output.stderr.base64()
    assert output.stdout == b""
    let stderr = output.stderr as Str
    if stderr != "" {
      let lines = stderr.split("\n")
      assert lines.len() == 2 and lines[1] == "", stderr
      let words = lines[0].split(" ")
      assert words.len() >= 5, stderr
      assert words[0] == "xsht" and words[1] == "lint:", stderr
      assert words[2] as Int >= 0, stderr
      assert words[3] in ["file", "files"] and words[4] == "in", stderr
      assert " (thread time by stage: " in lines[0], stderr
    }
  }
}

test test_example_runtime_cases_cover_every_example_script { |ctx|
  cd (ctx.file.parent().parent().parent()) {
    let _ = catalog()
  }
}
