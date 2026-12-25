# `xsh` resolves `use` through the project module path exactly as `xsht`
# does: beside the importing file, then `XSH_MODULE_PATH`, then the
# `module_path` of the nearest `xsht-config.ini` above the entry script.

const answers_module = """##! Shared answers.

## The shared answer.
export pure answer() -> Int {
  42
}
"""

const entry_script = """use shared.answers

print answers.answer()
"""

# A module named `origin` whose one export says which root it was found in.
pure origin_module(root: Str) -> Str {
  f"""##! Reports the root it was loaded from.

## The root this copy lives in.
export const root = "{root}"
"""
}

proc project(ctx: TestContext, name: Str, config: Str) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/lib/shared".mkdir()
  fp"{root}/bin".mkdir()
  fp"{root}/xsht-config.ini".write(config)
  fp"{root}/lib/shared/answers.xsh".write(answers_module)
  fp"{root}/bin/entry.xsh".write(entry_script)
  root
}

test xsh_resolves_use_through_the_project_module_path { |ctx|
  let root = project(ctx, "project-roots", "module_path = lib\n")?
  let entry = fp"{root}/bin/entry.xsh"

  # No `XSH_MODULE_PATH` entry names the project; only its config does.
  let run_output = run.capture --text "xsh" $entry
  assert run_output.status.exited_with(0), run_output.stderr
  assert run_output.stdout == "42\n", run_output.stdout

  # The same entry checks with the same roots.
  let check_output = run.capture --text "xsht" check $entry
  assert check_output.status.exited_with(0), check_output.stderr
}

test xsh_runs_a_script_below_a_config_it_may_not_read { |ctx|
  if unix.id()?.euid == 0 { test.skip("root reads every config") }
  let root = project(ctx, "unreadable-config", "module_path = lib\n")?
  let config = fp"{root}/xsht-config.ini"
  let importing = fp"{root}/bin/entry.xsh"
  let alone = fp"{root}/bin/alone.xsh"
  alone.write("print \"ran\"\n")
  config.chmod(0)
  defer { config.chmod(0o600) }

  let ran = run.capture --text "xsh" $alone
  assert ran.status.exited_with(0), ran.stderr
  assert ran.stdout == "ran\n" and ran.stderr == "", ran.stderr

  # The import fails, and the config that would have named its root is why.
  let failed = run.capture --text "xsh" $importing
  assert failed.status.exited_with(2), failed.stderr
  assert "xsht-config.ini" in failed.stderr and "its module roots were not searched" in failed.stderr, failed.stderr

  let checked = run.capture --text "xsht" check $alone
  assert ! checked.status.ok
  assert "xsht-config.ini" in checked.stderr, checked.stderr
}

test a_same_name_entry_imports_the_project_module { |ctx|
  let root = test.temp_dir(ctx, name: "same-name-entry")?
  fp"{root}/tools".mkdir()
  fp"{root}/lib".mkdir()
  fp"{root}/xsht-config.ini".write("module_path = lib\n")
  let target = fp"{root}/lib/origin.xsh"
  target.write(origin_module("project"))
  let entry = fp"{root}/tools/origin.xsh"
  entry.write(r"""use origin

print ${origin.root}
""")

  let cache = fp"{root}/cache"
  env ({XSH_MODULE_PATH: fp"{root}/unused", XSH_PREPARED_CACHE: cache}) {
    let checked = run.capture --text "xsht" check $entry
    assert checked.status.exited_with(0), checked.stderr

    for _ in range(2) {
      let loaded = run.capture --text "xsh" $entry
      assert loaded.status.exited_with(0), loaded.stderr
      assert loaded.stdout == "project\n", loaded.stdout
    }

    target.remove(missing_ok: false)
    let no_target = run.capture --text "xsh" $entry
    assert ! no_target.status.ok
    assert "check.unknown-module" in no_target.stderr, no_target.stderr
  }
}

test xsh_reads_the_nearest_config_and_defaults_to_its_directory { |ctx|
  let root = project(ctx, "nearest-config", "module_path = missing\n")?
  # A nearer config without `module_path` names its own directory as the root.
  fp"{root}/bin/xsht-config.ini".write("test_roots = tests\n")
  fp"{root}/bin/shared".mkdir()
  fp"{root}/bin/nested".mkdir()
  fp"{root}/bin/shared/answers.xsh".write(answers_module.replace("42", with: "7"))
  fp"{root}/bin/nested/entry.xsh".write(entry_script)

  let output = run.capture --text "xsh" fp"{root}/bin/nested/entry.xsh"
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "7\n", output.stdout
}

test module_load_resolves_imports_through_the_entry_project_roots { |ctx|
  let root = project(ctx, "loaded-module-roots", "module_path = lib\n")?
  fp"{root}/plugins".mkdir()
  fp"{root}/plugins/plugin.xsh".write("""##! A plugin importing through the project root.
use shared.answers

## The answer resolved through the project root.
export let value: Int = answers.answer()
""")
  fp"{root}/bin/load.xsh".write(f"""type AnswerPlugin = module {{
  export let value: Int
}}

print ${{module.load(p"{root}/plugins/plugin.xsh")?.require(AnswerPlugin)?.value}}
""")

  let output = run.capture --text "xsh" fp"{root}/bin/load.xsh"
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "42\n", output.stdout
}

test module_search_order_is_file_relative_then_environment_then_project { |ctx|
  let root = test.temp_dir(ctx, name: "search-order")?
  let from_env = test.temp_dir(ctx, name: "search-order-env")?
  fp"{root}/bin".mkdir()
  fp"{root}/lib".mkdir()
  fp"{root}/xsht-config.ini".write("module_path = lib\n")
  fp"{root}/lib/origin.xsh".write(origin_module("project"))
  fp"{from_env}/origin.xsh".write(origin_module("environment"))
  let entry = fp"{root}/bin/entry.xsh"
  entry.write(r"""use origin

print ${origin.root}
""")
  let env_root = from_env.display()

  let project_only = run.capture --text "xsh" $entry
  assert project_only.status.exited_with(0), project_only.stderr
  assert project_only.stdout == "project\n", project_only.stdout

  env ({XSH_MODULE_PATH: env_root}) {
    let with_env = run.capture --text "xsh" $entry
    assert with_env.status.exited_with(0), with_env.stderr
    assert with_env.stdout == "environment\n", with_env.stdout

    fp"{root}/bin/origin.xsh".write(origin_module("file"))
    let beside = run.capture --text "xsh" $entry
    assert beside.status.exited_with(0), beside.stderr
    assert beside.stdout == "file\n", beside.stdout
  }
}

test a_malformed_project_config_stops_the_run { |ctx|
  let root = project(ctx, "malformed-config", "module_path lib\n")?
  let entry = fp"{root}/bin/entry.xsh"
  # The entry needs nothing from the config; the run still refuses to start.
  entry.write("print started\n")

  let undecodable = run.capture --text "xsh" $entry
  assert undecodable.status.exited_with(2), undecodable.stderr
  assert "xsh: invalid xsht-config.ini" in undecodable.stderr, undecodable.stderr
  assert undecodable.stdout == "", undecodable.stdout

  fp"{root}/xsht-config.ini".write("[module_path]\nroot = lib\n")
  let section = run.capture --text "xsh" $entry
  assert section.status.exited_with(2), section.stderr
  assert "module_path: expected a list of directories" in section.stderr, section.stderr
  assert section.stdout == "", section.stdout

  let checked = run.capture --text "xsht" check $entry
  assert checked.status.exited_with(2), checked.stderr
  assert "module_path: expected a list of directories" in checked.stderr, checked.stderr
}

test a_script_without_a_project_config_has_no_project_roots { |ctx|
  let root = project(ctx, "no-config", "module_path = lib\n")?
  fp"{root}/xsht-config.ini".remove(missing_ok: false)

  let output = run.capture --text "xsh" fp"{root}/bin/entry.xsh"
  assert ! output.status.ok, output.stdout
  assert output.stdout == "", output.stdout
  assert "err[check.unknown-module]" in output.stderr, output.stderr
  assert f"{root}/bin/shared/answers.xsh" in output.stderr, output.stderr
  assert f"{root}/lib/shared/answers.xsh" not in output.stderr, output.stderr
}

# The config is found from the script's absolute location, so starting the
# command inside the project resolves the same roots as starting it above.
test the_project_config_is_found_from_any_starting_directory { |ctx|
  let root = project(ctx, "any-cwd", "module_path = lib\n")?

  cd (fp"{root}/bin") {
    let run_output = run.capture --text "xsh" entry.xsh
    assert run_output.status.exited_with(0), run_output.stderr
    assert run_output.stdout == "42\n", run_output.stdout

    let check_output = run.capture --text "xsht" check entry.xsh
    assert check_output.status.exited_with(0), check_output.stderr

    let through_parent = run.capture --text "xsh" "../bin/entry.xsh"
    assert through_parent.status.exited_with(0), through_parent.stderr
  }
}

# Without a config above the file, neither binary invents a root: a module in
# the starting directory is not found by a script in a subdirectory.
test the_starting_directory_is_not_a_module_root { |ctx|
  let root = test.temp_dir(ctx, name: "no-cwd-root")?
  fp"{root}/shared".mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/shared/answers.xsh".write(answers_module)
  fp"{root}/sub/entry.xsh".write(entry_script)
  fp"{root}/tests".mkdir()
  fp"{root}/tests/test-answers.xsh".write("""use shared.answers

test answers_are_not_found_from_the_starting_directory {
  assert answers.answer() == 42
}
""")

  cd (root) {
    let run_output = run.capture --text "xsh" "sub/entry.xsh"
    assert ! run_output.status.ok, run_output.stdout
    assert run_output.stdout == "", run_output.stdout
    assert "err[check.unknown-module]" in run_output.stderr, run_output.stderr
    assert "sub/shared/answers.xsh" in run_output.stderr, run_output.stderr
    assert f"{root}/shared/answers.xsh" not in run_output.stderr, run_output.stderr

    let check_output = run.capture --text "xsht" check "sub/entry.xsh"
    assert ! check_output.status.ok, check_output.stderr
    assert "err[check.unknown-module]" in check_output.stderr, check_output.stderr
    assert "sub/shared/answers.xsh" in check_output.stderr, check_output.stderr
    assert f"{root}/shared/answers.xsh" not in check_output.stderr, check_output.stderr

    let lint_output = run.capture --text "xsht" lint "sub/entry.xsh"
    assert "err[check.unknown-module]" in lint_output.stderr, lint_output.stderr
    assert "sub/shared/answers.xsh" in lint_output.stderr, lint_output.stderr
    assert f"{root}/shared/answers.xsh" not in lint_output.stderr, lint_output.stderr

    # `xsht test` discovers `tests/` from the starting directory, and still
    # does not resolve the test file's import through that directory.
    let test_output = run.capture --text "xsht" test
    assert ! test_output.status.ok, test_output.stdout
    let test_report = f"{test_output.stdout}{test_output.stderr}"
    assert "err[check.unknown-module]" in test_report, test_report
    assert "tests/shared/answers.xsh" in test_report, test_report
    assert f"{root}/shared/answers.xsh" not in test_report, test_report
  }
}

# Entries whose module roots differ load a shared module once per root set.
# A `const` that reads another module's const through its `use` must resolve
# in every copy, not only in the first one loaded.
test xsht_check_resolves_imported_consts_in_every_module_root_context { |ctx|
  let outer = test.temp_dir(ctx, name: "const-contexts")?
  let root = fp"{outer}/mods"
  root.mkdir()
  fp"{outer}/other".mkdir()
  fp"{root}/xsht-config.ini".write("test_roots = .\n")
  fp"{root}/a.xsh".write("##! Constants.\n\n## Names.\nexport const T = [\"x\", \"y\"]\n")
  fp"{root}/b.xsh".write("""##! Names.

use a

const ALL = a.T

## The names.
export pure names() -> List[Str] {
  ALL
}
""")
  let entry = "use b\n\nprint (b.names().join(\",\"))\n"
  fp"{root}/e1.xsh".write(entry)
  fp"{outer}/other/e2.xsh".write(entry)

  cd (root) {
    let single = run.capture --text XSH_MODULE_PATH=$root xsht check e1.xsh
    assert single.status.exited_with(0), single.stderr
    let both = run.capture --text XSH_MODULE_PATH=$root xsht check e1.xsh "../other/e2.xsh"
    assert both.status.exited_with(0), both.stderr
    assert "check.const" not in both.stderr, both.stderr
    let reversed = run.capture --text XSH_MODULE_PATH=$root xsht check "../other/e2.xsh" e1.xsh
    assert reversed.status.exited_with(0), reversed.stderr
    let ran = run.capture --text XSH_MODULE_PATH=$root xsh "../other/e2.xsh"
    assert ran.status.exited_with(0), ran.stderr
    assert ran.stdout == "x,y\n", ran.stdout
  }
}

# `xsht test` and `xsht ast` load each file with the roots of the config above
# that file, not those of the config in the starting directory.
test xsht_test_and_ast_take_module_roots_per_file { |ctx|
  let outer = test.temp_dir(ctx, name: "per-file-roots")?
  let root = fp"{outer}/project"
  fp"{root}/lib/shared".mkdir()
  fp"{root}/tests".mkdir()
  fp"{outer}/xsht-config.ini".write("module_path = elsewhere\ntest_roots = project/tests\n")
  fp"{root}/xsht-config.ini".write("module_path = lib\n")
  fp"{root}/lib/shared/answers.xsh".write(answers_module)
  fp"{root}/tests/test-answers.xsh".write("""use shared.answers

test answers_resolve_through_the_nearest_config {
  assert answers.answer() == 42
}
""")

  cd (outer) {
    let tested = run.capture --text "xsht" test "project/tests/test-answers.xsh"
    assert tested.status.exited_with(0), f"{tested.stdout}{tested.stderr}"
    assert "1 passed" in tested.stdout, tested.stdout

    let tree = run.capture --text "xsht" ast "project/tests/test-answers.xsh"
    assert tree.status.exited_with(0), tree.stderr
  }
}

test test_symlinked_entry_resolves_imports_beside_target { |ctx|
  let root = test.temp_dir(ctx, name: "symlinked-entry-imports")?
  fp"{root}/target/lib".mkdir()
  fp"{root}/bin/lib".mkdir()
  fp"{root}/target/applet".write("use lib.probe\nprint probe.value()\n")
  fp"{root}/target/lib/probe.xsh".write("##! Target module.\n## Return the target value.\nexport pure value() -> Str { \"target\" }\n")
  fp"{root}/bin/lib/probe.xsh".write("##! Link module.\n## Return the link value.\nexport pure value() -> Str { \"link\" }\n")
  let link = fp"{root}/bin/applet"
  link.symlink(to: p"../target/applet")

  # Do not let the harness's module path mask the two relative candidates.
  let route = {
    ["XSH_INTERNAL_TEST_FORCE_FRAMES"]: item.value
    for item in env.entries()? if item.name == b"XSH_INTERNAL_TEST_FORCE_FRAMES"
  }
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, link], cwd: root, env: route, env_clear: true, stdout:, stderr:)
  let status = process.run(command)?
  assert status.exited_with(0), stderr.read_text()?
  assert stdout.read_bytes()? == b"target\n"
}
