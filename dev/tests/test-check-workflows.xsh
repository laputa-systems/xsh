use check_workflows as workflows
use context

# Only the `commands:` block of the help text matters to the checker.
const MAIN = "usage\n\ncommands:\n  build\n  release smoke|package  release steps\n  dist [--target TRIPLE]\n\ninternal\n"

const WORKFLOW = """name: Test
on:
  push:
    branches: [master]
jobs:
  test:
    runs-on: ubuntu
    steps:
      - uses: actions/checkout@abc # v1
      - name: Build
        run: |
          cargo dev dist --target x
          python3 -B tools/run.py
          make all
      - run: python3 -m unittest dev.test_x
"""

# A repository tree with one workflow, the dev help, a Makefile and the scripts
# the default workflow names.
proc tree(ctx: TestContext, name: Str, workflow: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/.github/workflows".mkdir()
  fp"{root}/.github/workflows/ci.yml".write(workflow)
  fp"{root}/dev".mkdir()
  fp"{root}/dev/main.xsh".write(MAIN)
  fp"{root}/dev/test_x.py".write("")
  fp"{root}/tools".mkdir()
  fp"{root}/tools/run.py".write("")
  fp"{root}/Makefile".write("all:\n\ttrue\nVERSION := 1\n")
  root
}

test test_a_consistent_tree_has_no_problems { |ctx|
  assert workflows.problems(tree(ctx, "workflows-clean", WORKFLOW)?)? == []
}

test test_each_missing_target_is_named { |ctx|
  let cases = [
    {command: "cargo dev nonesuch", expected: "`cargo dev nonesuch` is not a dev command"},
    {command: "cargo dev release ship", expected: "`cargo dev release ship` is not a dev command"},
    {command: "make missing", expected: "`make missing` names no Makefile target"},
    {command: "make VERSION", expected: "`make VERSION` names no Makefile target"},
    {command: "python3 -B tools/gone.py", expected: "script tools/gone.py does not exist"},
    {command: "python3 -m unittest dev.test_gone", expected: "unittest module dev.test_gone does not exist"},
    {command: "python3 -m unittest discover -s dev -p 'nope_*.py'", expected: "finds no file"},
    {command: "sh tools/gone.sh", expected: "script tools/gone.sh does not exist"},
  ]
  for case in cases {
    let root = tree(ctx, "workflows-missing", WORKFLOW.replace("make all", with: case.command))?
    let found = workflows.problems(root)?
    assert found.len() == 1, f"{case.command}: {found.join("\n")}"
    assert case.expected in found[0], found[0]
    assert found[0].starts_with(".github/workflows/ci.yml job test step 2: "), found[0]
  }
}

test test_existing_targets_in_any_shell_position_pass { |ctx|
  let script = "cargo dev release smoke\ncargo dev build --x \\\n  && make all\nif true; then make all\nfi\npython3 -m unittest dev.test_x.Case.test_one\necho 'make missing' # quoted words are not commands"
  let workflow = WORKFLOW.replace("make all", with: script.replace("\n", with: "\n          "))
  assert workflows.problems(tree(ctx, "workflows-positions", workflow)?)? == []
}

test test_structure_errors_are_reported { |ctx|
  assert "expected top-level name, on and jobs" in workflows.problems(tree(ctx, "workflows-top", "name: x\n")?)?[0]
  let bare = "name: x\non: push\njobs:\n  a:\n    runs-on: u\n    steps:\n      - name: nothing\n"
  assert "step 1: needs run or uses" in workflows.problems(tree(ctx, "workflows-bare", bare)?)?[0]
  let stepless = "name: x\non: push\njobs:\n  a:\n    runs-on: u\n"
  assert "job a: needs runs-on and a steps sequence" in workflows.problems(tree(ctx, "workflows-stepless", stepless)?)?[0]
  let jobless = "name: x\non: push\njobs: {}\n"
  assert "jobs must be a non-empty mapping" in workflows.problems(tree(ctx, "workflows-jobless", jobless)?)?[0]
}

test test_a_called_workflow_has_to_exist { |ctx|
  let called = "name: x\non: push\njobs:\n  a:\n    uses: ./.github/workflows/ci.yml\n"
  assert workflows.problems(tree(ctx, "workflows-called", called)?)? == []
  let absent = called.replace("ci.yml", with: "absent.yml")
  assert workflows.problems(tree(ctx, "workflows-absent", absent)?)? == [".github/workflows/ci.yml job a: ./.github/workflows/absent.yml is not a workflow file"]
}

test test_malformed_yaml_is_one_problem_per_file { |ctx|
  for text in ["a:\n\tb: 1\n", "a: 1\na: 2\n", "a: 'open\n", "a: [1, 2\n", "a:\n  b: 1\n c: 2\n", "just text\n", ""] {
    let found = workflows.problems(tree(ctx, "workflows-malformed", text)?)?
    assert found.len() == 1, f"{text}: {found.join("\n")}"
    assert found[0].starts_with(".github/workflows/ci.yml: "), found[0]
  }
}

test test_workflow_files_are_required { |ctx|
  let root = tree(ctx, "workflows-none", WORKFLOW)?
  fp"{root}/.github/workflows/ci.yml".remove()
  assert workflows.problems(root)? == [".github/workflows: no workflow file"]
}

test test_workflow_words_preserve_quoted_paths_and_skip_unfinished_lines { |ctx|
  let script = "sh 'tools/two words.sh'\nsh tools/escaped\\ space.sh\nsh 'unclosed\nmake all"
  let workflow = WORKFLOW.replace("make all", with: script.replace("\n", with: "\n          "))
  let root = tree(ctx, "workflows-quoted", workflow)?
  fp"{root}/tools/two words.sh".write("")
  fp"{root}/tools/escaped space.sh".write("")
  assert workflows.problems(root)? == []
}

test test_dev_help_lines_must_name_commands {
  assert [command.name for command in workflows.dev_commands(MAIN)?] == ["build", "release", "dist"]
  assert workflows.dev_commands(MAIN)?[1].actions == ["smoke", "package"]
  match workflows.dev_commands("commands:\n  \n") {
    Ok(commands) => assert commands == []
    Err(error) => test.fail(error.message)
  }

  match workflows.dev_commands("commands:\nbad\n") {
    Ok(_) => test.fail("a help line without indentation was accepted")
    Err(workflows.WorkflowCheckError.HelpLine {line, ..}) => assert line == "bad"
    Err(error) => test.fail(error.message)
  }
}

test test_the_repository_workflows_are_valid {
  assert workflows.problems(context.require_root()?)? == []
}
