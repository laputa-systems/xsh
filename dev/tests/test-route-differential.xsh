use route_differential as rd

proc fake_binary(directory: Path, name: Str, body: Str) [fs, error] -> Result[Path, Error] {
  let binary = fp"{directory}/{name}"
  binary.write(f"#!/bin/sh\n{body}\n", mode: 0o755)
  binary
}

pure shape_label(shape: rd.Shape) -> Str {
  if shape == rd.kinds[0].shape { "mixed" } else { "frames" }
}

pure has_handed_off_statement(line: Str) -> Bool {
  let text = line.trim()
  text.starts_with("print \"p\"") or text.starts_with("defer {") or text.starts_with("eprint ")
}

pure has_call_row(line: Str) -> Bool {
  let text = line.trim()
  (text.starts_with("let v") and "= noisy(" in text) or text.starts_with("t = t + noisy(") or text.starts_with(
    "t = noisy(",
  )
}

test test_a_seed_gives_one_program {
  for kind in rd.kinds {
    let first = rd.generate(7, kind.shape, kind.toplevel)
    assert first == rd.generate(7, kind.shape, kind.toplevel), shape_label(kind.shape)
    assert rd.program_text(first) != rd.program_text(rd.generate(8, kind.shape, kind.toplevel)), shape_label(kind.shape)
  }
}

test test_every_kind_cycles_in_order {
  assert [rd.kind_for(index) for index in range(8)] == [@rd.kinds, @rd.kinds]
}

test test_the_default_seeds_reach_frames_statements_and_call_rows {
  let programs = [rd.generate(seed, rd.kind_for(seed).shape, rd.kind_for(seed).toplevel) for seed in range(8)]
  let lines = [
    line
    for program in programs
    for line in rd.program_text(program).split("\n")
  ]
  assert ! [line for line in lines if has_call_row(line)].is_empty()
  assert ! [line for line in lines if has_handed_off_statement(line)].is_empty()
  assert ! [line for line in lines if line.starts_with("    ") and (has_call_row(line) or has_handed_off_statement(line))].is_empty()
  assert ! [line for line in lines if line.trim().starts_with("if ") and line.ends_with("{")].is_empty()
}

test test_proc_programs_split_declarations_from_the_entry {
  for kind in rd.kinds {
    continue when kind.toplevel
    let program = rd.generate(3, kind.shape, false)
    assert "proc work(" in program.definitions, shape_label(kind.shape)
    assert "work(" in program.entry, shape_label(kind.shape)
    assert "proc work(" not in program.entry, shape_label(kind.shape)
  }
}

test test_generated_programs_check_and_agree_on_both_routes { |ctx|
  let root = test.temp_dir(ctx, name: "route-programs")?
  for seed in range(8) {
    let kind = rd.kind_for(seed)
    let source = fp"{root}/seed{seed}.xsh"
    source.write(rd.program_text(rd.generate(seed, kind.shape, kind.toplevel)))
    let found = rd.output_differences(ctx.xsh_bin, source)?
    assert found.is_empty(), f"seed {seed}: {found.join("\n")}"
  }
}

test test_equal_routes_report_nothing { |ctx|
  let root = test.temp_dir(ctx, name: "route-equal")?
  let xsh = fake_binary(root, "xsh", "echo out; echo \"executable: $0\" >&2; exit 3")?
  fp"{root}/p.xsh".write("")
  assert rd.output_differences(xsh, fp"{root}/p.xsh")? == []
}

test test_the_forced_route_is_selected_by_the_environment { |ctx|
  let root = test.temp_dir(ctx, name: "route-forced")?
  let xsh = fake_binary(
    root,
    "xsh",
    "if [ \"$XSH_INTERNAL_TEST_FORCE_FRAMES\" = 1 ]; then echo forced; else echo plain; fi",
  )?
  fp"{root}/p.xsh".write("")
  let found = rd.output_differences(xsh, fp"{root}/p.xsh")?
  assert found.len() == 1
  assert "-plain" in found[0] and "+forced" in found[0], found[0]
}

test test_an_inherited_forced_marker_does_not_force_the_default_route { |ctx|
  let root = test.temp_dir(ctx, name: "route-inherited")?
  let xsh = fake_binary(root, "xsh", r"""echo "[${XSH_INTERNAL_TEST_FORCE_FRAMES-unset}]" """)?
  fp"{root}/p.xsh".write("")
  env ({XSH_INTERNAL_TEST_FORCE_FRAMES: "1"}) {
    let found = rd.output_differences(xsh, fp"{root}/p.xsh")?
    assert found.len() == 1
    assert "-[unset]" in found[0] and "+[1]" in found[0], found[0]
  }
}

test test_stderr_and_status_differences_are_reported { |ctx|
  let root = test.temp_dir(ctx, name: "route-stderr")?
  let xsh = fake_binary(root, "xsh", "if [ -n \"$XSH_INTERNAL_TEST_FORCE_FRAMES\" ]; then echo bad >&2; exit 1; fi")?
  fp"{root}/p.xsh".write("")
  let found = rd.output_differences(xsh, fp"{root}/p.xsh")?
  assert found.len() == 2
  assert found[0].starts_with("exit status: default 0, frames 1"), found[0]
  assert found[1].starts_with("stderr differs"), found[1]
}

test test_the_prepared_cache_is_off_for_both_routes { |ctx|
  let root = test.temp_dir(ctx, name: "route-cache")?
  let xsh = fake_binary(root, "xsh", "test \"$XSH_PREPARED_CACHE\" = off || exit 9")?
  fp"{root}/p.xsh".write("")
  assert rd.output_differences(xsh, fp"{root}/p.xsh")? == []
}

test test_a_program_that_does_not_check_is_reported_even_when_both_routes_agree { |ctx|
  let root = test.temp_dir(ctx, name: "route-check-error")?
  let xsh = fake_binary(root, "xsh", "echo \"err[check.type-mismatch]\" >&2; exit 2")?
  fp"{root}/p.xsh".write("")
  let found = rd.output_differences(xsh, fp"{root}/p.xsh")?
  assert found.len() == 1
  assert found[0].starts_with("the program does not check"), found[0]
}

test test_coverage_reports_are_compared_after_normalization { |ctx|
  let root = test.temp_dir(ctx, name: "route-coverage")?
  let program = rd.generate(1, rd.kinds[2].shape, false)
  let same = fake_binary(root, "same", "printf '{\"b\": 1, \"a\": [1]}' > \"$3\"")?
  let reordered = fake_binary(
    root,
    "reordered",
    """if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then
  printf '{"a": [1],\\n "b": 1}' > "$3"
else
  printf '{"b": 1, "a": [1]}' > "$3"
fi""",
  )?
  let different = fake_binary(
    root,
    "different",
    """if [ -n "$XSH_INTERNAL_TEST_FORCE_FRAMES" ]; then
  echo '{"a": 2}' > "$3"
else
  echo '{"a": 1}' > "$3"
fi""",
  )?
  let silent = fake_binary(root, "silent", "exit 1")?

  assert rd.coverage_differences(same, program, fp"{root}/c1")? == []
  assert rd.coverage_differences(reordered, program, fp"{root}/c2")? == []
  assert rd.coverage_differences(different, program, fp"{root}/c3")?[0].starts_with("coverage differs")
  assert rd.coverage_differences(silent, program, fp"{root}/c4")?[0].starts_with("coverage report missing")

  let written = fp"{root}/c1/tests/main.xsh".read_text()?
  assert written.starts_with(program.definitions + "test test_routes {\n")
  assert "  for k in range(3)" in written
}

test test_run_names_the_failing_seed_and_keeps_its_program { |ctx|
  let root = test.temp_dir(ctx, name: "route-run")?
  let xsh = fake_binary(root, "xsh", "if [ -n \"$XSH_INTERNAL_TEST_FORCE_FRAMES\" ]; then echo forced; fi")?
  let keep = fp"{root}/kept"
  let failures = rd.run_differential(rd.Options(xsh:, xsht: p"", seed: 5, count: 2, coverage: false, keep:))?
  assert failures.len() == 2
  assert failures[0].starts_with("seed 5 (mixed, top level)"), failures[0]
  let kept = [entry.name for entry in fs.files(keep)?] |> sort
  assert kept == ["seed5.xsh", "seed6.xsh"]
  let kind = rd.kind_for(5)
  assert fp"{keep}/seed5.xsh".read_text()? == rd.program_text(rd.generate(5, kind.shape, kind.toplevel))
}

test test_the_command_line_exit_status_follows_the_comparison { |ctx|
  let root = test.temp_dir(ctx, name: "route-cli")?
  let good = fake_binary(root, "good", "echo same")?
  let bad = fake_binary(root, "bad", "if [ -n \"$XSH_INTERNAL_TEST_FORCE_FRAMES\" ]; then exit 1; fi")?
  let script = fp"{ctx.file.parent().parent()}/route_differential.xsh"

  let agree = run.capture --text $ctx.xsh_bin $script --xsh $good --count 2
  assert agree.status.exited_with(0), agree.stderr
  assert "2 of 2 programs agree" in agree.stdout, agree.stdout

  let disagree = run.capture --text $ctx.xsh_bin $script --xsh $bad --count 1
  assert disagree.status.exited_with(1), disagree.stderr
  assert "0 of 1 programs agree" in disagree.stdout, disagree.stdout
  assert "exit status: default 0, frames 1" in disagree.stderr, disagree.stderr

  let needs_xsht = run.capture --text $ctx.xsh_bin $script --xsh $good --coverage
  assert needs_xsht.status.exited_with(2), needs_xsht.stderr
  assert "--coverage needs --xsht" in needs_xsht.stderr, needs_xsht.stderr

  let empty = run.capture --text $ctx.xsh_bin $script --xsh $good --count 0
  assert empty.status.exited_with(2), empty.stderr
}

test test_generated_loop_programs_agree_between_the_default_route_and_forced_frames_under_coverage { |ctx|
  let xsht = process.which("xsht")?
  let root = test.temp_dir(ctx, name: "route-seeds")?
  let failures = rd.run_differential(
    rd.Options(xsh: ctx.xsh_bin, xsht:, seed: 0, count: 8, coverage: true, keep: fp"{root}/kept"),
  )?
  assert failures.is_empty(), failures.join("\n")
}
