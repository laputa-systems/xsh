use performance.par_map

proc sample(output: Str, workers: Int, complete = true, buffered_bytes = 64) -> par_map.Sample {
  let stage = par_map.Stage(
    workers:,
    items: 8,
    buffered_results: 8,
    buffered_bytes:,
    input_bytes: 0,
    worker: [par_map.Worker(setup_ns: 2, start_delay_ns: 3, busy_ns: 4)],
  )
  par_map.Sample(
    output:,
    wall_ns: 2,
    cpu_ns: 1,
    report: par_map.Report(complete:, stages: [stage], sites: [par_map.Site(10)]),
  )
}

# A stand-in for xsh: prints the prepared-cache setting it inherited.
proc cache_echo(directory: Path) -> Result[Path, Error] {
  let program = fp"{directory}/xsh"
  program.write(r"""#!/bin/sh
printf '%s\n' "${XSH_PREPARED_CACHE-unset}"
""")
  run chmod 755 $program
  Ok(program)
}

test test_setup_worker_counts_do_not_measure_thread_creation {
  let row = par_map.evaluate("setup-20", [sample("8\n", 4)], [sample("8\n", 80)])?
  assert row.verdict == "inconclusive: worker assignments increased; thread creation unmeasured"
  assert row.a["workers"] == 4.0 and row.b["workers"] == 80.0
  assert row.output == "8"
  assert row.cpu_ratios == [1.0] and row.wall_ratios == [1.0]
}

# The actual setup fixtures dispatch 4 workers once or 4 workers in each
# of 20 stages. Their profiles cannot say how many threads were reused.
test test_actual_setup_profiles_count_assignments_not_thread_creation { |ctx|
  let root = ctx.file.parent().parent().parent()
  let fixtures = fp"{root}/dev/performance/par_map"
  let report = fp"{ctx.temp_root}/profile.json"
  let xsh = ctx.xsh_bin.display()
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht".display()
  let one = par_map.measure_fixture(xsh, xsht, fp"{fixtures}/setup-one.xsh", report, root, ctx.temp_root)?
  let many = par_map.measure_fixture(xsh, xsht, fp"{fixtures}/setup-many.xsh", report, root, ctx.temp_root)?
  let row = par_map.evaluate("setup-20", [one], [many])?
  assert row.output == "101000"
  assert row.a["workers"] == 4.0 and row.b["workers"] == 80.0
  assert row.a["items"] == 2000.0 and row.b["items"] == 2000.0
  assert (par_map.row_lines(row)?)[0] == "setup-20: inconclusive: worker assignments increased; thread creation unmeasured; output 101000"
}

test test_rejects_mismatched_output_and_incomplete_profile {
  assert par_map.evaluate("setup", [sample("a", 4)], [sample("b", 20)]) is Err(_)
  assert par_map.evaluate("setup", [sample("a", 4, complete: false)], [sample("a", 20)]) is Err(_)
  assert par_map.evaluate("setup", [], []) is Err(_)
  assert par_map.evaluate("setup", [sample("a", 4)], [sample("a", 4), sample("a", 4)]) is Err(_)
  let empty = {...sample("a", 4), report: par_map.Report(complete: true, stages: [], sites: [])}
  assert par_map.evaluate("setup", [empty], [sample("a", 4)]) is Err(_)
}

test test_nested_count_alone_does_not_prove_oversubscription {
  let row = par_map.evaluate("nested-4", [sample("a", 16)], [sample("a", 20)])?
  assert "inconclusive" in row.verdict
}

test test_retention_and_ordered_buffering_use_retained_bytes {
  let small = sample("a", 4)
  let large = sample("a", 4, buffered_bytes: 128)
  assert "confirmed" in par_map.evaluate("retention", [small], [large])?.verdict
  assert "refuted" in par_map.evaluate("retention", [small], [small])?.verdict
  assert "confirmed" in par_map.evaluate("ordered-buffering", [large], [large])?.verdict
  assert "refuted" in par_map.evaluate("ordered-buffering", [small], [large])?.verdict
  let none = sample("a", 4, buffered_bytes: 0)
  assert "refuted" in par_map.evaluate("ordered-buffering", [none], [none])?.verdict
}

test test_capture_attribution_is_inconclusive {
  let row = par_map.evaluate("capture", [sample("a", 4)], [sample("a", 4)])?
  assert "inconclusive" in row.verdict
  assert par_map.evaluate("setup-20", [sample("a", 4)], [sample("a", 4)])?.verdict == "inconclusive: worker assignments did not increase; thread creation unmeasured"
}

test test_stage_totals_sum_every_stage_worker_and_site {
  let one = sample("a", 4).report
  let report = par_map.Report(complete: true, stages: [@one.stages, @one.stages], sites: [@one.sites, par_map.Site(5)])
  let totals = par_map.stage_totals(report)
  assert (totals.keys() |> sort) == (par_map.TOTAL_KEYS |> sort)
  assert totals["workers"] == 8 and totals["items"] == 16 and totals["busy_ns"] == 8
  assert totals["buffered_bytes"] == 128 and totals["site_alloc_bytes"] == 15
}

test test_medians_print_as_the_python_runner_printed_them {
  let odd = par_map.evaluate(
    "setup-5",
    [sample("a", 4), sample("a", 4), sample("a", 6)],
    [sample("a", 20), sample("a", 20), sample("a", 20)],
  )?
  assert par_map.python_totals(odd.a, 3)? == "{'workers': 4, 'items': 8, 'setup_ns': 2, 'start_delay_ns': 3, 'busy_ns': 4, 'buffered_results': 8, 'buffered_bytes': 64, 'input_bytes': 0, 'site_alloc_bytes': 10}"
  let even = par_map.evaluate("setup-5", [sample("a", 4), sample("a", 5)], [sample("a", 20), sample("a", 20)])?
  assert par_map.python_totals(even.a, 2)?.starts_with("{'workers': 4.5, 'items': 8.0, ")
  let lines = par_map.row_lines(odd)?
  assert lines[0] == "setup-5: inconclusive: worker assignments increased; thread creation unmeasured; output a"
  assert lines[1].starts_with("  profile medians: {'workers': 4, ") and " -> {'workers': 20, " in lines[1]
  assert lines[2] == "  paired B/A ratios: CPU 1.00x (1.00x-1.00x), wall 1.00x (1.00x-1.00x)"
}

test test_spread_matches_python_median_min_and_max {
  let odd = par_map.spread([3.0, 1.5, 2.0])?
  assert odd.median == 2.0 and odd.min == 1.5 and odd.max == 3.0
  let even = par_map.spread([4.0, 1.0, 3.0, 2.0])?
  assert even.median == 2.5 and even.min == 1.0 and even.max == 4.0
  assert par_map.spread([]) is Err(_)
}

test test_artifact_shapes_match_the_recorded_payloads {
  for {shape, total, largest} in [
    {shape: "small", total: 16, largest: 1},
    {shape: "uniform", total: 4096, largest: 256},
    {shape: "skewed", total: 1084, largest: 1024},
  ] {
    let blocks = par_map.shape_blocks(shape) ?? []
    assert blocks.len() == 16
    assert (blocks |> sum) == total and (blocks |> max)? == largest
  }

  assert par_map.shape_blocks("huge") == null
}

test test_children_get_fresh_source_whatever_the_caller_sets { |ctx|
  let directory = ctx.temp_root
  let program = cache_echo(directory)?
  # The caller may leave the variable unset, set it empty or point it at a
  # cache of its own; the children see `off` every time.
  assert par_map.command([program.display()], directory, directory)?.stdout == "off\n"
  assert par_map.artifact_case([program.display()], directory, b"off\n", directory)?.wall > 0.0
  for caller in ["", "/var/tmp/caller-prepared-cache"] {
    let done = env ({XSH_PREPARED_CACHE: caller}) {
      par_map.command([program.display()], directory, directory)?
    }?
    assert done.stdout == "off\n"
    let timing = env ({XSH_PREPARED_CACHE: caller}) {
      par_map.artifact_case([program.display()], directory, b"off\n", directory)?
    }?
    assert timing.wall > 0.0
  }
}

test test_command_fails_on_nonzero_exit { |ctx|
  let outcome = try { par_map.command(["sh", "-c", "echo broken >&2; exit 4"], ctx.temp_root, ctx.temp_root)? }
  match outcome {
    Ok(_) => assert false
    Err(error) => assert "exit 4: broken" in error.message
  }
}

test test_artifact_case_checks_status_output_stderr_and_effects { |ctx|
  let scratch = ctx.temp_root
  let directory = fp"{scratch}/execution"
  directory.mkdir()
  assert par_map.artifact_case(["sh", "-c", "echo ok"], directory, b"ok\n", scratch)?.cpu >= 0.0
  for {argv, reason} in [
    {argv: ["sh", "-c", "echo ok; exit 1"], reason: "exit 1"},
    {argv: ["sh", "-c", "echo other"], reason: "stdout differs"},
    {argv: ["sh", "-c", "echo ok; echo noise >&2"], reason: "stderr noise"},
    {argv: ["sh", "-c", "echo ok; touch left-behind"], reason: "working directory changed"},
  ] {
    let outcome = try { par_map.artifact_case(argv, directory, b"ok\n", scratch)? }
    match outcome {
      Ok(_) => assert false
      Err(error) => assert reason in error.message
    }
  }
}

test test_profiled_output_must_match_the_plain_run { |ctx|
  let scratch = ctx.temp_root
  let report = fp"{scratch}/profile.json"
  let fixture = fp"{scratch}/fixture.xsh"
  fixture.write("print 1\n")
  let profile = r"""{"complete": true, "stages": [{"workers": 4, "items": 8, "buffered_results": 8, "buffered_bytes": 64, "input_bytes": 0, "worker": [{"setup_ns": 2, "start_delay_ns": 3, "busy_ns": 4, "wall_ns": 9}]}], "sites": [{"alloc_bytes": 10, "calls": 1}], "format": 1}"""
  let xsh = fp"{scratch}/fake-xsh"
  xsh.write("#!/bin/sh\necho 6\n")
  let agreeing = fp"{scratch}/fake-xsht"
  agreeing.write(fake_xsht(profile, "6"))
  let differing = fp"{scratch}/other-xsht"
  differing.write(fake_xsht(profile, "7"))
  run chmod 755 $xsh $agreeing $differing
  let measured = par_map.measure_fixture(xsh.display(), agreeing.display(), fixture, report, scratch, scratch)?
  assert measured.output == "6\n"
  assert measured.report.stages[0].worker[0].busy_ns == 4
  assert par_map.stage_totals(measured.report)["site_alloc_bytes"] == 10
  let outcome = try { par_map.measure_fixture(xsh.display(), differing.display(), fixture, report, scratch, scratch)? }
  assert outcome is Err(_)
}

test test_cli_rejects_bad_repeats_and_shapes { |ctx|
  let script = fp"{ctx.file.parent().parent()}/performance/par_map.xsh"
  for {arguments, message} in [
    {arguments: ["--repeats", "0"], message: "--repeats expects value >= 1"},
    {arguments: ["--artifact-hashes", "huge"], message: "invalid choice: 'huge'"},
  ] {
    let launched = run.capture --text $ctx.xsh_bin $script @arguments
    assert launched.status.shell_code()? == 2
    assert message in launched.stderr
    assert launched.stdout == ""
  }
}

test test_artifact_hashes_runs_the_fixture_against_serial_digests { |ctx|
  let root = ctx.file.parent().parent().parent()
  let result = par_map.artifact_hashes(ctx.xsh_bin, 1, "small", root)?
  assert result.shape == "small" and result.files == 16 and result.bytes == 1048576
  assert (result.samples.keys() |> sort) == ["1", "8"]
  assert result.samples["1"].len() == 1 and result.samples["8"].len() == 1
  assert result.wall_speedup.median > 0.0
}

# A stand-in for `xsht profile --json REPORT FIXTURE`: writes `profile` to
# REPORT, prints `output` and the summary line.
pure fake_xsht(profile: Str, output: Str) -> Str {
  "#!/bin/sh\nprintf '%s' '" + profile + r"""' > $3""" + f"\necho {output}\necho 'profile: complete: true'\n"
}
