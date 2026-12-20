use leases
use performance.core_bench
use performance.core_cases as cases
use performance.core_trace_run as trace
use performance.measure
use performance.owned_case
use performance.workloads as traces

# Native port of the core benchmark and core trace tests of
# dev/performance/test_core_cases.py (CoreBenchTests and the core trace
# cases of CoreCasesTests). The Python tests patched run.invoke, execute and
# sys.platform; these run the real runner against shell scripts that stand in
# for xsh, xsht and the native awk.

# A stand-in xsht: a script that logs its arguments, copies the trace file
# to the --trace-file it is given, shows the lease file (if its directory
# names one), prints the stdout and stderr files and exits with status.
const FAKE_XSHT = r"""dir=$(dirname "$0")
: > "$dir/arguments"
previous=
for word in "$@"; do
  printf '%s\n' "$word" >> "$dir/arguments"
  if [ "$previous" = --trace-file ]; then file=$word; fi
  previous=$word
done
if [ -f "$dir/trace" ]; then cp "$dir/trace" "$file"; fi
if [ -f "$dir/lease" ]; then cat "$(cat "$dir/lease")" >&2; fi
if [ -f "$dir/sleep" ]; then sleep "$(cat "$dir/sleep")"; fi
cat "$dir/stdout"
cat "$dir/stderr" >&2
exit "$(cat "$dir/status")"
"""

const BENCH = "dev/performance/cli/core_bench.xsh"
const TRACE = "dev/performance/core_trace.xsh"

# The checkout whose scripts the cases name.
pure source_root(ctx: TestContext) -> Path {
  ctx.file.parent().parent().parent()
}

# Writes an executable #!/bin/sh script.
proc script(path: Path, body: Str) [fs, error] {
  path.write("#!/bin/sh\n" + body, mode: 0o755)
}

proc scratch(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  test.temp_dir(ctx, name:)?.resolve()
}

# The invocation of the stand-in xsh at binary.
pure invocation(name: Str, expected: Bytes, binary: Path) -> core_bench.Invocation {
  core_bench.Invocation(name:, expected_stdout: expected, argv: [binary.display()])
}

# The message of the oracle failure of a measured run, or "" when it passed.
proc oracle_failure(
  command: core_bench.Invocation,
  directory: Path,
  timeout: Duration = 10s,
) [fs, process, env, time, error] -> Str {
  match core_bench.measure_command(command, directory, timeout, null, directory) {
    Ok(_) => ""
    Err(core_bench.BenchError.Oracle {message}) => message
    Err(core_bench.BenchError.Timeout {message}) => message
    Err(failure) => f"unexpected: {failure.message}"
  }
}

test test_native_awk_identity_uses_the_applet_alias_and_accepts_busybox_error_banner { |ctx|
  let root = scratch(ctx, "busybox")?
  let log = fp"{root}/log"
  let applet = fp"{root}/awk"
  script(
    applet,
    f"printf '%s\\n' \"$*\" >> '{log}'\nprintf 'awk: unrecognized option: --version\\nBusyBox v1.38.0 test\\n' >&2\nexit 2\n",
  )
  let identity = core_bench.native_identity(applet, "awk", null, root)?
  assert identity == "BusyBox v1.38.0 test awk applet", identity
  assert log.read_text()?.split("\n")[0] == "--version"
  # Other families name the resolved executable and never run it.
  assert core_bench.native_identity(applet, "sort", null, root)? == applet.resolve()?.display()
  assert log.read_text()?.split("\n").len() == 2
}

test test_native_awk_identity_recognizes_gnu_and_mawk { |ctx|
  let root = scratch(ctx, "banners")?
  let gnu = fp"{root}/gnu"
  script(gnu, "echo 'GNU Awk 5.3.2, API 4.0'\n")
  assert core_bench.native_identity(gnu, "awk", null, root)? == "GNU Awk 5.3.2, API 4.0"
  let mawk = fp"{root}/mawk"
  script(
    mawk,
    "case \"$1\" in\n  --version) echo 'mawk: not an option: --version' >&2; exit 2 ;;\n  *) echo 'mawk 1.3.4 20200120' ;;\nesac\n",
  )
  assert core_bench.native_identity(mawk, "awk", null, root)? == "mawk 1.3.4 20200120"
  # The banner of a failing probe is not an identity: the path stands in.
  let broken = fp"{root}/broken"
  script(broken, "echo 'some awk 1'\nexit 3\n")
  assert core_bench.native_identity(broken, "awk", null, root)? == broken.resolve()?.display()
}

test test_summaries_report_median_and_range_per_metric {
  let samples: Map[List[core_bench.Sample]] = {
    "core-wc-small": [
      core_bench.Sample(wall_ns: 300000000, cpu_ns: 150000000, cycles: 300000),
      core_bench.Sample(wall_ns: 100000000, cpu_ns: 50000000, cycles: 100000),
      core_bench.Sample(wall_ns: 200000000, cpu_ns: 100000000, cycles: 200000),
    ],
    "core-json-small": [
      core_bench.Sample(wall_ns: 1000000000, cpu_ns: 1000000000, cycles: 10),
      core_bench.Sample(wall_ns: 3000000000, cpu_ns: 3000000000, cycles: 30),
      core_bench.Sample(wall_ns: 2000000000, cpu_ns: 2000000000, cycles: 20),
    ],
  }
  let result = core_bench.evaluate(samples)?
  assert result.samples == 3
  assert result.cycles
  let wc = result.cases.get("core-wc-small")?
  assert wc.wall.median == 0.2 and wc.wall.min == 0.1 and wc.wall.max == 0.3
  assert wc.cpu.median == 0.1
  let counted = result.cases.get("core-json-small")?
  let cycles = counted.cycles ?? measure.Description(median: 0.0, min: 0.0, max: 0.0)
  assert cycles.median == 20.0 and cycles.min == 10.0 and cycles.max == 30.0
  # Cycles appear in the written result only when they were counted.
  let written = json.encode(core_bench.evaluation_json(result))?
  assert "\"cycles\":{\"max\":30.0,\"median\":20.0,\"min\":10.0}" in written, written
}

test test_describe_floats_preserves_signed_zero_tie_order {
  let result = core_bench.describe_floats([0.0, -0.0])?
  assert json.encode(result.min)? == "0.0"
  assert json.encode(result.max)? == "-0.0"
  assert core_bench.describe_floats([]) is Err(_)
}

test test_unequal_or_partial_samples_are_rejected {
  let one = core_bench.Sample(wall_ns: 1000000000, cpu_ns: 1000000000, cycles: null)
  let uneven: Map[List[core_bench.Sample]] = {a: [one], b: []}
  if let Err(core_bench.BenchError.Samples {message}) = core_bench.evaluate(uneven) {
    assert "same nonzero sample count" in message
  } else {
    assert false, "unequal sample counts must be rejected"
  }

  let partial: Map[List[core_bench.Sample]] = {
    a: [one, core_bench.Sample(wall_ns: 1000000000, cpu_ns: 1000000000, cycles: 5)],
  }
  if let Err(core_bench.BenchError.Samples {message}) = core_bench.evaluate(partial) {
    assert "incomplete cycle" in message
  } else {
    assert false, "partial cycles must be rejected"
  }

  let unmeasured: Map[List[core_bench.Sample]] = {}
  if let Err(core_bench.BenchError.Samples {message}) = core_bench.evaluate(unmeasured) {
    assert "no cases measured" in message
  } else {
    assert false, "no cases must be rejected"
  }
}

test test_a_run_counts_only_when_stdout_matches_the_oracle { |ctx|
  let root = scratch(ctx, "oracle")?
  let ok = fp"{root}/ok"
  script(ok, "printf 'ok\\n'\n")
  let sample = core_bench.measure_command(invocation("core-wc-small", b"ok\n", ok), root, 10s, null, root)?
  assert sample.cycles == null
  assert sample.wall_ns > 0
  let no = fp"{root}/no"
  script(no, "printf 'no\\n'\n")
  assert "differs from the oracle" in oracle_failure(invocation("core-wc-small", b"ok\n", no), root)
}

test test_a_run_gets_fresh_source_whatever_the_caller_sets { |ctx|
  let root = scratch(ctx, "fresh")?
  let probe = fp"{root}/xsh"
  script(
    probe,
    r"""printf '%s\n' "${XSH_PREPARED_CACHE-unset}"
""",
  )
  let command = invocation("core-wc-small", b"off\n", probe)
  let _ = core_bench.measure_command(command, root, 10s, null, root)?
  env ({XSH_PREPARED_CACHE: "/var/tmp/caller-prepared-cache"}) {
    let _ = core_bench.measure_command(command, root, 10s, null, root)?
  }?
}

test test_each_matrix_family_checks_the_timed_workload_output { |ctx|
  let root = scratch(ctx, "families")?
  let expected = fp"{root}/expected"
  let binary = fp"{root}/xsh"
  script(binary, "cat \"$(dirname \"$0\")/expected\"\n")
  for family in core_bench.FAMILIES {
    let workload = cases.prepare_case(f"core-{family}-small", fixtures: root, source_root: source_root(ctx))?
    let directory = fp"{root}/{workload.name}"
    let command = core_bench.Invocation(workload.name, workload.expected_stdout, [binary.display()])
    expected.write(workload.expected_stdout)
    let _ = core_bench.measure_command(command, directory, 10s, null, root)?
    expected.write(bytes.concat([workload.expected_stdout, b"wrong\n"]))
    assert "stdout differs" in oracle_failure(command, directory), family
  }
}

test test_expected_stdout_with_stderr_effect_or_timeout_is_rejected { |ctx|
  let root = scratch(ctx, "rejected")?
  for extra in ["printf warning >&2", "touch unexpected", "exec sleep 3"] {
    let binary = fp"{root}/xsh"
    script(binary, f"printf ok\n{extra}\n")
    let found = oracle_failure(core_bench.Invocation("core-wc-small", b"ok", [binary.display()]), root, 100ms)
    assert "oracle" in found, extra
    fp"{root}/unexpected".remove()
  }
}

test test_a_missing_program_and_a_timeout_are_distinct_failures { |ctx|
  let root = scratch(ctx, "distinct")?
  let command = invocation("core-wc-small", b"ok\n", fp"{root}/missing")
  if let Err(failure) = core_bench.measure_command(command, root, 10s, null, root) {
    assert failure.message.starts_with("[Errno 2] No such file or directory"), failure.message
  } else {
    assert false, "a missing program must fail"
  }

  let slow = fp"{root}/slow"
  script(slow, "exec sleep 3\n")
  if let Err(core_bench.BenchError.Timeout {message}) = core_bench.measure_command(
    invocation("core-wc-small", b"", slow),
    root,
    100ms,
    null,
    root,
  ) {
    assert message == "core-wc-small: timeout violates the oracle"
  } else {
    assert false, "an overlong run must time out"
  }
}

test test_the_window_lock_serializes_runs_and_is_released_afterwards { |ctx|
  let root = scratch(ctx, "window")?
  let held = scratch(ctx, "window-lock")?
  let lock = fp"{held}/window.lock"
  let ok = fp"{root}/ok"
  script(ok, "printf 'ok\\n'\n")
  let _ = core_bench.measure_command(invocation("core-wc-small", b"ok\n", ok), root, 10s, lock, root)?
  assert lock.exists()?
  let free = fs.lock(lock, nonblocking: true)?
  let busy = try { fs.lock(lock, nonblocking: true)? }
  assert busy is Err(_)
  assert core_bench.window(null)? == null
  let _ = free
}

test test_text_comparators_match_the_shared_oracle { |ctx|
  if let Ok(python) = process.which("python3") {
    let root = scratch(ctx, "comparators")?
    let sysname = system.uname()?.sysname
    for family in ["wc", "sort", "awk"] {
      let case = cases.prepare_case(f"core-{family}-small", fixtures: root, source_root: source_root(ctx))?
      let rows = core_bench.comparators(case, fp"/unused/xsh", source_root(ctx).resolve()?, python)?
      let directory = fp"{root}/{case.name}"
      for row in rows {
        continue when row.key == "xsh" or row.key == "xsh_direct"
        # BSD wc pads its count, which the exact oracle refuses.
        continue when row.key == "native" and family == "wc" and sysname != "Linux"
        assert oracle_failure(row.command, directory, 60s) == "", f"{family} {row.key}"
      }

      let bad = core_bench.Invocation(case.name, b"wrong", rows[2].command.argv)
      assert "stdout differs" in oracle_failure(bad, directory, 60s), family
    }
  }
}

test test_direct_awk_comparator_uses_the_shared_input_and_oracle { |ctx|
  if let Ok(python) = process.which("python3") {
    let root = scratch(ctx, "direct")?
    for shape in ["small", "medium", "large"] {
      let legacy = fp"{root}/legacy-source"
      fp"{legacy}/core".mkdir()
      let prepared = cases.prepare_case(f"core-awk-{shape}", fixtures: root, source_root: legacy)?
      let rows = core_bench.comparators(prepared, fp"/unused/xsh", source_root(ctx), python)?
      assert [row.key for row in rows] == ["xsh", "native", "python", "xsh_direct"], shape
      let direct = rows[3].command
      assert direct.expected_stdout == prepared.expected_stdout
      assert fp"{rows[0].command.argv[1]}" == fp"{legacy}/core/awk.xsh"
      assert direct.argv[0] == "/unused/xsh"
      assert direct.argv[2] == "--"
      assert direct.argv[3] == prepared.arguments[-1]
      assert fp"{direct.argv[1]}" == fp"{source_root(ctx)}/dev/performance/fixtures/core-cases/direct-aggregate.xsh"
      assert ! fp"{legacy}/dev/performance/fixtures/core-cases/direct-aggregate.xsh".exists()?
      fp"{root}/core-awk-{shape}".remove()
    }

    # Only the wc, sort and awk cases have comparators.
    let json = cases.prepare_case("core-json-small", fixtures: root, source_root: source_root(ctx))?
    if let Err(core_bench.BenchError.Comparator {message}) = core_bench.comparators(
      json,
      fp"/unused/xsh",
      source_root(ctx),
      python,
    ) {
      assert "only support wc, sort and awk" in message
    } else {
      assert false, "json has no comparators"
    }
  }
}

test test_comparison_rounds_rotate_and_reverse {
  let keys = ["xsh", "native", "python"]
  assert core_bench.rotation(keys, 0) == ["xsh", "native", "python"]
  assert core_bench.rotation(keys, 1) == ["xsh", "python", "native"]
  assert core_bench.rotation(keys, 2) == ["python", "xsh", "native"]
  assert core_bench.rotation(keys, 3) == ["python", "native", "xsh"]
}

# ---- core_trace: check_case against a stand-in xsht ----

# The JSONL of one trace row.
proc row_line(row: Map[Any]) [error] -> Result[Str, Error] {
  json.encode(row)
}

pure success() -> Map[Any] {
  {kind: "exit", code: 0, success: true}
}

pure none() -> Map[Any] {
  {type: "none"}
}

# The frame of a trace: script enter and exit around rows, then the syscall
# summary of 17 calls (the port of framed_trace of the Python test).
proc framed(rows: List[Map[Any]]) [error] -> Result[Str, Error] {
  var lines = [row_line({kind: "script.enter", event_id: 1, parent_event_id: null, depth: 0, payload: none()})?]
  for row in rows {
    lines += [row_line(row)?]
  }

  lines += [row_line({kind: "script.exit", event_id: rows.len() + 2, parent_event_id: 1, depth: 0, payload: none()})?]
  lines += [row_line({type: "syscall.summary", syscall_count: 17})?]
  Ok(lines.join("\n") + "\n")
}

# The rows of count pipelines of two segments each, numbered from 2; with
# lose_segment the first segment end of the first pipeline is missing.
proc pipeline_rows(count: Int, lose_segment: Bool = false) -> List[Map[Any]] {
  var next = 2
  let rows: List[Map[Any]] = collect {
    for pipeline in range(count) {
      let enter = next
      next += 1
      yield {kind: "pipeline.enter", event_id: enter, parent_event_id: 1, payload: none()}
      for index in range(2) {
        continue when lose_segment and pipeline == 0 and index == 0
        let payload: Map[Any] = {
          type: "pipeline.segment.end",
          index: index,
          pid: enter * 10 + index,
          error: null,
          status: success(),
        }
        yield {kind: "pipeline.segment.end", event_id: next, parent_event_id: enter, payload: payload}
        next += 1
      }

      let ending: Map[Any] = {type: "pipeline.end", error: null, status: success()}
      yield {kind: "pipeline.exit", event_id: next, parent_event_id: enter, payload: ending}
      next += 1
    }
  }

  rows
}

# The rows of one completed helper run.
pure run_rows() -> List[Map[Any]] {
  let argument: Map[Any] = {display: "x", hex: "78"}
  let start: Map[Any] = {type: "run.start", target: argument, argv: [], cwd: argument, env: []}
  let ended: Map[Any] = {type: "run.end", pid: 3, status: success(), error: null}
  [
    {kind: "run.start", event_id: 2, parent_event_id: 1, payload: start},
    {kind: "run.end", event_id: 3, parent_event_id: 2, payload: ended},
  ]
}

# Where the stand-in lives and works.
type Fake = {xsht: Path, directory: Path, scratch: Path}

# A stand-in xsht that prints stdout, writes trace (when given) and exits 0.
proc fake_xsht(ctx: TestContext, name: Str, stdout: Bytes, trace: Str?) [fs, error] -> Result[Fake, Error] {
  let directory = scratch(ctx, f"{name}-xsht")?
  let xsht = fp"{directory}/xsht"
  script(xsht, FAKE_XSHT)
  fp"{directory}/stdout".write(stdout)
  fp"{directory}/stderr".write(b"")
  fp"{directory}/status".write(b"0")
  if let text = trace { fp"{directory}/trace".write(text) }
  Ok(Fake(xsht:, directory:, scratch: scratch(ctx, f"{name}-scratch")?))
}

# The arguments the stand-in was given, one per line.
proc given_arguments(fake: Fake) [fs, error] -> Result[List[Str], Error] {
  Ok(fp"{fake.directory}/arguments".read_text()?.split("\n"))
}

# check_case of the case name with the stand-in.
proc traced(
  ctx: TestContext,
  fake: Fake,
  name: Str,
  lease_file: Path? = null,
  timeout_seconds: Int = 60,
) [fs, net, process, time, error] -> Result[traces.TraceCounts, Error] {
  trace.check_case(fake.xsht, fake.scratch, lease_file, name, source_root(ctx).resolve()?, timeout_seconds)
}

# The expected stdout of case name, whose fixtures live below a scratch directory.
proc oracle(ctx: TestContext, name: Str) [fs, error] -> Result[Bytes, Error] {
  Ok(
    cases.describe_case(name, fixtures: scratch(ctx, f"{name}-oracle")?, source_root: source_root(ctx).resolve()?)?.expected_stdout,
  )
}

# What check_case made of the stand-in, as one comparable line.
proc verdict(result: Result[traces.TraceCounts, Error]) -> Str {
  match result {
    Ok(counts) => f"ok {counts.subprocesses} {counts.syscalls}"
    Err(owned_case.WorkloadError.WorkloadFailure {message}) => f"failure: {message}"
    Err(owned_case.WorkloadError.ProcessCleanupUnresolved {message, child_status: _}) => f"unresolved: {message}"
    Err(other) => f"incomplete: {other.message}"
  }
}

test test_the_pipeline_diagnostic_requires_output_and_a_complete_trace { |ctx|
  let stdout = oracle(ctx, "core-pipeline-small")?
  let fake = fake_xsht(ctx, "pipeline", stdout, framed(pipeline_rows(2))?)?
  assert verdict(traced(ctx, fake, "core-pipeline-small")) == "ok 4 17"
  # The case ran under xsht trace with the script and its arguments.
  let words = given_arguments(fake)?
  assert words[0] == "trace" and words[1] == "--syscalls"
  assert words[2] == "--trace-format" and words[3] == "jsonl" and words[4] == "--trace-file"
  assert words[6].ends_with("/pipeline.xsh") and words[7] == "--", words.join(" ")
  # The work directory is gone afterwards.
  assert (fs.children(fake.scratch)? |> count()) == 0

  let broken = fake_xsht(ctx, "pipeline-broken", stdout, framed(pipeline_rows(2, lose_segment: true))?)?
  assert "helper attribution unavailable" in verdict(traced(ctx, broken, "core-pipeline-small"))
  assert ! verdict(traced(ctx, broken, "core-pipeline-small")).starts_with("failure")

  # Wrong stdout is a workload failure that names the stderr.
  let wrong = fake_xsht(ctx, "pipeline-wrong", b"probe 0\n", framed(pipeline_rows(2))?)?
  assert verdict(traced(ctx, wrong, "core-pipeline-small")).starts_with(
    "failure: core output or cleanup differs from the oracle",
  )
}

test test_the_pipeline_diagnostic_uses_the_selected_shape { |ctx|
  let stdout = oracle(ctx, "core-pipeline-medium")?
  let fake = fake_xsht(ctx, "medium", stdout, framed(pipeline_rows(8))?)?
  assert verdict(traced(ctx, fake, "core-pipeline-medium")) == "ok 16 17"
  assert given_arguments(fake)?[-2] == "8"
  let short = fake_xsht(ctx, "medium-short", stdout, framed(pipeline_rows(2))?)?
  let shorted = verdict(traced(ctx, short, "core-pipeline-medium"))
  assert shorted.starts_with("incomplete: "), shorted
  let broken = fake_xsht(ctx, "medium-broken", stdout, framed(pipeline_rows(8, lose_segment: true))?)?
  assert "helper attribution unavailable" in verdict(traced(ctx, broken, "core-pipeline-medium"))
}

test test_a_sort_trace_requires_exact_output_and_a_complete_summary { |ctx|
  let stdout = oracle(ctx, "core-sort-small")?
  let fake = fake_xsht(ctx, "sort", stdout, framed([])?)?
  assert verdict(traced(ctx, fake, "core-sort-small")) == "ok 0 17"

  let extra = fake_xsht(ctx, "sort-extra", stdout, framed(run_rows())?)?
  assert verdict(traced(ctx, extra, "core-sort-small")) == "failure: core helper count differs from the workload"

  let empty = fake_xsht(ctx, "sort-empty", stdout, "")?
  let found = verdict(traced(ctx, empty, "core-sort-small"))
  assert found.starts_with("incomplete: "), found
}

test test_a_trace_failure_keeps_the_childs_status_and_stderr { |ctx|
  let fake = fake_xsht(ctx, "failing", b"", null)?
  fp"{fake.directory}/stderr".write(b"trace unavailable")
  for status in [2, 1, 130] {
    fp"{fake.directory}/status".write(f"{status}")
    let found = verdict(traced(ctx, fake, "core-pipeline-small"))
    assert found.starts_with(f"failure: core trace failed: status={status} timeout=False stderr="), found
    assert "trace unavailable" in found, found
  }

  # A child that killed itself has no exit status.
  script(fake.xsht, "kill -TERM $$\n")
  let killed = verdict(traced(ctx, fake, "core-pipeline-small"))
  assert killed.starts_with("incomplete: ") or killed.starts_with("failure: core trace failed"), killed
}

test test_an_unfinished_timeout_is_incomplete_and_leaves_no_work { |ctx|
  let fake = fake_xsht(ctx, "slow", b"", null)?
  fp"{fake.directory}/sleep".write(b"5")
  let found = verdict(traced(ctx, fake, "core-pipeline-small", timeout_seconds: 1))
  assert found.starts_with("incomplete: "), found
  assert ! found.starts_with("failure"), found
  assert (fs.children(fake.scratch)? |> count()) == 0
}

test test_noise_on_stderr_or_in_the_working_directory_fails_the_oracle { |ctx|
  let stdout = oracle(ctx, "core-sort-small")?
  let fake = fake_xsht(ctx, "noisy", stdout, framed([])?)?
  fp"{fake.directory}/stderr".write(b"warning")
  let found = verdict(traced(ctx, fake, "core-sort-small"))
  assert found.starts_with("failure: core output or cleanup differs from the oracle: stderr=b'warning'"), found

  let clean = fake_xsht(ctx, "touching", stdout, framed([])?)?
  script(clean.xsht, "touch leftover\ncat \"$(dirname \"$0\")/stdout\"\n")
  let touched = verdict(traced(ctx, clean, "core-sort-small"))
  assert touched.starts_with("failure: core output or cleanup differs from the oracle"), touched
}

test test_the_request_is_validated_before_anything_runs { |ctx|
  let fake = fake_xsht(ctx, "request", b"", null)?
  assert verdict(traced(ctx, fake, "core-wc-huge")) == "incomplete: unknown core trace workload"
  let relative = trace.check_case(p"xsht", fake.scratch, null, "core-sort-small", source_root(ctx).resolve()?)
  assert verdict(relative) == "incomplete: pipeline XSHT product must be an absolute regular file"
  let missing = trace.check_case(
    fp"{fake.directory}/nowhere",
    fake.scratch,
    null,
    "core-sort-small",
    source_root(ctx).resolve()?,
  )
  assert verdict(missing) == "incomplete: pipeline XSHT product must be an absolute regular file"
  let unscratched = trace.check_case(
    fake.xsht,
    fp"{fake.directory}/nowhere",
    null,
    "core-sort-small",
    source_root(ctx).resolve()?,
  )
  assert verdict(unscratched) == "incomplete: pipeline scratch must be an existing absolute directory"
  assert (fs.children(fake.scratch)? |> count()) == 0
}

test test_the_native_lease_is_quarantined_while_the_traced_child_runs { |ctx|
  let checkout = scratch(ctx, "checkout")?
  fp"{checkout}/.git".mkdir()
  let lease = fp"{leases.ensure_lease_files(checkout)?}/native-suite.lock"
  let fake = fake_xsht(ctx, "quarantine", b"", null)?
  fp"{fake.directory}/lease".write(lease.display())
  fp"{fake.directory}/status".write(b"3")
  let found = verdict(traced(ctx, fake, "core-sort-small", lease_file: lease))
  # The child saw the quarantine its launch published; it is lifted again.
  assert "cleanup-unresolved: util-linux" in found, found
  assert lease.read_bytes()?.is_empty()
  assert leases.entry_kind(leases.marker_path(lease))? == null
}

# ---- the entries: dev/performance/cli/core_bench.xsh and core_trace.xsh ----

type Distribution = {max: Float, median: Float, min: Float}

type Timing = {cpu: Distribution, wall: Distribution}

type Report = {samples: Int, cycles: Bool, cases: Map[Timing]}

type Comparison = {
  commands: Map[List[Str]],
  executables: Map[Str],
  native_identity: Str,
  python_version: Str,
  summary: Map[Timing],
}

type Outcome = {status: Int, stdout: Str, stderr: Str}

# Runs the entry script (a path from the checkout) with arguments.
proc entry(xsh: Path, script_path: Str, arguments: List[Str]) [fs, process, env, error] -> Result[Outcome, Error] {
  let root = fs.cwd()?
  let launched = env ({XSH_MODULE_PATH: f"{root}/dev:{root}/core"}) {
    let entry_script = fp"{root}/{script_path}"
    run.capture --text $xsh $entry_script -- @arguments
  }?
  Ok(Outcome(status: launched.status.shell_code()?, stdout: launched.stdout, stderr: launched.stderr))
}

# A stand-in xsh for the wc cases: it prints the lines and path of its last argument.
proc counting_xsh(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let directory = scratch(ctx, name)?
  let xsh = fp"{directory}/xsh"
  script(xsh, "for last; do :; done\nn=$(wc -l < \"$last\" | tr -d ' ')\nprintf '%s %s\\n' \"$n\" \"$last\"\n")
  Ok(xsh)
}

test test_the_bench_entry_prints_help_and_refuses_bad_arguments { |ctx|
  let help = entry(ctx.xsh_bin, BENCH, ["--help"])?
  assert help.status == 0 and help.stderr == "", help.stderr
  assert help.stdout == core_bench.help_text(), help.stdout
  assert core_bench.INTERRUPT_HELP in help.stdout.replace("\n", with: " ")

  let missing = entry(ctx.xsh_bin, BENCH, [])?
  assert missing.status == 2 and missing.stdout == "", missing.stderr
  assert missing.stderr == core_bench.usage() + "core_bench.xsh: error: the following arguments are required: --xsh\n", missing.stderr

  let repeats = entry(ctx.xsh_bin, BENCH, ["--xsh", "x", "--repeats", "0"])?
  assert repeats.status == 2, repeats.stderr
  assert "--repeats" in repeats.stderr, repeats.stderr

  let unknown = entry(ctx.xsh_bin, BENCH, ["--xsh", "x", "--verbose"])?
  assert unknown.status == 2, unknown.stderr
  assert unknown.stderr.ends_with("core_bench.xsh: error: unrecognized arguments: --verbose\n"), unknown.stderr

  let bad_case = entry(ctx.xsh_bin, BENCH, ["--xsh", "x", "--case", "core-wc-huge"])?
  assert bad_case.status == 2 and "invalid choice: 'core-wc-huge'" in bad_case.stderr, bad_case.stderr
}

test test_the_bench_entry_reports_and_writes_json { |ctx|
  let xsh = counting_xsh(ctx, "entry-run")?
  let out = scratch(ctx, "entry-out")?
  let written = fp"{out}/result.json"
  let ran = entry(
    ctx.xsh_bin,
    BENCH,
    ["--xsh", xsh.display(), "--case", "core-wc-small", "--repeats", "2", "--json", written.display()],
  )?
  assert ran.status == 0, ran.stderr
  assert ran.stderr == "", ran.stderr
  let lines = ran.stdout.split("\n")
  assert lines[0] == "2 interleaved rounds; every run matched its oracle", ran.stdout
  assert lines[1].starts_with("core-wc-small: wall ") and "; CPU " in lines[1], ran.stdout
  let data = json.decode(written.read_text()?)?.require(Report)?
  assert data.samples == 2 and ! data.cycles
  assert data.cases.get("core-wc-small")?.wall.median > 0.0
}

test test_the_bench_entry_fails_with_exit_1_when_a_run_misses_its_oracle { |ctx|
  let directory = scratch(ctx, "entry-wrong")?
  let xsh = fp"{directory}/xsh"
  script(xsh, "printf 'nothing like it\\n'\n")
  let ran = entry(ctx.xsh_bin, BENCH, ["--xsh", xsh.display(), "--case", "core-wc-small", "--repeats", "1"])?
  assert ran.status == 1 and ran.stdout == "", ran.stderr
  assert ran.stderr.starts_with(
    "measurement failed: core-wc-small: observation differs from the oracle: stdout differs",
  ), ran.stderr

  let missing = entry(
    ctx.xsh_bin,
    BENCH,
    ["--xsh", fp"{directory}/absent".display(), "--case", "core-wc-small", "--repeats", "1"],
  )?
  assert missing.status == 1, missing.stderr
  assert "No such file or directory" in missing.stderr, missing.stderr
}

test test_the_bench_entry_compares_text_commands_when_python_is_present { |ctx|
  if let Ok(python) = process.which("python3") {
    let directory = scratch(ctx, "entry-compare")?
    let xsh = fp"{directory}/xsh"
    script(xsh, "shift 2\nexec sort \"$@\"\n")
    let written = fp"{directory}/compare.json"
    let ran = entry(
      ctx.xsh_bin,
      BENCH,
      [
        "--xsh",
        xsh.display(),
        "--comparators",
        "--case",
        "core-sort-small",
        "--repeats",
        "2",
        "--source-root",
        fs.cwd()?.display(),
        "--json",
        written.display(),
      ],
    )?
    assert ran.status == 0, ran.stderr
    let data = json.decode(written.read_text()?)?.require(Map[Comparison])?
    let compared = data.get("core-sort-small")?
    assert compared.native_identity != ""
    let argv = compared.commands.get("python")?
    let reference = fp"{fs.cwd()?}/dev/performance/core_reference.py"
    assert argv[0..4] == [python.display(), "-B", reference.display(), "sort"], "Python comparator argv differs"
    assert compared.executables.get("python")? == python.resolve()?.display()
    let version = run.text --timeout=5s $python -I -c "import sys; sys.stdout.write(sys.version)"
    assert version != ""
    assert compared.python_version == version, compared.python_version
    for key in ["xsh", "native", "python"] {
      assert compared.summary.get(key)?.wall.median > 0.0, key
    }
  } else {
    test.skip("requires the independent python3 comparator")
  }
}

# Keep failure output safe to print and bound reads even if a child was noisy.
proc bench_capture_head(path: Path) [fs] -> Str {
  let info = fs.stat(path, follow_symlinks: false) ?? { |failure| return f"unavailable: {failure.message}" }
  return f"unavailable: expected a regular file, got {info.kind}" when info.kind != "file"

  let length = if info.size > 1024 { 1024 } else { info.size }
  match bytes.read_at(path, 0, length, regular: true) {
    Ok(sample) => f"{sample.len()}/{info.size} bytes (base64): {sample.base64()}"
    Err(failure) => f"unavailable: {failure.message}"
  }
}

test test_a_terminating_signal_cancels_the_bench_run_and_removes_its_work { |ctx|
  let directory = scratch(ctx, "entry-signal")?
  let xsh = fp"{directory}/xsh"
  script(xsh, "exec sleep 30\n")
  let root = fs.cwd()?
  let codes: Map[Int] = {TERM: 143, INT: 130}
  for name in ["TERM", "INT"] {
    # A non-job-control shell ignores INT in asynchronous commands. Use an
    # actual foreground-style child so this tests cancellation, not SIG_IGN.
    let stdout = fp"{directory}/stdout"
    let stderr = fp"{directory}/stderr"
    let command = process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, fp"{root}/{BENCH}", "--", "--xsh", xsh, "--case", "core-wc-small", "--repeats", "1"],
      root,
      {XSH_MODULE_PATH: f"{root}/dev:{root}/core"},
      b"",
      stdout,
      stderr,
    )
    let handle = spawn command?
    defer {
      if let Ok(_) = process.kill(handle.pid, signal: "0") {
        handle.cancel(signal: "KILL", kill_after: 0ms)
      }
    }
    let work = fp"{root}/.work/tmp/core-bench-{handle.pid}"
    let started = time.now()
    while ! work.exists() {
      if time.now() - started > 5000 {
        test.fail(f"{name}: benchmark did not create its workspace")
      }
      time.sleep(10ms)
    }
    process.kill(handle.pid, signal: name)
    if let child = process.wait_timeout([handle], 6s)? {
      let status = child.status.shell_code()?
      assert status == codes.get(name)?, f"{name}: got {status}"
      assert ! work.exists()?, f"{name}: workspace was left behind; exited={child.status.exited()}; stdout={bench_capture_head(stdout)}; stderr={bench_capture_head(stderr)}"
    } else {
      test.fail(f"{name}: benchmark did not stop")
    }
    assert stderr.read_text()? == "measurement interrupted; temporary work was removed\n"
  }
}

test test_the_trace_entry_prints_help_and_refuses_bad_arguments { |ctx|
  let help = entry(ctx.xsh_bin, TRACE, ["--help"])?
  assert help.status == 0 and help.stdout == trace.HELP and help.stderr == "", help.stderr

  let missing = entry(ctx.xsh_bin, TRACE, [])?
  assert missing.status == 2 and missing.stdout == "", missing.stderr
  assert missing.stderr == trace.USAGE + "core_trace.xsh: error: the following arguments are required: --xsht, --scratch\n", missing.stderr

  let bad_case = entry(ctx.xsh_bin, TRACE, ["--xsht", "/x", "--scratch", "/y", "--case", "core-wc-huge"])?
  assert bad_case.status == 2 and "invalid choice: 'core-wc-huge'" in bad_case.stderr, bad_case.stderr

  let request = trace.parse_request(["--scratch=/tmp//s/", "--xsht", "/a/./b"])?
  assert request.xsht == p"/a/b" and request.scratch == p"/tmp/s" and request.case == "core-pipeline-small"
}

test test_the_trace_entry_reports_an_unsupported_host_as_incomplete { |ctx|
  if system.uname()?.sysname != "Linux" {
    let directory = scratch(ctx, "entry-host")?
    let ran = entry(ctx.xsh_bin, TRACE, ["--xsht", "/bin/sh", "--scratch", directory.display()])?
    assert ran.status == 2, ran.stderr
    assert ran.stdout == "core trace correctness incomplete: Linux process ownership is unavailable\n", ran.stdout
    assert (fs.children(directory)? |> count()) == 0
  }
}
