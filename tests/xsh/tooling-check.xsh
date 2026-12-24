const result_match_handler = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  match fallible() {
    Ok(value) => { print ${value} }
    Err(err) => { return Err(err) }
  }
  return Ok()
}

proc fallible() [error] -> Result[Str] {
  return "ok"
}
"""

const unchecked_boundary = r"""
type Row = {name: Str}
let row: Row = json.decode("{\"name\":\"demo\"}")?
"""

# Writes each `files` entry, a path below the project root and its text, into
# a fresh directory.
proc project(ctx: TestContext, files: Map[Str, Str]) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name: "project")?
  for name in files.keys() {
    let file = fp"{root}/{name}"
    file.parent().mkdir()
    file.write(files[name])
  }

  Ok(root)
}

# What `xsht check` or `xsht lint` printed on standard error before its
# closing timing line.
pure diagnostics(stderr: Str) -> Str {
  let found = rx"(?s)^(.*)xsht [a-z]+: [0-9]+ files? in [^\n]* \(thread time by stage: [^\n]*\n$".captures(stderr)
  if found.len() == 2 { found[1] } else { f"no timing line: {stderr}" }
}

# Requires `xsht check TARGET`, run in a project of `files`, to succeed with
# nothing on standard output and no diagnostics.
proc expect_clean_check(ctx: TestContext, files: Map[Str, Str], target: Str) [fs, process, env, error] {
  let root = project(ctx, files)?
  cd (root) {
    let checked = run.capture --text "xsht" check $target
    assert checked.status.exited_with(0), checked.stderr
    assert checked.stdout == ""
    assert diagnostics(checked.stderr) == "", checked.stderr
  }
}

# Requires `xsht check TARGET`, run in a project of `files`, to succeed.
proc expect_check_passes(ctx: TestContext, files: Map[Str, Str], target: Str) [fs, process, env, error] {
  let root = project(ctx, files)?
  cd (root) {
    let checked = run.capture --text "xsht" check $target
    assert checked.status.exited_with(0), checked.stderr
  }
}

test test_check_uses_shared_pipeline {
  let checked = run.capture --text "xsht" check tests/fixtures/runtime/cli-simple.xsh
  assert checked.status.exited_with(0), checked.stderr
  assert checked.stdout == ""
  assert diagnostics(checked.stderr) == "", checked.stderr
}

test test_check_defaults_to_current_directory_and_respects_excludes { |ctx|
  let root = project(
    ctx,
    {"ok.xsh": "let value = 1\n", "ignored/bad.xsh": "let =\n", "xsht-config.ini": "exclude = ignored/**\n"},
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check
    assert checked.status.exited_with(0), checked.stderr
    assert checked.stdout == ""
    assert diagnostics(checked.stderr) == "", checked.stderr
  }
}

test test_check_accepts_directories_and_reports_failures { |ctx|
  let root = project(ctx, {"scripts/ok.xsh": "let value = 1\n", "scripts/bad.xsh": "let =\n"})?
  cd (root) {
    let checked = run.capture --text "xsht" check scripts
    assert checked.status.exited_with(2), checked.stderr
    assert checked.stdout == ""
    assert "parse.expected-ident" in checked.stderr, checked.stderr
  }
}

test test_check_dynamic_boundaries_are_default { |ctx|
  let file = test.temp_file(ctx, name: "boundary.xsh", contents: bytes.from_text(unchecked_boundary))?
  let strict = run.capture --text "xsht" check --strict $file
  assert strict.status.exited_with(2), strict.stderr
  assert "`xsht check --strict` was removed" in strict.stderr, strict.stderr

  let normal = run.capture --text "xsht" check $file
  assert normal.status.exited_with(2), normal.stderr
  assert "err[check.dynamic-boundary]" in normal.stderr, normal.stderr
}

test test_check_strict_option_reports_default_dynamic_policy_before_loading { |ctx|
  let root = test.temp_dir(ctx, name: "removed-option")?
  cd (root) {
    let strict = run.capture --text "xsht" check --strict missing.xsh
    assert strict.status.exited_with(2), strict.stderr
    assert strict.stdout == ""
    assert "`xsht check --strict` was removed" in strict.stderr, strict.stderr
    assert "dynamic boundaries are checked by default" in strict.stderr, strict.stderr
    assert "failed to read" not in strict.stderr, strict.stderr
  }

  let help = run.capture --text "xsht" check --help
  assert help.status.exited_with(0), help.stderr
  assert "--strict" not in help.stdout, help.stdout
}

test test_check_dynamic_boundary_rejects_disk_fixture_without_annotation_writes { |ctx|
  let source = p"tests/fixtures/sema/invalid/unchecked-json-boundary.xsh".read_text()?
  let root = project(ctx, {"boundary.xsh": source})?
  cd (root) {
    let checked = run.capture --text "xsht" check --annotate boundary.xsh
    assert checked.status.exited_with(2), checked.stderr
    assert checked.stdout == ""
    assert "err[check.dynamic-boundary]" in checked.stderr, checked.stderr
  }

  assert fp"{root}/boundary.xsh".read_text()? == source
}

test test_check_annotate_rewrites_safe_annotations { |ctx|
  let file = test.temp_file(
    ctx,
    name: "annotate.xsh",
    contents: bytes.from_text(r"""
##! Annotation fixture module.

let count=1
var names=["a", "b"]
let _ = process.command_argv("echo", ["ok"])
let data: Any = json.decode("{}")?
let row = {name: "demo"}
## Exposes a demonstration label.
export let label="demo"
proc local(input = Path(".")) {}
## Runs the entry.
export proc entry(flag = true) {}
"""),
  )?
  let annotated = run.capture --text "xsht" check --annotate $file
  assert annotated.status.exited_with(0), annotated.stderr
  assert annotated.stdout == ""
  assert diagnostics(annotated.stderr) == "", annotated.stderr
  assert file.read_text()? == """

    ##! Annotation fixture module.

    let count=1
    var names=[\"a\", \"b\"]
    let _ = process.command_argv(\"echo\", [\"ok\"])
    let data: Any = json.decode(\"{}\")?
    let row = {name: \"demo\"}
    ## Exposes a demonstration label.
    export let label: Str =\"demo\"
    proc local(input: Path = Path(\".\")) {}
    ## Runs the entry.
    export proc entry(flag: Bool = true) -> Result[Unit, Error] {}

    """
}

test test_check_annotate_locals_rewrites_local_shapes { |ctx|
  let file = test.temp_file(
    ctx,
    name: "annotate-locals.xsh",
    contents: bytes.from_text("""
let count = 1
let names = ["a", "b"]
let command = process.command_argv("echo", names)
"""),
  )?
  let annotated = run.capture --text "xsht" check --annotate=locals $file
  assert annotated.status.exited_with(0), annotated.stderr
  assert annotated.stdout == ""
  assert diagnostics(annotated.stderr) == "", annotated.stderr
  assert file.read_text()? == """

    let count = 1
    let names: List[Str] = [\"a\", \"b\"]
    let command: Command = process.command_argv(\"echo\", names)

    """
}

test test_check_annotate_preserves_imported_generic_aliases { |ctx|
  let root = project(
    ctx,
    {
      "identity.xsh": r"""##! Generic identity module.
## Returns its input unchanged.
export pure identity(value) {
  value
}
""",
      "main.xsh": r"""use identity as shared
let generic = shared.identity
let integer = generic(42)
let text = generic("demo")
print $integer
print $text
""",
    },
  )?
  cd (root) {
    let annotated = run.capture --text "xsht" check --annotate=locals main.xsh
    assert annotated.status.exited_with(0), annotated.stderr
    assert annotated.stdout == ""
    assert diagnostics(annotated.stderr) == "", annotated.stderr

    let source = p"main.xsh".read_text()?
    assert "generic: Pure" not in source, source
    let output = run.capture --text "xsh" main.xsh
    assert output.status.exited_with(0), output.stderr
    assert output.stdout == "42\ndemo\n"

    let repeated = run.capture --text "xsht" check --annotate=locals main.xsh
    assert repeated.status.exited_with(0), repeated.stderr
    assert repeated.stdout == ""
    assert diagnostics(repeated.stderr) == "", repeated.stderr
    assert p"main.xsh".read_text()? == source
  }
}

test test_check_annotate_uses_call_result_types { |ctx|
  let root = project(
    ctx,
    {
      "main.xsh": r"""pure identity(value) {
  value
}
pure singleton(value: Int) -> List[Int] {
  [value]
}
pure defaulted(value: Int = 1) -> List[Int] {
  [value]
}
let generic_result = identity([42])
let scalar_result = identity(7)
let direct_result = singleton(41)
let defaulted_result = defaulted()
print ${generic_result[0]}
print $scalar_result
print ${direct_result[0]}
print ${defaulted_result[0]}
""",
    },
  )?
  cd (root) {
    let annotated = run.capture --text "xsht" check --annotate=locals main.xsh
    assert annotated.status.exited_with(0), annotated.stderr
    assert annotated.stdout == ""
    assert diagnostics(annotated.stderr) == "", annotated.stderr

    let source = p"main.xsh".read_text()?
    assert "let generic_result: List[Int] = identity([42])" in source, source
    assert "let scalar_result:" not in source, source
    assert "let direct_result: List[Int] = singleton(41)" in source, source
    assert "let defaulted_result: List[Int] = defaulted()" in source, source
    let output = run.capture --text "xsh" main.xsh
    assert output.status.exited_with(0), output.stderr
    assert output.stdout == "42\n7\n41\n1\n"
  }
}

test test_check_annotate_uses_exact_configured_classes { |ctx|
  let source = """
##! Configured annotation fixture module.

let names = ["a", "b"]
## Exposes a demonstration label.
export let label = "demo"
proc local(input = Path(".")) {}
"""
  let root = project(ctx, {"xsht-config.ini": "[check]\nannotate = locals\n  exports\n", "main.xsh": source})?
  cd (root) {
    let annotated = run.capture --text "xsht" check --annotate main.xsh
    assert annotated.status.exited_with(0), annotated.stderr
    assert annotated.stdout == ""
    assert diagnostics(annotated.stderr) == "", annotated.stderr
  }

  assert fp"{root}/main.xsh".read_text()? == """
##! Configured annotation fixture module.

let names: List[Str] = ["a", "b"]
## Exposes a demonstration label.
export let label: Str = "demo"
proc local(input = Path(".")) {}
"""
}

test test_check_annotate_skips_unsafe_or_unhelpful_types { |ctx|
  let source = """let {name} = {name: "demo"}
let data = json.decode("{}")?
let row = {name: "demo"}
"""
  let file = test.temp_file(ctx, name: "annotate-skips.xsh", contents: bytes.from_text(source))?
  let annotated = run.capture --text "xsht" check --annotate=locals $file
  assert annotated.status.exited_with(0), annotated.stderr
  assert annotated.stdout == ""
  assert diagnostics(annotated.stderr) == "", annotated.stderr
  assert file.read_text()? == source
}

test test_check_annotate_rewrites_only_requested_script { |ctx|
  let helper = "##! Annotate helper module.\n## Exposes the imported value.\nexport let value = 1\n"
  let root = project(
    ctx,
    {"helper.xsh": helper, "main.xsh": "use helper\nproc local(input = Path(\".\")) {}\nlet names = [\"a\"]\n"},
  )?
  let annotated = run.capture --text "xsht" check --annotate fp"{root}/main.xsh"
  assert annotated.status.exited_with(0), annotated.stderr
  assert annotated.stdout == ""
  assert diagnostics(annotated.stderr) == "", annotated.stderr
  assert fp"{root}/helper.xsh".read_text()? == helper
  assert fp"{root}/main.xsh".read_text()? == "use helper\nproc local(input: Path = Path(\".\")) {}\nlet names = [\"a\"]\n"
}

test test_check_annotate_does_not_write_on_dynamic_boundary_errors { |ctx|
  let file = test.temp_file(ctx, name: "annotate-boundary.xsh", contents: bytes.from_text(unchecked_boundary))?
  let annotated = run.capture --text "xsht" check --annotate $file
  assert annotated.status.exited_with(2), annotated.stderr
  assert "err[check.dynamic-boundary]" in annotated.stderr, annotated.stderr
  assert file.read_text()? == unchecked_boundary
}

test test_check_annotate_keeps_the_layout_of_the_file { |ctx|
  let source = """proc  local(input  = Path("."),
     source= Path(".") ) {   }


let names   =   [ "a" ]   # kept
"""
  let root = project(ctx, {"xsht-config.ini": "[check]\nannotate = locals\n  params\n\n[format]\nline-width = 20\n", "main.xsh": source})?
  cd (root) {
    let annotated = run.capture --text "xsht" check --annotate main.xsh
    assert annotated.status.exited_with(0), annotated.stderr
  }

  assert fp"{root}/main.xsh".read_text()? == """proc  local(input: Path  = Path("."),
     source: Path = Path(".") ) {   }


let names: List[Str]   =   [ "a" ]   # kept
"""
}

test test_check_reveals_type_without_failing { |ctx|
  let file = test.temp_file(
    ctx,
    name: "reveal.xsh",
    contents: bytes.from_text("""
let names = ["a", "b"]
reveal_type(names)
"""),
  )?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  assert checked.stdout == ""
  assert "note[check.reveal-type]: revealed type: List[Str]" in checked.stderr, checked.stderr
}

test test_check_explains_nested_reveal_type_preparation_failures { |ctx|
  let block = "if true { reveal_type(1) }\n"
  let proc_body = "proc go() { reveal_type(1) }\n"
  let module_body = "##! Helper module.\n" + proc_body
  let root = project(
    ctx,
    {
      "block.xsh": block,
      "proc.xsh": proc_body,
      "main.xsh": "use helper\n",
      "helper.xsh": module_body,
    },
  )?
  cd (root) {
    for file in ["block.xsh", "proc.xsh", "main.xsh"] {
      let checked = run.capture --text "xsht" check $file
      assert checked.status.exited_with(2), checked.stderr
      assert checked.stdout == ""
      assert "note[check.reveal-type]: revealed type: Int" in checked.stderr, checked.stderr
      assert "err[compact.indexed-build]: cannot prepare code containing a nested `reveal_type`" in checked.stderr, checked.stderr
      assert "use a standalone top-level call in `xsht check`" in checked.stderr, checked.stderr
      assert "checker-only directive" in checked.stderr, checked.stderr
      if file == "block.xsh" {
        assert "top_level_boundary_blocker" in checked.stderr, checked.stderr
      } else {
        assert "call `reveal_type`" in checked.stderr, checked.stderr
      }
      if file == "main.xsh" {
        assert "helper.xsh:2:13" in checked.stderr, checked.stderr
      }
    }
    let machine = run.capture --text "xsht" check --format json block.xsh
    assert machine.status.exited_with(2), machine.stderr
    let rows = machine.stdout.lines()
    assert rows.len() == 1, machine.stdout
    let error = json.decode(rows[0])?.require(JsonDiagnostic)?
    assert error.code == "compact.indexed-build" and error.severity == "error", rows[0]
    assert error.message.starts_with("cannot prepare code containing a nested"), rows[0]
    assert error.file == "block.xsh", rows[0]
    assert error.labels.len() == 2, rows[0]
    assert error.labels[1].style == "secondary" and error.labels[1].text == "checker-only directive", rows[0]
    assert error.labels[1].file == "block.xsh", rows[0]
    assert error.notes == ["indexed IR could not encode `top_level_boundary_blocker`"], rows[0]
    assert error.fixes.is_empty(), rows[0]
    let annotated = run.capture --text "xsht" check --annotate block.xsh
    assert annotated.status.exited_with(2), annotated.stderr
    assert "cannot prepare code containing a nested `reveal_type`" in annotated.stderr, annotated.stderr
    assert p"block.xsh".read_text()? == block
  }
}

test test_check_nested_reveal_type_preserves_other_diagnostics { |ctx|
  let unrelated = r"""type Low = {min: Int}
var r: Int? = 3
var low = Low(min: 9)
if r != null {
  low = Low(min: if r < low.min { { defer { r = null }; r } } else { low.min })
}
print $low.min
reveal_type(1)
"""
  let root = project(
    ctx,
    {
      "wrong.xsh": "if true { reveal_type(1) }\nlet value: Int = \"wrong\"\n",
      "arity.xsh": "if true { reveal_type() }\n",
      "text.xsh": "# reveal_type(1)\nprint \"reveal_type(1)\"\n",
      "unrelated.xsh": unrelated,
    },
  )?
  cd (root) {
    let wrong = run.capture --text "xsht" check wrong.xsh
    assert wrong.status.exited_with(2), wrong.stderr
    assert "check.type-mismatch" in wrong.stderr, wrong.stderr
    assert "cannot prepare code containing a nested" not in wrong.stderr, wrong.stderr
    let arity = run.capture --text "xsht" check arity.xsh
    assert arity.status.exited_with(2), arity.stderr
    assert "check.arity" in arity.stderr, arity.stderr
    assert "cannot prepare code containing a nested" not in arity.stderr, arity.stderr
    let text = run.capture --text "xsht" check text.xsh
    assert text.status.exited_with(0), text.stderr
    assert "check.reveal-type" not in text.stderr, text.stderr
    let failed = run.capture --text "xsht" check unrelated.xsh
    assert failed.status.exited_with(2), failed.stderr
    assert "note[check.reveal-type]: revealed type: Int" in failed.stderr, failed.stderr
    assert "err[compact.indexed-build]" in failed.stderr, failed.stderr
    assert "checked record field disagrees with its contract" in failed.stderr, failed.stderr
    assert "cannot prepare code containing a nested" not in failed.stderr, failed.stderr
  }
}

test test_xsh_rejects_reveal_type { |ctx|
  test.expect(ctx, "reveal_type(1)\n", status: 2, stderr: ["err[check.reveal-type]"])?
}

test test_xsh_rejects_reveal_type_in_unused_and_imported_bodies { |ctx|
  test.expect(
    ctx,
    "proc unused() { let value = reveal_type(1) }\n",
    status: 2,
    stderr: ["err[check.reveal-type]"],
  )?

  let root = project(
    ctx,
    {
      "main.xsh": "use helper\n",
      "helper.xsh": "proc unused() { let value = reveal_type(1) }\n",
    },
  )?
  cd (root) {
    let rejected = run.capture --text "xsh" main.xsh
    assert rejected.status.exited_with(2), rejected.stderr
    assert "err[check.reveal-type]" in rejected.stderr, rejected.stderr
  }
}

test test_check_rejects_undefined_utility_commands { |ctx|
  let file = test.temp_file(ctx, name: "utility.xsh", contents: bytes.from_text("echo hi\n"))?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(2), checked.stderr
  assert checked.stdout == ""
  assert "err[check.unresolved-proc-command]" in checked.stderr, checked.stderr
  assert "unresolved proc command" in checked.stderr, checked.stderr
}

test test_check_ignores_xshi_config_aliases { |ctx|
  let config = """{
  aliases: [
    {name: "echo", source: "print"},
  ],
}
"""
  let home = project(ctx, {".config/xshi/config.xsh": config})?
  let file = test.temp_file(ctx, name: "alias.xsh", contents: bytes.from_text("echo hi\n"))?
  env ({HOME: home}) {
    let checked = run.capture --text "xsht" check $file
    assert checked.status.exited_with(2), checked.stderr
    assert checked.stdout == ""
    assert "err[check.unresolved-proc-command]" in checked.stderr, checked.stderr
  }

  assert ! fp"{home}/.local/share/xshi/history".exists()?
}

test test_check_accepts_indexed_result_match_handlers { |ctx|
  expect_clean_check(ctx, {"main.xsh": result_match_handler}, "main.xsh")
}

# These assert rendered source locations across files.
test test_check_attributes_imported_parse_error_to_its_source { |ctx|
  let root = project(
    ctx,
    {"main.xsh": "use helper as h\nprint tui.red()\n", "helper.xsh": "##! Helper.\nexport let value =\n"},
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check main.xsh
    assert checked.status.exited_with(2), checked.stderr
    assert "main.xsh:1:1" in checked.stderr, checked.stderr
    assert "helper.xsh:2:19" in checked.stderr, checked.stderr
    assert "parse.expected-expression" in checked.stderr, checked.stderr
    assert "<xsh-stdlib:" not in checked.stderr, checked.stderr
  }
}

test test_check_accepts_imported_lazy_default_with_embedded_module_loaded { |ctx|
  expect_clean_check(
    ctx,
    {
      "main.xsh": "use helper as h\nprint tui.red()\nlet value = h.scan()\n",
      "helper.xsh": "##! Helper.\n## Returns a value.\nexport pure scan(x: Int = 1 / 0) -> Int {\n  return x\n}\n",
    },
    "main.xsh",
  )
}

test test_check_reports_public_standard_call_name_at_user_source { |ctx|
  let root = project(ctx, {"main.xsh": "print tui.red(1)\n"})?
  cd (root) {
    let checked = run.capture --text "xsht" check main.xsh
    assert checked.status.exited_with(2), checked.stderr
    assert "check.arity" in checked.stderr, checked.stderr
    assert "main.xsh:1:15" in checked.stderr, checked.stderr
    assert "tui.red(1)" in checked.stderr, checked.stderr
    assert "<xsh-stdlib:" not in checked.stderr, checked.stderr
  }
}

test test_check_explicit_directory_uses_directory_config { |ctx|
  let root = project(
    ctx,
    {
      "xsht-config.ini": "exclude = project/bad.xsh\n",
      "project/xsht-config.ini": "",
      "project/bad.xsh": "let value =\n",
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check project
    assert checked.status.exited_with(2), checked.stderr
    assert "parse.expected-expression" in checked.stderr, checked.stderr
  }
}

# Explicit directory selection is a CLI discovery boundary: configured extra
# roots apply to the default scan, not to a directory the caller named.
test test_check_explicit_directory_does_not_expand_parent_config_includes { |ctx|
  let root = project(
    ctx,
    {
      "xsht-config.ini": "include = extra\n",
      "project/main.xsh": "let value = 1\n",
      "extra/bad.xsh": "let value =\n",
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check project
    assert checked.status.exited_with(0), checked.stderr
  }
}

type JsonLabel = {style: Str, file: Str, start_line: Int, start_column: Int, end_line: Int, end_column: Int, text: Str}
type JsonFix = {
  message: Str,
  file: Str,
  start_line: Int,
  start_column: Int,
  end_line: Int,
  end_column: Int,
  start_offset: Int,
  end_offset: Int,
  replacement: Str,
}
type JsonDiagnostic = {
  code: Str,
  severity: Str,
  message: Str,
  file: Str,
  start_line: Int,
  start_column: Int,
  end_line: Int,
  end_column: Int,
  labels: List[JsonLabel],
  notes: List[Str],
  helps: List[Str],
  fixes: List[JsonFix],
}

test test_check_format_json_writes_one_object_per_diagnostic { |ctx|
  let root = project(ctx, {"bad.xsh": "let n: Int? = 3\nlet m = n?\nprint $m\n"})?
  cd (root) {
    let checked = run.capture --text "xsht" check --format json bad.xsh
    assert checked.status.exited_with(2), checked.stderr
    assert diagnostics(checked.stderr) == "", checked.stderr
    let lines = checked.stdout.lines()
    assert lines.len() == 1, checked.stdout
    let found = json.decode(lines[0])?.require(JsonDiagnostic)?
    assert found.code == "check.try-result", lines[0]
    assert found.severity == "error", lines[0]
    assert found.message == "`?` does not apply to a value that may be null", lines[0]
    assert found.file == "bad.xsh", lines[0]
    assert [found.start_line, found.start_column, found.end_line, found.end_column] == [2, 9, 2, 11], lines[0]
    assert found.labels.len() == 1, lines[0]
    assert found.labels[0].style == "primary", lines[0]
    assert found.labels[0].text == "this value has type Int?, not Result", lines[0]
    assert found.notes.len() == 1 and found.notes[0].starts_with("the rule: `?`"), lines[0]
    assert found.helps == ["drop the `?`", "the line becomes: `let m = n`"], lines[0]
    assert found.fixes.len() == 1, lines[0]
    let fix = found.fixes[0]
    assert fix.message == "drop the `?`", lines[0]
    assert fix.replacement == "", lines[0]
    assert fix.file == "bad.xsh", lines[0]
    assert [fix.start_line, fix.start_column, fix.end_line, fix.end_column] == [2, 10, 2, 11], lines[0]
    let source = "let n: Int? = 3\nlet m = n?\nprint $m\n"
    let fixed = source[0..fix.start_offset] + fix.replacement + source[fix.end_offset..]
    assert fixed == "let n: Int? = 3\nlet m = n\nprint $m\n", fixed
  }
}

test test_check_format_is_given_once { |ctx|
  let root = project(ctx, {"ok.xsh": "print ok\n"})?
  cd (root) {
    let checked = run.capture --text "xsht" check --format json --format text ok.xsh
    assert checked.status.exited_with(2), checked.stderr
    assert checked.stdout == "", checked.stdout
    assert "`xsht check --format` may be given once" in checked.stderr, checked.stderr
  }
}

test test_check_summary_groups_directory_failures_by_code { |ctx|
  let root = project(ctx, {"project/parse.xsh": "let value =\n", "project/lower.xsh": result_match_handler})?
  cd (root) {
    let checked = run.capture --text "xsht" check --summary project
    assert checked.status.exited_with(2), checked.stderr
    assert "parse.expected-expression" in checked.stderr, checked.stderr
    assert "compact.indexed-build" not in checked.stderr, checked.stderr
    assert "xsht check summary:" in checked.stderr, checked.stderr
    assert "parse.expected-expression: 1" in checked.stderr, checked.stderr
  }
}

test test_check_directory_reports_diagnostics_from_skipped_roots { |ctx|
  let lowering_error = r"""##! Lowering error module.
type Low = {min: Int}
var r: Int? = 3
var low = Low(min: 9)
if r != null {
  low = Low(min: if r < low.min { { defer { r = null }; r } } else { low.min })
}
print $low.min
"""
  let root = project(
    ctx,
    {
      "entry.xsh": "use type_error\nuse missing_doc\nuse lowering_error\nprint \"clean\"\n",
      "type_error.xsh": "##! Module with a type error in an unused private function.\npure unused() -> Int { \"wrong\" }\n",
      "missing_doc.xsh": "##! Module missing an export doc.\nexport pure value() -> Int { 1 }\n",
      "lowering_error.xsh": lowering_error,
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check .
    assert checked.status.exited_with(2), checked.stderr
    assert "check.type-mismatch" in checked.stderr, checked.stderr
    assert "type_error.xsh" in checked.stderr, checked.stderr
    assert "check.missing-public-doc" in checked.stderr, checked.stderr
    assert "missing_doc.xsh" in checked.stderr, checked.stderr
    assert "compact.indexed-build" in checked.stderr, checked.stderr
    assert "lowering_error.xsh" in checked.stderr, checked.stderr
  }
}

test test_check_directory_accepts_indexed_result_match_handlers { |ctx|
  expect_clean_check(ctx, {"project/ok.xsh": "let value = 1\n", "project/bad.xsh": result_match_handler}, "project")
}

test test_check_top_level_user_imports_are_skippable_for_lowerability { |ctx|
  let root = project(
    ctx,
    {
      "project/helper.xsh": "##! Helper module.\n## Exposes a test value.\nexport let value = 1\n",
      "project/pm/make.xsh": "##! Make helper module.\n## Exposes configured jobs.\nexport let jobs = 1\n",
      "project/PKGBUILD-shared.xsh": "##! Shared package module.\n## Exposes the package name.\nexport let pkgname = \"demo\"\n",
      "project/main.xsh": "use helper as h\nuse pm.make as make\nuse PKGBUILD-shared as PKGBUILD_shared\n",
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check project/main.xsh
    assert checked.status.exited_with(0), checked.stderr
  }
}

test test_check_accepts_lazy_default_in_main_dependency { |ctx|
  let source = """pure helper(x: Int = 1 / 0) -> Int {
  return x
}

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let _ = helper()
  return Ok()
}
"""
  expect_clean_check(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_accepts_lazy_default_in_nested_top_level_call { |ctx|
  let source = """pure scan_corpus(x: Int = 1 / 0) -> Int {
  return x
}

let report = {corpus: scan_corpus()}
"""
  expect_clean_check(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_main_dependency_lowers_result_context_chain { |ctx|
  let source = """error AppletError = Usage(message: Str)

pure common_int(raw: Str) -> Result[Int] {
  match raw {
    "1" => 1
    else => raw.parse_int().context("usage", "bad int")?
  }
}

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let _ = common_int("2")?
  return Ok()
}
"""
  expect_clean_check(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_for_line_item_allows_str_methods { |ctx|
  let source = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let text = "a=b\nc=d"
  for line in text.lines() {
    let parts = line.split("=")
    print ${parts.len()}
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_local_method_chain_through_if_binding { |ctx|
  let source = r"""pure lookup(body: Str, name: Str) -> Str {
  for raw in body.lines() {
    let stripped = raw.trim()
    let line = if stripped.starts_with("export ") { (stripped.split("export ").get(1) ?? "").trim() } else { stripped }
    if line.starts_with(f"{name}=") {
      return (line.split("=").get(1) ?? "").trim().replace("\"", with: "").replace("'", with: "")
    }
  }
  return ""
}

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let _ = lookup("export A=1", "A")
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_match_ok_binding_allows_str_methods { |ctx|
  let source = r"""proc read_summary(candidate: Path) [fs, error] -> Result[Str] {
  match candidate.read_text() {
    Ok(text_value) => {
      let lines = text_value.lines().collect()
      let summary = lines[1].trim()
      return summary
    }
    Err(_) => {}
  }
  ""
}

proc main(...argv: List[Str]) [fs, error] -> Result[Unit] {
  let _ = read_summary(path.absolute("x")?)?
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_run_text_binding_allows_str_methods { |ctx|
  let source = r"""proc main(...argv: List[Str]) [process, error] -> Result[Unit] {
  let out = run.text printf hello ?
  print ${out.trim()}
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_explicit_list_annotation_validates_any_result_binding { |ctx|
  let source = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let stored: Record = {deps: []}
  let deps: List[Str] = stored.get("deps")?.require(List[Str])?
  print "deps" deps.len() deps.join(" ")
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_par_map_result_item_flows_to_for_loop { |ctx|
  let source = r"""type BuiltPackage = {metadata_sha256: Str}
type Package = {name: Str}

proc build_world_package(pkg: Package) [error] -> Result[List[BuiltPackage]] {
  return Ok([{metadata_sha256: pkg.name}])
}

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let pending: List[Package] = [{name: "demo"}]
  let built_batches = pending |> par-map(jobs: 1) { |pkg| build_world_package(pkg) }
  for built in built_batches {
    let outcome: Result[List[BuiltPackage]] = built
    let packages = outcome?
    print ${packages.len()}
    print ${packages[0].metadata_sha256}
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_where_pipeline_preserves_item_type_for_loop { |ctx|
  let source = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let words = "a b".split(" ") |> where .trim() != ""
  for word in words {
    print ${word.trim()}
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_nested_par_map_enumerate_preserves_line_type { |ctx|
  let source = r"""type Finding = {line: Int, text: Str}

proc read_source(src: Str) [error] -> Result[Str] {
  return Ok(src)
}

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let sources = [" alpha\n beta "]
  let findings: List[Finding] = sources
    |> par-map { |source|
      var hits: List[Finding] = []

      match read_source(source) {
        Ok(src) => {
          for item in src.lines() |> enumerate() {
            let line_num = item.index + 1
            let line = item.value
            hits = hits.push({line: line_num, text: line.trim()})
          }
        }
        Err(_) => {}
      }

      hits
    }
    |> flat-map { |hits|
      hits
    }

  print ${findings.len()}
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_path_property_field_flows_to_method_call { |ctx|
  let source = r"""proc main(...argv: List[Str]) [fs, error] -> Result[Unit] {
  let dir = fs.cwd()?
  let parent = dir.parent
  print ${parent.display()}
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_dynamic_record_get_requires_explicit_validation { |ctx|
  let source = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let exports: Any = {sources: ["a", "b"]}
  let checked = exports.require(Record)?
  if "sources" in checked {
    let sources: List[Str] = checked.get("sources")?.require(List[Str])?
    print ${sources.len()}
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_fs_walk_map_path_result_flows_to_for_loop { |ctx|
  let source = r"""proc main(...argv: List[Str]) [fs, error] -> Result[Unit] {
  let dest = p"."
  let manifest = fs.walk(dest)
    |> where .kind == "file" or .kind == "symlink"
    |> map { |entry|
      entry.path.strip_prefix(dest)?
    }
    |> sort-by .display()
  for rel_path in manifest {
    let key = rel_path.display()
    print ${key}
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_compact_lowerability_accepts_lowered_record_methods { |ctx|
  let source = r"""proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let exports: Record = {sources: {name: "demo"}}
  let sources = exports.get("sources")?.require(Record)?
  if sources.keys().len() != 0 {
    return Ok()
  }
  return Ok()
}
"""
  expect_check_passes(ctx, {"main.xsh": source}, "main.xsh")
}

test test_check_local_binding_can_shadow_import_capture_for_lowerability { |ctx|
  let source = r"""use remote

proc main(...argv: List[Str]) [error] -> Result[Unit] {
  let remote = "local"
  print ${remote.trim()}
  return Ok()
}
"""
  let root = project(
    ctx,
    {"remote.xsh": "##! Remote module.\n## Exposes the imported value.\nexport let value = 1\n", "main.xsh": source},
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check main.xsh
    assert checked.status.exited_with(0), checked.stderr
  }
}

test test_check_rejects_main_without_spread_parameter_but_accepts_spread { |ctx|
  let root = project(
    ctx,
    {
      "nonspread.xsh": "proc main(argv: List[Str]) [env, error] {\n  print \"hello\"\n}\n",
      "spread.xsh": "proc main(...argv: List[Str]) [fs, env, error] {\n  print \"hello\"\n}\n",
    },
  )?
  cd (root) {
    let nonspread = run.capture --text "xsht" check nonspread.xsh
    assert nonspread.status.exited_with(2), nonspread.stderr
    assert "compact.main-missing-spread" in nonspread.stderr, nonspread.stderr
    assert "spread form `(...argv: List[Str])`" in nonspread.stderr, nonspread.stderr

    let spread = run.capture --text "xsht" check spread.xsh
    assert spread.status.exited_with(0), spread.stderr
  }
}

test test_check_rejects_unreachable_invalid_regex_literals_without_execution { |ctx|
  let root = project(ctx, {"invalid.xsh": "print \"must not execute\"\npure unused() -> Regex { rx\"(\" }\n"})?
  cd (root) {
    let checked = run.capture --text "xsht" check invalid.xsh
    assert ! checked.status.exited_with(0), checked.stderr
    assert "must not execute" not in checked.stdout, checked.stdout
    assert "check.regex-literal" in checked.stderr, checked.stderr
    assert "invalid.xsh:2:" in checked.stderr, checked.stderr
  }
}

test test_check_validates_regex_literals_in_unused_imported_functions { |ctx|
  let root = project(
    ctx,
    {
      "main.xsh": "use broken\nprint \"must not execute\"\n",
      "broken.xsh": "pure never_called() -> Regex { rx\"[\" }\n",
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check main.xsh
    assert ! checked.status.exited_with(0), checked.stderr
    assert "check.regex-literal" in checked.stderr, checked.stderr
    assert "broken.xsh:1:" in checked.stderr, checked.stderr
  }
}

test test_check_imported_error_annotation_retains_constructor_identity { |ctx|
  let root = project(
    ctx,
    {
      "helper.xsh": "##! Error identity fixture.\n## An exported failure family.\nexport error HelperError = Failed(detail: Str) : Temporary\n",
      "main.xsh": "use helper\nlet failure: helper.HelperError = helper.HelperError.Failed(detail: \"failed\")\n",
    },
  )?
  cd (root) {
    let checked = run.capture --text "xsht" check main.xsh
    assert checked.status.exited_with(0), checked.stderr
  }
}

test test_check_rejects_duplicate_test_names_and_callable_collisions { |ctx|
  let root = test.temp_dir(ctx, name: "collision")?
  let source = fp"{root}/collision.xsh"
  for text in [
    "test same {}\ntest same {}",
    "pure same() -> Int { 1 }\ntest same {}",
    "let same = 1\ntest same {}",
    "test same {}\nlet {same} = {same: 1}",
    "use env as same\ntest same {}",
  ] {
    source.write(text)
    let checked = run.capture --text "xsht" check $source
    assert checked.status.exited_with(2), f"{text}: {checked.stderr}"
    assert "check.duplicate-name" in checked.stderr, f"{text}: {checked.stderr}"
  }

  source.write("use helper\ntest entry {}\n")
  for text in ["test same {}\ntest same {}", "test same {}\npure same() -> Int { 1 }", "let same = 1\ntest same {}"] {
    fp"{root}/helper.xsh".write(text)
    let checked = run.capture --text "xsht" check $source
    assert checked.status.exited_with(2), f"{text}: {checked.stderr}"
    assert "check.duplicate-name" in checked.stderr, f"{text}: {checked.stderr}"
  }
}

# The check and lint workers must hold a deeply nested schema constructor on
# their default stacks, so the tools run here with no `RUST_MIN_STACK` to
# enlarge them.
test test_check_and_lint_nested_schema_constructors_without_stack_environment { |ctx|
  var source = "type Leaf = {value: Int}\n"
  var previous = "Leaf"
  var constructor = "Leaf(value: 1)"
  for depth in range(40) {
    let name = f"Layer{depth}"
    source = source + "type " + name + " = {child: " + previous + "}\n"
    constructor = name + "(child: " + constructor + ")"
    previous = name
  }

  source = source + "pure build() -> " + previous + " { " + constructor + " }\nlet value = build()\nlet _ = value\n"
  let root = project(ctx, {"nested.xsh": source})?
  cd (root) {
    let checked = run.capture --text env -u RUST_MIN_STACK -u XSH_MODULE_PATH xsht check nested.xsh
    assert checked.status.exited_with(0), checked.stderr
    assert "stack overflow" not in checked.stderr, checked.stderr
    assert p"nested.xsh".read_text()? == source

    let linted = run.capture --text env -u RUST_MIN_STACK -u XSH_MODULE_PATH xsht lint nested.xsh
    assert linted.status.exited_with(0) or linted.status.exited_with(1), linted.stderr
    assert "stack overflow" not in linted.stderr, linted.stderr
    assert p"nested.xsh".read_text()? == source
  }
}

# A script that is not UTF-8 is a diagnostic naming the problem, not a crash
# in the loader.
test test_check_reports_invalid_utf8_source_as_a_diagnostic { |ctx|
  let script = test.temp_file(ctx, name: "invalid-utf8.xsh", contents: b"let \xff")?
  let checked = run.capture --text "xsht" check $script
  assert checked.status.exited_with(2), checked.stderr
  assert "source.invalid-utf8" in checked.stderr, checked.stderr
}

test test_check_compare_preserves_public_type_names { |ctx|
  let model = "##! Event values.\n## Public event.\nexport type Event = {id: Int}\n## Return the event.\nexport pure identity(value: Event) -> Event { value }\n"
  let main = "use model\npure keep(value: model.Event) -> model.Event { model.identity(value) }\n"
  let root = project(ctx, {"original/model.xsh": model, "original/main.xsh": main, "candidate/model.xsh": model, "candidate/main.xsh": main})?
  cd (root) {
    let unchanged = run.capture --text "xsht" check --compare-with original --candidate-root candidate candidate/main.xsh candidate/model.xsh
    assert unchanged.status.exited_with(0), unchanged.stderr
    assert unchanged.stdout == "xsht check interface qualification: 2 callable, 0 CLI\n"
    p"candidate/model.xsh".write(model.replace("Event", with: "RenamedEvent"))
    p"candidate/main.xsh".write(main.replace("Event", with: "RenamedEvent"))
    let renamed = run.capture --text "xsht" check --compare-with original --candidate-root candidate candidate/main.xsh candidate/model.xsh
    assert renamed.status.exited_with(2), renamed.stderr
    assert renamed.stdout == ""
    assert "missing candidate exported type Event" in renamed.stderr, renamed.stderr
  }
}

# A private erased parameter annotation is an expected generalization, while a
# changed public signature is interface drift. Qualification reports both
# classifications without changing its failure status.
test test_check_compare_classifies_private_generalization_and_interface_drift { |ctx|
  let original = """##! Classification fixture.
## Box values.
type Box = {label: Str, count: Int}
## Keep an integer.
export pure keep(value: Int) -> Int { value }
## Render a box label.
pure render(box: Box) -> Str { box.label }
"""
  let candidate = """##! Classification fixture.
## Box values.
type Box = {label: Str, count: Int}
## Keep text.
export pure keep(value: Str) -> Str { value }
## Render a box label.
pure render(box) -> Str { box.label }
"""
  let root = project(ctx, {"original/main.xsh": original, "candidate/main.xsh": candidate})?
  cd (root) {
    let compared = run.capture --text "xsht" check --compare-with original --candidate-root candidate candidate/main.xsh
    assert compared.status.exited_with(2), compared.stderr
    assert compared.stdout == ""
    assert "main.xsh::render: contract mismatch [expected-private-generalization]" in compared.stderr, compared.stderr
    assert "main.xsh::render: checked body contract mismatch [expected-private-generalization]" in compared.stderr, compared.stderr
    assert "main.xsh::keep: cannot establish interface compatibility" in compared.stderr, compared.stderr
    assert "[interface-drift]" in compared.stderr, compared.stderr
    let keep_line = compared.stderr.split("main.xsh::keep:")[1].split("\n")[0]
    assert "[expected-private-generalization]" not in keep_line, compared.stderr
  }
}

test test_check_compare_classifies_preserved_instance_body_generalization { |ctx|
  let original = "pure render(line: Str) -> Str { line.replace(\"\\t\", with: \"/>\") }\n"
  let candidate = "pure render(line) -> Str { line.replace(\"\\t\", with: \"/>\") }\n"
  let root = project(ctx, {"original/main.xsh": original, "candidate/main.xsh": candidate})?
  cd (root) {
    let compared = run.capture --text "xsht" check --compare-with original --candidate-root candidate candidate/main.xsh
    assert compared.status.exited_with(2), compared.stderr
    assert "main.xsh::render: checked body contract mismatch [expected-private-generalization]" in compared.stderr, compared.stderr
    p"candidate/main.xsh".write(candidate.replace("/>", with: "changed"))
    let changed = run.capture --text "xsht" check --compare-with original --candidate-root candidate candidate/main.xsh
    assert "main.xsh::render: checked body contract mismatch [checked-body-drift]" in changed.stderr, changed.stderr
  }
}

test test_check_annotate_keeps_generic_locals_in_distinct_modules { |ctx|
  let library = """##! Same local source offsets in distinct modules.
## Keep a value through a generic local.
export pure keep(input) {
  let held = [input]
  held[0]
}
## Read a concrete local.
export pure increment(input: Int) -> Int {
  let held = [input + 1]
  held[0]
}
"""
  let root = project(ctx, {
    "left.xsh": library,
    "right.xsh": library,
    "main.xsh": r"""use left
use right
let values = left.keep([17])
print ${values[0]}
print (right.keep("separate"))
print (left.increment(4))
print (right.increment(8))
""",
  })?
  cd (root) {
    let annotated = run.capture --text "xsht" check --annotate=locals main.xsh
    assert annotated.status.exited_with(0), annotated.stderr
    assert annotated.stdout == ""
    assert diagnostics(annotated.stderr) == "", annotated.stderr
    let source = p"main.xsh".read_text()?
    assert "let values: List[Int] = left.keep([17])" in source, source
    let repeated = run.capture --text "xsht" check --annotate=locals main.xsh
    assert repeated.status.exited_with(0), repeated.stderr
    assert diagnostics(repeated.stderr) == "", repeated.stderr
    assert p"main.xsh".read_text()? == source
    let executed = run.capture --text "xsh" main.xsh
    assert executed.status.exited_with(0), executed.stderr
    assert executed.stdout == "17\nseparate\n5\n9\n"
    assert executed.stderr == "", executed.stderr
  }
}
