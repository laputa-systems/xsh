# `xsht module-graph` prints the files a program loads, resolved by the loader
# that runs the program.

type Import = {name: Str, resolution: Str, path: Str?, library: Str?}
type Node = {path: Str, imports: List[Import]}
type Graph = {schema_version: Int, runtime_revision: Str?, entries: List[Str], modules: List[Node]}

proc project(ctx: TestContext, name: Str, files: Map[Str, Str]) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  for relative in files.keys() {
    let file = fp"{root}/{relative}"
    file.parent().mkdir()
    file.write(files[relative])
  }
  root
}

proc graph(root: Path, entries: List[Str]) [process, error] -> Result[Graph] {
  let options = [f"--entry={entry}" for entry in entries]
  let output = run.capture --text "xsht" module-graph --root $root @options --format json
  assert output.status.exited_with(0), output.stderr
  assert output.stderr == "", output.stderr
  json.decode(output.stdout)?.require()?
}

# The imports of one file as `NAME RESOLUTION TARGET`, with `-` for no path and no library.
pure edges(node: Node) -> List[Str] {
  [f"{item.name} {item.resolution} {item.path ?? "-"} {item.library ?? "-"}" for item in node.imports]
}

# The report of a graph that must be refused, with nothing on stdout.
proc refusal(root: Path, entries: List[Str]) [process, error] -> Result[Str] {
  let options = [f"--entry={entry}" for entry in entries]
  let output = run.capture --text "xsht" module-graph --root $root @options
  assert output.status.exited_with(2), f"{output.stdout}{output.stderr}"
  assert output.stdout == "", output.stdout
  output.stderr
}

pure module_source(uses: Str, body: Str) -> Str {
  f"##! A module of the fixture.\n{uses}\n## The value.\nexport pure value() -> Str {{ {body} }}\n"
}

test a_nested_module_named_like_a_root_module_imports_the_root_module { |ctx|
  let root = project(ctx, "self-shadow", {
    "main.xsh": "use foo.bar\nprint bar.value()\n",
    "bar.xsh": module_source("", "\"root\""),
    "foo/bar.xsh": module_source("use bar as root", "root.value()"),
  })?
  let resolved = graph(root, ["main.xsh"])?
  assert resolved.schema_version == 1
  assert resolved.entries == ["main.xsh"]
  assert [item.path for item in resolved.modules] == ["bar.xsh", "foo/bar.xsh", "main.xsh"]
  assert edges(resolved.modules[1]) == ["bar file bar.xsh -"]
  assert edges(resolved.modules[2]) == ["foo.bar file foo/bar.xsh -"]

  # A run from exactly those files finds the same modules.
  let copy = test.temp_dir(ctx, name: "self-shadow-copy")?
  for item in resolved.modules {
    let file = fp"{copy}/{item.path}"
    file.parent().mkdir()
    file.write(fp"{root}/{item.path}".read_text()?)
  }
  for directory in [root, copy] {
    let ran = run.capture --text XSH_MODULE_PATH=$directory "xsh" fp"{directory}/main.xsh"
    assert ran.status.exited_with(0), ran.stderr
    assert ran.stdout == "root\n", ran.stdout
  }
}

test imports_beside_the_importer_come_before_the_root_and_entries_share_modules { |ctx|
  let root = project(ctx, "order", {
    "a.xsh": "use shared\nuse lib.b\ncli main() {}\n",
    "shared.xsh": module_source("", "\"root\""),
    "lib/b.xsh": module_source("use fs\nuse shared\nuse stdlib.git", "shared.value()"),
    "lib/shared.xsh": module_source("", "\"beside\""),
    "unused.xsh": "use nothing.at.all\n",
  })?
  let resolved = graph(root, ["lib/b.xsh", "a.xsh"])?
  assert resolved.entries == ["lib/b.xsh", "a.xsh"]
  assert [item.path for item in resolved.modules] == ["a.xsh", "lib/b.xsh", "lib/shared.xsh", "shared.xsh"]
  assert edges(resolved.modules[0]) == ["shared file shared.xsh -", "lib.b file lib/b.xsh -"]
  assert edges(resolved.modules[1]) == ["fs standard - -", "shared file lib/shared.xsh -", "stdlib.git library - git"]
}

test the_environment_and_the_project_config_do_not_change_the_search { |ctx|
  let root = project(ctx, "hermetic", {
    "project/xsht-config.ini": "module_path = roots\n",
    "project/main.xsh": "use helper\nprint helper.value()\n",
    "project/roots/helper.xsh": module_source("", "\"config\""),
    "elsewhere/helper.xsh": module_source("", "\"environment\""),
  })?
  let search = fp"{root}/elsewhere"
  let ran = run.capture --text XSH_MODULE_PATH=$search "xsh" fp"{root}/project/main.xsh"
  assert ran.stdout == "environment\n", ran.stderr

  let output = run.capture --text XSH_MODULE_PATH=$search "xsht" module-graph --root fp"{root}/project" --entry main.xsh
  assert output.status.exited_with(2), output.stdout
  assert f"module search tried `{root}/project/helper.xsh`\n" in output.stderr, output.stderr
}

test every_unresolved_import_is_reported_with_its_importer { |ctx|
  let root = project(ctx, "missing", {
    "main.xsh": "use lib.first\nuse absent.one\n",
    "lib/first.xsh": module_source("use absent", "\"first\""),
    "lib/unreadable.xsh/file": "",
    "other.xsh": "use lib.unreadable\nuse lib.broken\n",
    "lib/broken.xsh": "let = 1\n",
  })?
  let report = refusal(root, ["main.xsh", "other.xsh"])?
  assert f"{root}/main.xsh:2:1" in report, report
  assert f"module search tried `{root}/absent/one.xsh`" in report, report
  assert f"{root}/lib/first.xsh:2:1" in report, report
  assert f"module search tried `{root}/lib/absent.xsh`, `{root}/absent.xsh`" in report, report
  assert "[parse.module-read]" in report and f"{root}/other.xsh:1:1" in report, report
  assert "[parse.module-load]" in report and f"{root}/other.xsh:2:1" in report, report
  assert f"`{root}/lib/broken.xsh` has parse errors" in report, report
}

test an_import_cycle_is_refused_with_its_members { |ctx|
  let root = project(ctx, "cycle", {
    "main.xsh": "use a\nprint a.value()\n",
    "a.xsh": module_source("use b", "\"a\""),
    "b.xsh": module_source("use a", "\"b\""),
  })?
  let cycle = f"`{root}/a.xsh` imports `{root}/b.xsh` imports `{root}/a.xsh`"
  let report = refusal(root, ["main.xsh"])?
  assert "[parse.module-cycle]" in report and f"{root}/b.xsh:2:1" in report, report
  assert cycle in report, report
  let ran = run.capture --text "xsh" fp"{root}/main.xsh"
  assert ! ran.status.ok and cycle in ran.stderr, ran.stderr
}

test a_file_that_shadows_a_library_is_refused { |ctx|
  let root = project(ctx, "library-conflict", {
    "main.xsh": "use stdlib.git\n",
    "stdlib/git.xsh": module_source("", "\"other\""),
  })?
  let conflict = f"`stdlib.git` is `stdlib/git.xsh` inside this XSH executable, and `{root}/stdlib/git.xsh` is another module of that name"
  let report = refusal(root, ["main.xsh"])?
  assert conflict in report and f"{root}/main.xsh:1:1" in report, report
  let ran = run.capture --text "xsh" fp"{root}/main.xsh"
  assert ! ran.status.ok and conflict in ran.stderr, ran.stderr
}

test cli_main_belongs_to_an_entry_that_nothing_imports { |ctx|
  let root = project(ctx, "imported-main", {
    "main.xsh": "use tool\n",
    "tool.xsh": "##! A program.\ncli main() {}\n",
  })?
  assert graph(root, ["tool.xsh"])?.modules == [{path: "tool.xsh", imports: []}]
  let report = refusal(root, ["tool.xsh", "main.xsh"])?
  assert "[check.cli-entry]" in report and f"{root}/tool.xsh:2:1" in report, report
}

test a_link_out_of_the_root_is_refused { |ctx|
  let root = project(ctx, "outside", {
    "outside/tool": "use beside\n",
    "outside/beside.xsh": module_source("", "\"outside\""),
    "root/plain.xsh": "print 1\n",
  })?
  fp"{root}/root/tool.xsh".symlink(to: p"../outside/tool")
  let report = refusal(fp"{root}/root", ["tool.xsh"])?
  assert "module is outside the module root" in report and f"{root}/outside/tool" in report, report
  assert f"{root}/outside/beside.xsh" not in report and "use beside" not in report, report
}

test a_contained_entry_alias_keeps_the_importers_search { |ctx|
  let root = project(ctx, "inside-alias", {
    "nested/main.xsh": "use helper\n",
    "nested/helper.xsh": module_source("", "\"inside\""),
    "helper.xsh": module_source("", "\"root\""),
  })?
  fp"{root}/alias.xsh".symlink(to: p"nested/main.xsh")
  let result = graph(root, ["alias.xsh"])?
  assert result.entries == ["alias.xsh"]
  assert [node.path for node in result.modules] == ["alias.xsh", "nested/helper.xsh"]
  assert edges(result.modules[0]) == ["helper file nested/helper.xsh -"]
}

test a_transitive_link_is_refused_before_its_source_is_parsed { |ctx|
  let root = project(ctx, "outside-import", {
    "root/main.xsh": "use linked\n",
    "outside/linked.xsh": "use synthetic_unseen_marker\n",
  })?
  fp"{root}/root/linked.xsh".symlink(to: p"../outside/linked.xsh")
  let report = refusal(fp"{root}/root", ["main.xsh"])?
  assert "module is outside the module root" in report and f"{root}/outside/linked.xsh" in report, report
  assert "synthetic_unseen_marker" not in report, report
}

test arguments_name_one_root_and_plain_entries { |ctx|
  let root = project(ctx, "arguments", {"main.xsh": "print 1\n"})?
  for wrong in [
    {argv: ["--entry", "main.xsh"], message: "requires one `--root DIR`"},
    {argv: ["--root", ".", "--root", "."], message: "requires one `--root DIR`"},
    {argv: ["--root", "."], message: "requires at least one `--entry MODULE`"},
    {argv: ["--root", ".", "--entry", "main.xsh", "--entry", "main.xsh"], message: "`xsht module-graph --entry main.xsh` is given twice"},
    {argv: ["--root", ".", "main.xsh"], message: "takes its modules from `--entry MODULE`"},
    {argv: ["--root", ".", "--entry", "main.xsh", "--format", "text"], message: "accepts json"},
    {argv: ["--root", ".", "--entry", "./main.xsh"], message: "entry `./main.xsh` is not a plain slash path"},
    {argv: ["--root", ".", "--entry", "none.xsh"], message: "cannot read entry `none.xsh`"},
    {argv: ["--root", "none", "--entry", "main.xsh"], message: "cannot read module root `none`"},
    {argv: ["--root", "main.xsh", "--entry", "main.xsh"], message: "module root `main.xsh` is not a directory"},
  ] {
    cd (root) {
      let argv = wrong.argv
      let output = run.capture --text "xsht" module-graph @argv
      assert output.status.exited_with(2), wrong.message
      assert output.stdout == "", output.stdout
      assert wrong.message in output.stderr, output.stderr
    }
  }
}
