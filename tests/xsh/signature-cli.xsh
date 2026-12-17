test test_signature_cli_binds_typed_positionals_options_and_rest { |ctx|
  let result = test.run_script(
    ctx,
    r"""
cli main(zlabel: Str, count: Int, jobs: Int = 4, verbose: Bool = false, tags: List[Str] = ["base"], ...files: List[Path]) [error] {
  let names = [file.display() for file in files].join(",")
  print $zlabel $count $jobs $verbose ${[f"{tag}" for tag in tags].join(",")} $names
}
""",
    [
      "source",
      "3",
      "--jobs=8",
      "--verbose",
      "--tags",
      "one",
      "--tags=two",
      "first",
      "--",
      "-last",
    ],
    {},
    b"",
    "signature-bindings.xsh",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """source 3 8 true base,one,two first,-last
"""
}

test test_signature_cli_help_and_invalid_arguments_skip_initializers_and_body { |ctx|
  let source = """
##! A typed signature entry.
proc mark() [] -> Int { print "INITIALIZER-MARKER"; 1 }
let initialized = mark()
cli main(root: Path, jobs: Int = 4) [] { print "BODY-MARKER" }
"""
  let help = test.run_script(ctx, source, ["--help"], {}, b"", "signature-help.xsh")?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = help
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "usage: signature-help.xsh-" in help.stdout
    let assertion_message = help.stdout
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "--jobs" in help.stdout
    let assertion_message = help.stdout
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "MARKER" not in help.stdout
    let assertion_message = help.stdout
    assert assertion_condition, assertion_message
  }
  for arguments in [[], ["root", "--unknown"], ["root", "--jobs", "invalid"], ["root", "--jobs=2", "--jobs=3"]] {
    let rejected = test.run_script(ctx, source, arguments, {}, b"", "signature-invalid.xsh")?
    {
      let assertion_condition = ! rejected.success
      let assertion_message = rejected.stderr
      assert assertion_condition, assertion_message
    }
    assert rejected.stdout == ""
    {
      let assertion_condition = "usage:" in rejected.stderr
      let assertion_message = rejected.stderr
      assert assertion_condition, assertion_message
    }
  }
}

test test_signature_cli_rejects_invalid_declaration_shapes { |ctx|
  for source in [
    """cli main() [] {}
cli main() [] {}
""",
    """cli main() [] {}
proc main() [] {}
""",
    """cli main() [] {}
main()
""",
    """export cli main() [] {}
""",
    """proc outer() [] { cli main() [] {} }
""",
    """cli main(help: Bool = false) [] {}
""",
    """cli main(rows: Record) [] {}
""",
  ] {
    let result = test.run_script(ctx, source, ["--help"], {}, b"", "signature-rejected.xsh")?
    {
      let assertion_condition = ! result.success
      let assertion_message = source
      assert assertion_condition, assertion_message
    }
    {
      let assertion_condition = "MARKER" not in result.stdout
      let assertion_message = result.stdout
      assert assertion_condition, assertion_message
    }
  }
}

test test_signature_cli_entry_named_other_than_main_names_the_survivor { |ctx|
  test.expect(
    ctx,
    "cli other() [] {}\n",
    status: 2,
    stderr: ["[parse.cli-entry-name]", "cli main(...)", "cli main other(...)"],
  )?
}

test test_signature_cli_prepared_defaults_alias_parsers_and_kebab_options { |ctx|
  let source = r"""
type Count = UInt
type Tags = List[Int]
const DEFAULT_COUNT = 2 + 2
const DEFAULT_TAGS: Tags = [1, 2]
## Parse typed options without executing defaults.
cli main(root: Path, worker_count: Count = DEFAULT_COUNT, tags: Tags = DEFAULT_TAGS, verbose: Bool = true, delay: Duration = 20ms) [] {
  print ${root} $worker_count ${[f"{tag}" for tag in tags].join(",")} $verbose $delay
}
"""
  let defaults = test.run_script(ctx, source, ["nonexistent"], {}, b"", "signature-defaults.xsh")?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = defaults
    assert assertion_condition, assertion_message
  }
  assert defaults.stdout == """nonexistent 4 1,2 true 20ms
"""
  let supplied = test.run_script(
    ctx,
    source,
    ["nonexistent", "--worker-count=8", "--tags=3", "--verbose=false", "--delay=30ms"],
    {},
    b"",
    "signature-aliases.xsh",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = supplied
    assert assertion_condition, assertion_message
  }
  assert supplied.stdout == """nonexistent 8 1,2,3 false 30ms
"""
  let negative = test.run_script(ctx, source, ["nonexistent", "--worker-count=-1"], {}, b"", "signature-unsigned.xsh")?
  {
    let assertion_condition = ! negative.success
    let assertion_message = negative.stderr
    assert assertion_condition, assertion_message
  }
  assert negative.stdout == ""
  let help = test.run_script(ctx, source, ["-h"], {}, b"", "signature-doc.xsh")?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = help
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "Parse typed options" in help.stdout
    let assertion_message = help.stdout
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "UInt, default: 4" in help.stdout
    let assertion_message = help.stdout
    assert assertion_condition, assertion_message
  }
}

test test_signature_cli_rest_is_ordered_after_option_termination { |ctx|
  let source = r"""
cli main(...operands: List[Str]) [] { print ${operands.join(",")} }
"""
  let result = test.run_script(ctx, source, ["--", "--help", "-h", "last"], {}, b"", "signature-rest.xsh")?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """--help,-h,last
"""
  let empty = test.run_script(ctx, source, [], {}, b"", "signature-empty-rest.xsh")?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = empty
    assert assertion_condition, assertion_message
  }
  assert empty.stdout == "\n"
}

test test_signature_cli_entry_scripts_lint_together_in_a_project { |ctx|
  let root = test.temp_dir(ctx, name: "cli-project")?
  fp"{root}/xsht-config.ini".write("module_path = lib\n")
  fp"{root}/lib".mkdir()
  fp"{root}/bin".mkdir()
  fp"{root}/lib/greet.xsh".write(r"""##! Greetings.

## Builds a greeting.
export pure greeting(name: Str) -> Str {
  "hello " + name
}
""")
  for name in ["tool", "other"] {
    fp"{root}/bin/{name}.xsh".write(r"""use greet

cli main(name = "world") [io] {
  print greet.greeting(name)
}
""")
  }

  let linted = cd (root) {
    run.capture --text "xsht" lint
  }?
  assert linted.status.exited_with(0), linted.stderr
  assert "check.cli-entry" not in linted.stderr, linted.stderr
}

# Argument parsing is a preflight: `--help` and rejected arguments end the run
# before any module-level initializer, of the entry script or of a module it
# imports, has had an effect.
test test_signature_cli_preflight_precedes_imported_and_entry_initializers { |ctx|
  let root = test.temp_dir(ctx, name: "signature-preflight")?
  let imported_marker = fp"{root}/imported-marker"
  let entry_marker = fp"{root}/entry-marker"
  fp"{root}/marker.xsh".write(
    r"""##! Initializer marker module.
## An unsigned worker count.
export type WorkerCount = UInt
proc initialize() [fs, error] -> Int { p"IMPORTED_MARKER".write("ran")?; 1 }
let initialized_marker = initialize()
## A callable exported value.
export pure value() -> Int { initialized_marker }
""".replace("IMPORTED_MARKER", with: imported_marker.display()),
  )
  let script = fp"{root}/entry.xsh"
  script.write(
    r"""##! A checked signature CLI.
use marker
proc initialize() [fs, error] -> Int { p"ENTRY_MARKER".write("ran")?; 1 }
let initialized = initialize()
cli main(root: Path, jobs: marker.WorkerCount = 4) [error] { print ${marker.value()} $initialized $jobs }
""".replace("ENTRY_MARKER", with: entry_marker.display()),
  )
  for {arguments, status} in [
    {arguments: ["--help"], status: 0},
    {arguments: [], status: 2},
    {arguments: ["operand", "--jobs=nope"], status: 2},
    {arguments: ["operand", "--jobs=-1"], status: 2},
  ] {
    let output = run.capture --text ${ctx.xsh_bin} $script @arguments
    assert output.status.exited_with(status), output.stderr
    assert ! imported_marker.exists()?
    assert ! entry_marker.exists()?
    let usage = if status == 0 { output.stdout } else { output.stderr }
    assert "usage:" in usage, usage
  }

  let output = run.capture --text ${ctx.xsh_bin} $script missing-path-is-allowed --jobs=8
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "1 1 8\n"
  assert imported_marker.exists()?
  assert entry_marker.exists()?
}

test test_explicit_cli_help_checks_the_local_interface_before_loading_implementations { |ctx|
  let root = test.temp_dir(ctx, name: "declared-help")?
  let script = fp"{root}/tool.xsh"
  let marker = fp"{root}/marker"
  fp"{root}/broken.xsh".write("""##! A module with an invalid implementation.
## The number supplied by the module.
export pure number() -> Int { "wrong type" }
""")
  script.write(r"""use broken
const HELP = "Plan documentation"
cli main plan() with {help: HELP} { p"MARKER".write("ran")?; print (broken.number()) }
""".replace("MARKER", with: marker.display()))
  for spelling in ["--help", "-h", "help"] {
    let output = run.capture --text ${ctx.xsh_bin} $script plan $spelling
    assert output.status.exited_with(0), output.stderr
    assert output.stdout == "Plan documentation\n", output.stdout
    assert output.stderr == "", output.stderr
  }
  let checked = run.capture --text "xsht" check $script
  assert checked.status.exited_with(2), checked.stderr
  assert "[check.type-mismatch]" in checked.stderr, checked.stderr
  for arguments in [["plan"], ["--help"], ["plan", "--help", "extra"]] {
    let output = run.capture --text ${ctx.xsh_bin} $script @arguments
    assert output.status.exited_with(2), output.stderr
    assert "[check.type-mismatch]" in output.stderr, output.stderr
    assert output.stdout == "", output.stdout
  }
  assert ! marker.exists()?
}

test test_explicit_cli_help_preserves_interface_errors { |ctx|
  for source in [
    """cli main() with {help: "doc"} {}
proc main() {}
""",
    """cli main() with {help: "first"} {}
cli main() with {help: "second"} {}
""",
    """cli main(rows: Record) with {help: "doc"} {}
""",
    """cli main() with {help: "doc", other: 1} {}
""",
  ] {
    let result = test.run_script(ctx, source, ["--help"], {}, b"", "invalid-help.xsh")?
    assert ! result.success, source
    assert "[check.cli-entry]" in result.stderr, result.stderr
    assert result.stdout == "", result.stdout
  }
}

test test_declared_cli_help_resolves_imported_names_in_the_interface { |ctx|
  let root = test.temp_dir(ctx, name: "imported-help-names")?
  fp"{root}/settings.xsh".write("""##! CLI settings.
## The number of jobs to run.
export type Jobs = UInt
""")
  let script = fp"{root}/tool.xsh"
  script.write("""use settings as defaults
const defaults = {jobs: 4}
cli main(jobs: Int = defaults.jobs) with {help: "usage"} { print $jobs }
""")
  let collision = run.capture --text ${ctx.xsh_bin} $script --help
  assert collision.status.exited_with(2), collision.stderr
  assert "[check.duplicate-name]" in collision.stderr, collision.stderr
  assert collision.stdout == "", collision.stdout

  script.write("""use settings as config
cli main(jobs: config.Jobs = 4) with {help: "usage"} { print $jobs }
""")
  let imported = run.capture --text ${ctx.xsh_bin} $script --help
  assert imported.status.exited_with(0), imported.stderr
  assert imported.stdout == "usage\n", imported.stdout
}

test test_selected_cli_retains_references_and_import_order { |ctx|
  let root = test.temp_dir(ctx, name: "selected-command")?
  fp"{root}/support.xsh".write(
    r"""##! Support for the selected command.
proc announce() [io] -> Int { print "support"; 4 }
let initialized = announce()
## A body-derived return type, also reached through a callable alias.
export pure answer() { initialized }
""",
  )
  let marker = fp"{root}/omitted-init"
  fp"{root}/other.xsh".write(
    r"""##! Support for the other command.
proc announce() [fs, io, error] -> Int {
  p"MARKER".write("initializer")?
  print "other"
  7
}
let initialized = announce()
## The other command's answer.
export pure answer() { initialized }
""".replace("MARKER", with: marker.display()),
  )
  let script = fp"{root}/tool.xsh"
  let source = r"""# xsh: selected-cli
use other as secondary
use support
cli main selected(offset: Int = 3) {
  let callback = support.answer
  let result: Int = callback() + offset
  print $result
}
cli main omitted() {
  print ${secondary.answer()}
}
cli main both() {
  print ${support.answer()} ${secondary.answer()}
}
"""
  script.write(source)
  let selected = run.capture --text ${ctx.xsh_bin} $script -- selected --offset=2
  assert selected.status.exited_with(0), selected.stderr
  assert selected.stdout == "support\n6\n", selected.stdout
  assert ! marker.exists()?
  let both = run.capture --text ${ctx.xsh_bin} $script both
  assert both.status.exited_with(0), both.stderr
  assert both.stdout == "other\nsupport\n4 7\n", both.stdout
  assert marker.read_text()? == "initializer"
  let checked = run.capture --text "xsht" check $script
  assert checked.status.exited_with(0), checked.stderr

  script.write(source.replace("# xsh: selected-cli", with: "# ordinary preparation"))
  let eager = run.capture --text ${ctx.xsh_bin} $script -- selected --offset=2
  assert eager.status.exited_with(0), eager.stderr
  assert eager.stdout == "other\nsupport\n6\n", eager.stdout

  script.write(source.replace("offset: Int = 3", with: "offset: Int = support.answer()"))
  let defaulted = run.capture --text ${ctx.xsh_bin} $script -- selected
  assert defaulted.status.exited_with(0), defaulted.stderr
  assert defaulted.stdout == "other\nsupport\n8\n", defaulted.stdout
}

test test_selected_cli_initializes_shared_modules_from_retained_imports { |ctx|
  let root = test.temp_dir(ctx, name: "selected-shared-init")?
  fp"{root}/shared.xsh".write(
    r"""##! A dependency shared by two commands.
proc initialize() [io] -> Int { print "shared"; 4 }
let initialized = initialize()
## Value from the shared initializer.
export pure value() { initialized }
""",
  )
  fp"{root}/independent.xsh".write(
    r"""##! An independent dependency.
proc initialize() [io] -> Int { print "independent"; 6 }
let initialized = initialize()
## Value from the independent initializer.
export pure value() { initialized }
""",
  )
  let transitively_shared = r"""##! A dependency of one command.
use shared
## Value from a shared dependency.
export pure value() { shared.value() }
"""
  fp"{root}/early.xsh".write(transitively_shared)
  fp"{root}/late.xsh".write(transitively_shared)
  let source = r"""# xsh: selected-cli
use early
use independent
use late
cli main selected() { print ${independent.value() + late.value()} }
cli main omitted() { print ${early.value()} }
"""
  let script = fp"{root}/tool.xsh"
  script.write(source)
  let opted = run.capture --text ${ctx.xsh_bin} $script selected
  assert opted.status.exited_with(0), opted.stderr
  assert opted.stdout == "independent\nshared\n10\n", opted.stdout

  script.write(source.replace("# xsh: selected-cli", with: "# ordinary preparation"))
  let eager = run.capture --text ${ctx.xsh_bin} $script selected
  assert eager.status.exited_with(0), eager.stderr
  assert eager.stdout == "shared\nindependent\n10\n", eager.stdout
}

test test_selected_cli_checks_selected_and_eager_checks_all_bodies { |ctx|
  let root = test.temp_dir(ctx, name: "selected-command-errors")?
  let marker = fp"{root}/erroneous-init"
  fp"{root}/support.xsh".write(
    r"""##! Support for the selected command.
proc initialize() [fs, error] -> Int { p"MARKER".write("ran")?; 9 }
let initialized = initialize()
## An inferred filesystem effect.
export proc read_value() { p"missing".read_text()? }
## An inferred return type.
export pure answer() { initialized }
""".replace("MARKER", with: marker.display()),
  )
  let script = fp"{root}/tool.xsh"
  let source = r"""# xsh: selected-cli
use support
cli main selected() with {help: "selected help"} { print "selected" }
cli main effects() [] { let value = support.read_value()? }
cli main cross() { selected() }
cli main returns() { let wrong: Str = support.answer() }
"""
  script.write(source)
  let selected = run.capture --text ${ctx.xsh_bin} $script selected
  assert selected.status.exited_with(0), selected.stderr
  assert selected.stdout == "selected\n", selected.stdout
  let help = run.capture --text ${ctx.xsh_bin} $script selected --help
  assert help.status.exited_with(0), help.stderr
  assert help.stdout == "selected help\n", help.stdout

  let effects = run.capture --text ${ctx.xsh_bin} $script effects
  assert effects.status.exited_with(2), effects.stderr
  assert "[check.effect-violation]" in effects.stderr, effects.stderr
  assert "tool.xsh:4:" in effects.stderr, effects.stderr
  assert effects.stdout == "", effects.stdout
  let cross = run.capture --text ${ctx.xsh_bin} $script cross
  assert cross.status.exited_with(2), cross.stderr
  assert "[check.unresolved-call]" in cross.stderr, cross.stderr
  assert "tool.xsh:5:" in cross.stderr, cross.stderr
  assert cross.stdout == "", cross.stdout

  let returns = run.capture --text ${ctx.xsh_bin} $script returns
  assert returns.status.exited_with(2), returns.stderr
  assert "[check.type-mismatch]" in returns.stderr, returns.stderr
  assert "tool.xsh:6:" in returns.stderr, returns.stderr
  assert returns.stdout == "", returns.stdout

  let checked = run.capture --text "xsht" check $script
  assert checked.status.exited_with(2), checked.stderr
  assert "[check.effect-violation]" in checked.stderr, checked.stderr
  assert "[check.unresolved-call]" in checked.stderr, checked.stderr
  assert "[check.type-mismatch]" in checked.stderr, checked.stderr
  assert ! marker.exists()?

  script.write(source + "cli main broken() { let = }\n")
  let syntax = run.capture --text ${ctx.xsh_bin} $script selected
  assert syntax.status.exited_with(2), syntax.stderr
  assert "[parse." in syntax.stderr, syntax.stderr
  assert "tool.xsh:7:" in syntax.stderr, syntax.stderr
  assert syntax.stdout == "", syntax.stdout
}

test test_signature_cli_preserves_entry_exit_status_and_errors { |ctx|
  for {body, effects, status} in [
    {body: "exit 7", effects: "error, process", status: 7},
    {body: "error.fail(\"entry failed\")?", effects: "error", status: 3},
  ] {
    let output = test.run_script(ctx, f"cli main() [{effects}] {{ {body} }}\n")?
    assert output.status == status, output.stderr
  }
}

# The accepted entry needs a `root` argument, so only the checker reads it.
test test_signature_cli_checks_body_without_registering_a_callable { |ctx|
  let file = test.temp_file(
    ctx,
    name: "entry.xsh",
    contents: bytes.from_text(
  r"""type Root = Path
cli main(root: Root, jobs: Int = 4, ...paths: List[Path]) [error] { guard jobs > 0 else { return error.fail("positive") }; print ${root.display()} ${paths.len()} }
""",
),
  )?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  assert "[check." not in checked.stderr, checked.stderr

  test.expect(
    ctx,
    "cli main() [] {}\nlet callable = main\nmain()\n",
    status: 2,
    stderr: ["[check.unresolved-name]"],
  )?
  test.expect(
    ctx,
    "cli main() [] { p\"file\".read_text()? }\n",
    status: 2,
    stderr: ["[check.effect-violation]"],
  )?
}

test test_signature_cli_rejects_imported_entries_and_misplaced_defaults { |ctx|
  let root = test.temp_dir(ctx, name: "imported-entry")?
  fp"{root}/entry.xsh".write("##! Imported entry.\ncli main() [] {}\n")
  fp"{root}/main.xsh".write("use entry\n")
  let imported = run.capture --text "xsht" check fp"{root}/main.xsh"
  assert imported.status.exited_with(2), imported.stderr
  assert "[check.cli-entry]" in imported.stderr, imported.stderr

  for source in [
    "cli main(verbose: Bool = false, root: Path) [] {}\n",
    "type Count = UInt\ncli main(count: Count = -1) [] {}\n",
  ] {
    test.expect(ctx, source, status: 2, stderr: ["[check.cli-entry]"])?
  }
}

type SelectedPreparation = {kind: Str, lookup: Str, store: Str, proof: Str}
type SelectedReceipt = {preparations: List[SelectedPreparation]}

test test_selected_cli_cache_reports_each_preparation_in_order { |ctx|
  let root = test.temp_dir(ctx, name: "selected-cli-receipt")?
  let cache = fp"{root}/cache"
  assert !cache.exists()?
  let receipt = fp"{root}/receipt.jsonl"
  let script = fp"{root}/tool.xsh"
  let helper = fp"{root}/helper.xsh"
  let original = """##! A command-body dependency.
## The beta result.
export pure value() -> Str { "beta" }
"""
  helper.write(original)
  script.write(r"""# xsh: selected-cli
use helper
cli main alpha() { print "alpha" }
cli main beta() { print (helper.value()) }
""")
  # A new command can miss the interface's argv-selected image too. An edit to
  # an import used only by that command's body leaves the interface reusable.
  for sample in [
    {command: "alpha", output: "alpha", interface_lookup: "miss", interface_store: "stored", command_lookup: "miss", command_store: "stored"},
    {command: "alpha", output: "alpha", interface_lookup: "hit", interface_store: "none", command_lookup: "hit", command_store: "none"},
    {command: "beta", output: "beta", interface_lookup: "miss", interface_store: "stored", command_lookup: "miss", command_store: "stored"},
    {command: "beta", output: "beta", interface_lookup: "hit", interface_store: "none", command_lookup: "hit", command_store: "none"},
    {command: "beta", output: "updated", interface_lookup: "hit", interface_store: "none", command_lookup: "miss", command_store: "stored"},
  ] {
    helper.write(original.replace("\"beta\"", with: "\"updated\"")) when sample.output == "updated"
    receipt.remove() when receipt.exists()
    let result = run.capture --text XSH_PREPARED_CACHE=$cache XSH_PREPARED_CACHE_RECEIPT=$receipt ${ctx.xsh_bin} $script ${sample.command}
    assert result.status.exited_with(0), result.stderr
    assert result.stdout == sample.output + "\n"
    let lines = receipt.read_lines()?
    assert lines.len() == 1
    let ordered = json.decode(lines[0])?.require(SelectedReceipt)?.preparations
    assert [item.kind for item in ordered] == ["interface", "command"]
    assert [item.lookup for item in ordered] == [sample.interface_lookup, sample.command_lookup], f"{sample.command} {sample.output}: {lines[0]}"
    assert [item.store for item in ordered] == [sample.interface_store, sample.command_store]
  }
  receipt.remove()
  script.write("print \"plain\"\n")
  let plain = run.capture --text XSH_PREPARED_CACHE=off XSH_PREPARED_CACHE_RECEIPT=$receipt ${ctx.xsh_bin} $script
  assert plain.status.exited_with(0), plain.stderr
  assert plain.stdout == "plain\n"
  let lines = receipt.read_lines()?
  assert lines.len() == 1
  assert "\"entry\":{\"lookup\":\"disabled\",\"store\":\"none\",\"proof\":\"none\"}" in lines[0]
  assert "\"preparations\"" not in lines[0]
}
