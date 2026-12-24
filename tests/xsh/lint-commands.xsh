const rejected_spellings = r"""proc label(count: Int, ready: Bool) -> Str {
  let words = {"none": "empty", some: "full"}
  if not count == 0 and ready {
    return words.some
  }
  else {
    return words.none
  }
}
print ${label(1, true)}
"""

type Captured = {status: Status, stdout: Str, stderr: Str}

const depot_module = r"""##! Stock on hand.

## The parts a depot holds.
export type Part = {name: Str, count: Int}

## Why a part cannot be taken.
export error DepotError = Empty(name: Str) | Closed

## Takes one part.
export proc take(name: Str, spare: Int = 0) -> Result[Part, DepotError] {
  return Err(DepotError.Empty(name: name)) when name == "bolt"
  return {name, count: spare}
}
"""

const labels_module = "##! Labels.\n\n## Marks a name.\nexport pure mark(name: Str) -> Str { \"*\" + name }\n"

const takes_a_part = r"""match depot.take("nut") {
  Ok(part) => print ${part.name}
  Err(depot.DepotError.Empty {name}) => print ${name}
  Err(depot.DepotError.Closed) => print closed
}
"""

# Runs `xsht lint` with `arguments` on `file`.
proc lint(file: Path, arguments: List[Str]) [process, env, error] -> Result[Captured] {
  run.capture --text "xsht" lint @arguments $file
}

# Writes `source` to `file`, applies the fixes of `rule` alone, and returns
# the text the file then holds.
proc fixed_by(file: Path, rule: Str, source: Str) [fs, process, env, error] -> Result[Str] {
  file.write(source)
  let fixed = lint(file, ["--fix", "--only", rule])?
  assert fixed.status.exited_with(0) or fixed.status.exited_with(1) or fixed.status.exited_with(2), fixed.stderr
  file.read_text()
}

# Requires `file` to check without a diagnostic and to be laid out as
# `xsht fmt` lays it out.
proc assert_checks_and_formatted(file: Path) [process, env, error] {
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
  let formatted = run.capture --text "xsht" fmt --check $file
  assert formatted.status.exited_with(0), formatted.stderr
}

# The replacement each single-line fix of `rule` offers for `source`, in
# report order.
proc replacements(file: Path, rule: Str, source: Str) [fs, process, env, error] -> Result[List[Str]] {
  file.write(source)
  let reported = lint(file, ["--only", rule])?
  assert "err[" not in reported.stderr, reported.stderr
  let offered = collect {
    for line in reported.stderr.lines() {
      let found = rx"^help: [^>]* -> (.*)$".captures(line)
      yield found[1] when found.len() == 2
    }
  }

  Ok(offered)
}

test test_single_value_command_fstrings_are_fixed { |ctx|
  let dir = test.temp_dir(ctx, name: "command-fstrings")?
  let file = fp"{dir}/commands.xsh"
  let source = """proc main(manifest: Path, name: Str) {
  print f"{manifest.display()}"
  print f"{name}"
}
"""
  file.write(source)
  assert_checks_and_formatted(file)
  let all = lint(file, [])?
  assert "lint.redundant-string-interpolation" not in all.stderr, all.stderr
  assert replacements(file, "lint.redundant-command-fmt", source)? == ["\$name"]
  let fixed = fixed_by(file, "lint.redundant-command-fmt", source)?
  assert fixed == source.replace("print f\"{name}\"", with: "print \$name")
  assert_checks_and_formatted(file)
}

test test_redundant_command_interpolations_for_run_args_are_fixed { |ctx|
  let dir = test.temp_dir(ctx, name: "command-interpolation")?
  let file = fp"{dir}/commands.xsh"
  let source = r"""proc main(name: Str) {
  run echo ${name.lower()}
}
"""
  file.write(source)
  assert_checks_and_formatted(file)
  assert replacements(file, "lint.redundant-command-interpolation", source)? == ["name.lower()"]
  let fixed = fixed_by(file, "lint.redundant-command-interpolation", source)?
  assert fixed == "proc main(name: Str) {\n  run echo name.lower()\n}\n"
  assert_checks_and_formatted(file)
}

test test_path_display_is_dropped_from_command_words { |ctx|
  let dir = test.temp_dir(ctx, name: "command-path-display")?
  let file = fp"{dir}/commands.xsh"
  let source = r"""proc main(foo: Path) {
  print $foo.display()
  print ${foo.display()}
  print foo.display()
  print ${foo.parent().display()}
}
"""
  file.write(source)
  assert_checks_and_formatted(file)

  # One fix per display.
  assert replacements(file, "lint.redundant-path-display", source)?.len() == 4
  let reported = lint(file, ["--only", "lint.redundant-path-display"])?
  assert reported.stderr.split("warn[lint.redundant-path-display]").len() == 5, reported.stderr
  let fixed = fixed_by(file, "lint.redundant-path-display", source)?
  assert fixed == r"""proc main(foo: Path) {
  print $foo
  print ${foo}
  print $foo
  print ${foo.parent()}
}
"""
  assert_checks_and_formatted(file)
}

test test_command_path_display_fixes_pass_native_bytes { |ctx|
  let dir = test.temp_dir(ctx, name: "command-path-bytes")?
  let file = fp"{dir}/commands.xsh"
  let source = r"""let raw = Path.parse_bytes(b"raw\xff name")?
run printf "%s" "--target=${raw.display()}" ?
run printf "%s" ${raw.display()} ?
run printf "%s" (raw.display()) ?
run printf "%s" f"{raw.display()}" ?
run printf "%s" f"{raw}" ?
"""
  file.write(source)
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr

  # An f-string word asks for text, so it is not unwrapped without proof
  # that the Path's bytes are UTF-8.
  assert fixed_by(file, "lint.redundant-command-fmt", source)? == source

  # Dropping `.display()` passes the native bytes the text would replace.
  assert replacements(file, "lint.redundant-path-display", source)? == ["raw", "raw", "\$raw", "raw"]
  let fixed = fixed_by(file, "lint.redundant-path-display", source)?
  assert fixed == r"""let raw = Path.parse_bytes(b"raw\xff name")?
run printf "%s" "--target=${raw}" ?
run printf "%s" ${raw} ?
run printf "%s" $raw ?
run printf "%s" f"{raw}" ?
run printf "%s" f"{raw}" ?
"""
  assert fixed_by(file, "lint.redundant-command-fmt", fixed)? == fixed
}

test test_fix_repairs_rejected_spellings_without_formatting { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-spellings")?
  let file = fp"{dir}/label.xsh"
  assert fixed_by(file, "parse.detached-else", rejected_spellings)? == rejected_spellings.replace(
    "}\n  else",
    with: "} else",
  )
  assert fixed_by(file, "parse.not-prefix", rejected_spellings)? == rejected_spellings.replace(
    "not count == 0",
    with: "!(count == 0)",
  )
  assert fixed_by(file, "parse.quoted-field-label", rejected_spellings)? == rejected_spellings.replace(
    "\"none\":",
    with: "none:",
  )

  file.write(rejected_spellings)
  assert lint(file, [])?.status.exited_with(2)
  assert file.read_text()? == rejected_spellings
  let fixed = lint(file, ["--fix"])?
  assert "err[" not in fixed.stderr, fixed.stderr
  assert_checks_and_formatted(file)
  let ran = run.capture --text "xsh" $file
  assert ran.stdout == "full\n", ran.stderr
}

test test_fix_drops_the_dollar_of_a_name_in_expression_context { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-dollar")?
  let file = fp"{dir}/limit.xsh"
  let source = r"""let limit = 5s
let status = run.status --timeout=$limit true
let rows = [{ran: $status.exited_with(0)}]
print ${rows[0].ran} $limit
"""
  assert fixed_by(file, "parse.dollar-name", source)? == source.replace("=$limit", with: "=limit").replace(
    "$status",
    with: "status",
  )
  assert_checks_and_formatted(file)
}

test test_fix_spells_symbolic_boolean_operators_as_words { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-operators")?
  let file = fp"{dir}/gate.xsh"
  let source = r"""let a = true
let b = false
if a && b || !b { print open }
if a||(b)&&a { print wide }
"""
  assert fixed_by(file, "parse.unsupported-boolean-operator", source)? == r"""let a = true
let b = false
if a and b or !b { print open }
if a or (b) and a { print wide }
"""
  let fixed = lint(file, ["--fix"])?
  assert "err[" not in fixed.stderr, fixed.stderr
  let repaired = file.read_text()?
  assert "if (a and b) or ! b {" in repaired, repaired
  assert "if a or (b and a) {" in repaired, repaired
}

test test_fix_writes_a_foreign_match_guard_as_if { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-guard")?
  let file = fp"{dir}/size.xsh"
  let source = r"""let n: Int = 12
match n {
  big when big > 10 => { print large }
  else => { print small }
}
"""
  assert fixed_by(file, "parse.match-guard", source)? == source.replace("when", with: "if")
  let ran = run.capture --text "xsh" $file
  assert ran.stdout == "large\n", ran.stderr
}

test test_fix_groups_the_fallback_a_comparison_reads { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-fallback")?
  let file = fp"{dir}/count.xsh"
  let source = r"""let count: Int? = null
let ready = true
if ready and count ?? 0 == 0 and count == null { print empty }
"""
  assert fixed_by(file, "check.mixed-logical", source)? == source.replace("count ?? 0", with: "(count ?? 0)")
  let ran = run.capture --text "xsh" $file
  assert ran.stdout == "empty\n", ran.stderr
}

test test_fix_groups_a_bool_fallback_beside_and_or_or { |ctx|
  let dir = test.temp_dir(ctx, name: "bool-fallback")?
  let file = fp"{dir}/flags.xsh"
  let head = "let flag: Bool? = true\nlet ready = false\nlet other = true\n"
  for {mixed, grouped} in [
    {mixed: "flag ?? false and ready", grouped: "(flag ?? false) and ready"},
    {mixed: "flag ?? false or ready", grouped: "(flag ?? false) or ready"},
    {mixed: "ready and flag ?? false", grouped: "ready and (flag ?? false)"},
    {mixed: "ready or flag ?? false", grouped: "ready or (flag ?? false)"},
    {mixed: "ready and flag ?? false and other", grouped: "ready and (flag ?? false) and other"},
    {mixed: "flag ?? false and ready or other", grouped: "((flag ?? false) and ready) or other"},
  ] {
    let source = f"{head}print ({mixed})\n"
    let fixed = fixed_by(file, "exact", source)?
    assert fixed == f"{head}print ({grouped})\n", fixed
  }
}

test test_a_fallback_with_two_readings_gets_no_edit { |ctx|
  let dir = test.temp_dir(ctx, name: "unclear-fallback")?
  let file = fp"{dir}/flags.xsh"
  let head = "let flag: Bool? = true\nlet count: Int? = 3\nlet size = 3\nlet ready = false\nlet other = true\n"
  for mixed in [
    "flag ?? other and ready",
    "flag ?? other or ready",
    "ready and flag ?? other",
    "flag ?? other and ready or other",
    "!flag ?? false and ready",
    "flag ?? count == 3 and ready",
    "count ?? other > 2 and ready",
    "count ?? size > 2 and size < 4",
  ] {
    let source = f"{head}print ({mixed})\n"
    let fixed = fixed_by(file, "exact", source)?
    assert fixed == source, fixed
    let checked = run.capture --text "xsht" check $file
    assert "err[check.mixed-logical]" in checked.stderr, checked.stderr
  }
}

test test_fix_repairs_try_before_an_expression { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-try")?
  let file = fp"{dir}/numbers.xsh"
  let source = r"""let kept = try "12".parse_int()
let captured = try "x".parse_int()?
let nested = try "a".repeat("2".parse_int()?)
let home = env.get("HOME")
let safe = try home?.trim()
"""
  let repaired = fixed_by(file, "parse.try-expression", source)?
  assert repaired == r"""let kept = "12".parse_int()
let captured = try { "x".parse_int()? }
let nested = try "a".repeat("2".parse_int()?)
let home = env.get("HOME")
let safe = home?.trim()
"""

  file.write(
    repaired.replace("try \"a\".repeat(\"2\".parse_int()?)", with: "try { \"a\".repeat(\"2\".parse_int()?)? }"),
  )
  let ran = run.capture --text "xsh" $file
  assert ran.status.exited_with(0), ran.stderr
}

test test_fix_keeps_spelling_repairs_beside_other_errors { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-beside-errors")?
  let file = fp"{dir}/label.xsh"
  let repaired = "let ready = false\nif !ready { print waiting }\n"
  for other in ["let count: Int = \"one\"\n", "let count = = 1\n"] {
    file.write(repaired.replace("!ready", with: "not ready") + other)
    assert fixed_by(file, "parse.not-prefix", file.read_text()?)? == repaired + other
    let checked = run.capture --text "xsht" check $file
    assert checked.status.exited_with(2), checked.stderr
    assert "err[parse.not-prefix]" not in checked.stderr, checked.stderr
  }
}

test test_fix_repairs_no_file_under_an_invalid_config { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-config")?
  let nested = fp"{dir}/nested"
  nested.mkdir()
  fp"{nested}/xsht-config.ini".write("[format]\nline-width = wide\n")
  let refused = fp"{nested}/label.xsh"
  let accepted = fp"{dir}/label.xsh"
  refused.write(rejected_spellings)
  accepted.write(rejected_spellings)
  let fixed = run.capture --text "xsht" lint --fix $refused $accepted
  assert fixed.status.exited_with(2), fixed.stderr
  assert "invalid xsht-config.ini format.line-width" in fixed.stderr, fixed.stderr
  assert refused.read_text()? == rejected_spellings
  assert "  } else {" in accepted.read_text()?
}

test test_fix_repairs_the_applet_a_command_signature_names { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-applet")?
  fp"{dir}/xsht-config.ini".write(
    "[command-signature.tool]\nreviewed-version = 1\npinned-version = 1\ncomplete = true\napplet = tool.xsh\n",
  )
  let applet = fp"{dir}/tool.xsh"
  applet.write("cli main(force: Bool = false) {\n  if not force { print waiting }\n}\n")
  let fixed = lint(applet, ["--fix"])?
  assert "err[" not in fixed.stderr, fixed.stderr
  assert "does not check cleanly" not in fixed.stderr, fixed.stderr
  assert "not force" not in applet.read_text()?
}

test test_fix_joins_a_detached_elif_as_else_if { |ctx|
  let dir = test.temp_dir(ctx, name: "detached-elif")?
  let file = fp"{dir}/size.xsh"
  let source = r"""let size = 3
if size > 5 {
  print large
}
elif size > 2 {
  print medium
}
"""
  let fixed = fixed_by(file, "exact", source)?
  assert "} else if size > 2 {" in fixed, fixed
  let ran = run.capture --text "xsh" $file
  assert ran.stdout == "medium\n", ran.stderr
}

test test_fix_leaves_a_detached_else_whose_comment_it_would_drop { |ctx|
  let dir = test.temp_dir(ctx, name: "rejected-comment")?
  let file = fp"{dir}/label.xsh"
  let source = "let ready = false\nif ready {\n  print yes\n}\n# otherwise wait\nelse {\n  print no\n}\n"
  assert fixed_by(file, "parse.detached-else", source)? == source
}

test test_fix_imports_the_module_a_name_belongs_to { |ctx|
  let dir = test.temp_dir(ctx, name: "missing-import")?
  fp"{dir}/depot.xsh".write(depot_module)
  fp"{dir}/labels.xsh".write(labels_module)
  let file = fp"{dir}/main.xsh"
  let shebang = "#!/usr/bin/env xsh\n##! Takes a part.\n\n"
  let documented = "## Prints a part.\nproc show(part: depot.Part) { print \${part.name} }\n"
  let marked = "use labels\n\nprint \${labels.mark(\"a\")}\n"
  for {source, fixed} in [
    {source: takes_a_part, fixed: "use depot\n\n" + takes_a_part},
    {source: shebang + takes_a_part, fixed: shebang + "use depot\n\n" + takes_a_part},
    {source: documented + takes_a_part, fixed: "use depot\n\n" + documented + takes_a_part},
    {source: marked + takes_a_part, fixed: "use depot\n" + marked + takes_a_part},
  ] {
    let repaired = fixed_by(file, "exact", source)?
    assert repaired == fixed, repaired
    let ran = run.capture --text "xsh" $file
    assert ran.status.exited_with(0), ran.stderr
    assert ran.stdout.ends_with("nut\n"), ran.stdout
  }
}

test test_fix_imports_every_module_a_file_lacks { |ctx|
  let dir = test.temp_dir(ctx, name: "missing-imports")?
  fp"{dir}/depot.xsh".write(depot_module)
  fp"{dir}/labels.xsh".write(labels_module)
  let file = fp"{dir}/main.xsh"
  let repaired = fixed_by(file, "exact", "print \${labels.mark(\"a\")}\n" + takes_a_part)?
  assert "use depot\n" in repaired, repaired
  assert "use labels\n" in repaired, repaired
  let ran = run.capture --text "xsh" $file
  assert ran.stdout == "*a\nnut\n", ran.stderr
}

test test_a_name_the_module_lacks_does_not_withhold_its_import { |ctx|
  let dir = test.temp_dir(ctx, name: "partly-supplied")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  let source = "print \${depot.give(\"nut\")}\n" + takes_a_part
  let repaired = fixed_by(file, "exact", source)?
  assert repaired == "use depot\n\n" + source, repaired
}

test test_an_indented_export_is_offered { |ctx|
  let dir = test.temp_dir(ctx, name: "indented-export")?
  fp"{dir}/labels.xsh".write(labels_module.replace("export pure", with: "  export pure"))
  let source = "print \${labels.mark(\"a\")}\n"
  let repaired = fixed_by(fp"{dir}/main.xsh", "exact", source)?
  assert repaired == "use labels\n\n" + source, repaired
}

test test_an_import_that_reveals_errors_keeps_the_other_repairs { |ctx|
  let dir = test.temp_dir(ctx, name: "revealing-import")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  let source = "let ready = false\nif not ready { print waiting }\nlet part: Int = depot.take(\"nut\")?\nprint $part\n"
  let repaired = fixed_by(file, "exact", source)?
  assert repaired == "use depot\n\n" + source.replace("not ready", with: "!ready"), repaired
  let checked = run.capture --text "xsht" check $file
  assert "err[check.type-mismatch]" in checked.stderr, checked.stderr
}

test test_errors_an_import_reveals_are_reported { |ctx|
  let dir = test.temp_dir(ctx, name: "reported-reveal")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  let known = "let label: Str = 3\nprint $label\n"
  file.write(known + "let part: Int = depot.take(\"nut\")?\nprint $part\n")
  let fixed = lint(file, ["--fix", "--only", "exact"])?
  assert file.read_text()?.starts_with("use depot\n\n")
  assert fixed.status.exited_with(2), fixed.stderr
  assert "let part: Int" in fixed.stderr, fixed.stderr
  assert "let label: Str" not in fixed.stderr, fixed.stderr
}

test test_no_import_is_offered_that_would_not_load { |ctx|
  let dir = test.temp_dir(ctx, name: "import-that-fails")?
  let needs_labels = "##! Notes.\nuse labels\n\n## The note.\nexport pure text() -> Str { labels.mark(\"a\") }\n"
  let uses_itself = labels_module + "\n## Marks a name twice.\nexport pure twice() -> Str { notes.text() }\n"
  fp"{dir}/notes.xsh".write(needs_labels)
  assert fixed_by(fp"{dir}/labels.xsh", "exact", uses_itself)? == uses_itself

  let absent = fp"{dir}/absent"
  absent.mkdir()
  fp"{absent}/notes.xsh".write(needs_labels)
  let reads_notes = "print \${notes.text()}\n"
  assert fixed_by(fp"{absent}/main.xsh", "exact", reads_notes)? == reads_notes

  let linked = fp"{dir}/linked"
  linked.mkdir()
  fp"{linked}/notes.xsh".symlink(to: p"real.xsh")
  let reads_itself = "##! Notes.\n\n## The note.\nexport pure text() -> Str { \"a\" }\n\n## The note again.\nexport pure again() -> Str { notes.text() }\n"
  assert fixed_by(fp"{linked}/real.xsh", "exact", reads_itself)? == reads_itself
}

test test_no_import_is_offered_that_would_not_supply_the_name { |ctx|
  let dir = test.temp_dir(ctx, name: "no-import")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  for source in [
    "print \${absent.take(\"nut\")}\n",
    "print \${depot.give(\"nut\")}\n",
    "print \${depot.spare}\n",
    "use depot as store\n\nprint \${store.take(\"nut\")?.name}\nprint \${depot.take(\"nut\")?.name}\n",
  ] {
    let repaired = fixed_by(file, "exact", source)?
    assert repaired == source, repaired
    let checked = run.capture --text "xsht" check $file
    assert "err[check.unresolved-name]" in checked.stderr, checked.stderr
    assert "check.missing-import" not in checked.stderr, checked.stderr
  }
}

test test_no_import_is_offered_for_a_name_only_written_in_text { |ctx|
  let dir = test.temp_dir(ctx, name: "export-in-text")?
  let quoted = "const note = r\"\"\"\nexport type Part = Int\n\"\"\"\n"
  fp"{dir}/depot.xsh".write("##! Notes.\n\n" + quoted + "\n## The note.\nexport pure text() -> Str { note }\n")
  let file = fp"{dir}/main.xsh"
  let source = "let part: depot.Part = 1\nprint $part\n"
  assert fixed_by(file, "exact", source)? == source
  let checked = run.capture --text "xsht" check $file
  assert "check.missing-import" not in checked.stderr, checked.stderr
}

test test_no_import_is_offered_over_a_name_the_file_declares { |ctx|
  let dir = test.temp_dir(ctx, name: "import-over-binding")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  let shows = "\n\nproc show(part: depot.Part) { print \${part.name} }\n\nshow({name: \"nut\", count: depot})\n"
  for binding in ["let depot = 1", "let {depot} = {depot: 1}", "let {stock: {held: depot}} = {stock: {held: 1}}"] {
    let source = binding + shows
    assert fixed_by(file, "exact", source)? == source
    let checked = run.capture --text "xsht" check $file
    assert "check.missing-import" not in checked.stderr, checked.stderr
  }
}

test test_the_runtime_and_the_checker_name_the_same_missing_import { |ctx|
  let dir = test.temp_dir(ctx, name: "import-in-both")?
  fp"{dir}/depot.xsh".write(depot_module)
  let file = fp"{dir}/main.xsh"
  file.write(takes_a_part)
  for tool in [["xsh"], ["xsht", "check"]] {
    let refused = run.capture --text @tool $file
    assert refused.status.exited_with(2), refused.stderr
    assert "err[check.missing-import]: module `depot` is not imported" in refused.stderr, refused.stderr
  }
}
