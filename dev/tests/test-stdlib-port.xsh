use performance.stdlib_parity as parity
use performance.stdlib_port as port
use performance.stdlib_run as stdrun

const FIXTURES: Map[Str] = {"fixtures/modules-200.txt": "a", "fixtures/meminfo.txt": "b", "fixtures/uptime.txt": "c"}

# The checkout that holds the tests: dev/tests/FILE is two levels below it.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

proc tool(file: Path, body: Str) [fs, error] {
  file.write(f"#!/bin/sh\n{body}\n", mode: 0o755)
}

# A round of one sample on each side, with the medians given.
pure single(reference: Float, candidate: Float) -> stdrun.Round {
  stdrun.Round(
    index: 0,
    warmup_order: [],
    sample_order: [],
    reference_samples_ms: [reference],
    candidate_samples_ms: [candidate],
    reference_resources: [],
    candidate_resources: [],
    reference_median_ms: reference,
    candidate_median_ms: candidate,
  )
}

test test_budget_floors_and_allowances { |_|
  # A reference under 20 ms takes the absolute floor, one above it the share.
  assert stdrun.budget_for(.EndToEnd, 94.0) == 9.4
  assert stdrun.budget_for(.EndToEnd, 115.0) == 11.5
  assert stdrun.budget_for(.Cold, 10.0) == 1.0
  assert stdrun.budget_for(.EndToEnd, 15.0) == 2.0
  assert stdrun.budget_for(.EndToEnd, 25.0) == 2.5
  assert stdrun.budget_for(.Cold, 40.0) == 2.0
}

test test_medians_of_odd_even_and_unsorted_samples { |_|
  assert stdrun.median([3.0, 1.0, 2.0])? == 2.0
  assert stdrun.median([4.0, 1.0, 3.0, 2.0])? == 2.5
  assert stdrun.median([7.5])? == 7.5
  assert stdrun.median([]) is Err(_)
}

test test_the_round_summary_reports_medians_spread_and_samples { |_|
  let rounds = [single(10.0, 12.0), single(12.0, 12.0), single(14.0, 14.0)]
  let summary = stdrun.summarize_rounds(.EndToEnd, rounds)?
  assert summary.reference_median_ms == 12.0
  assert summary.candidate_median_ms == 12.0
  assert summary.reference_round_mad_ms == 2.0
  assert summary.candidate_round_mad_ms == 0.0
  assert summary.reference_samples == [10.0, 12.0, 14.0]
  assert summary.verdict == "inconclusive"
  assert summary.passed == null
}

test test_a_single_round_has_no_spread { |_|
  let summary = stdrun.summarize_rounds(.Cold, [single(10.0, 11.0)])?
  assert summary.reference_round_mad_ms == null
  assert summary.spread_ms == null
  assert summary.delta_ms == 1.0
  assert summary.verdict == "inconclusive"
}

type Spread = {reference: List[Float], candidate: List[Float], verdict: Str}

test test_five_rounds_qualify_the_gate_by_their_spread { |_|
  let cases = [
    Spread(reference: [10.0, 8.0, 12.0, 6.0, 14.0], candidate: [13.0, 11.0, 15.0, 9.0, 17.0], verdict: "inconclusive"),
    Spread(reference: [9.0, 9.0, 10.0, 11.0, 11.0], candidate: [11.5, 11.5, 12.5, 13.5, 13.5], verdict: "inconclusive"),
    Spread(reference: [10.0, 10.0, 10.0, 10.0, 10.0], candidate: [13.0, 13.0, 13.0, 13.0, 13.0], verdict: "regression"),
    Spread(reference: [10.0, 10.0, 10.0, 10.0], candidate: [13.0, 13.0, 13.0, 13.0], verdict: "inconclusive"),
    Spread(reference: [10.0, 10.0, 10.0, 10.0, 10.0], candidate: [11.0, 11.0, 11.0, 11.0, 11.0], verdict: "pass"),
    Spread(reference: [10.0, 8.0, 12.0, 6.0, 14.0], candidate: [11.0, 9.0, 13.0, 7.0, 15.0], verdict: "inconclusive"),
    Spread(reference: [10.0, 10.0, 10.0, 10.0, 20.0], candidate: [10.0, 10.0, 10.0, 20.0, 20.0], verdict: "pass"),
  ]
  for item in cases {
    let rounds = [single(item.reference[index], item.candidate[index]) for index in range(item.reference.len())]
    let summary = stdrun.summarize_rounds(.EndToEnd, rounds)?
    assert summary.verdict == item.verdict
    let expected: Bool? = if item.verdict == "inconclusive" { null } else { item.verdict == "pass" }
    assert summary.passed == expected
  }
}

test test_a_status_other_than_the_expected_one_fails_timing { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-status")?
  let binary = fp"{room}/exit-seven"
  tool(binary, "echo seen >&2\nexit 7")
  let script = fp"{room}/cold_trivial.xsh"
  script.write("")
  let elapsed = stdrun.run_once(binary.display(), script, 7, room, room)?
  assert elapsed.wall_ms >= 0.0
  assert elapsed.resources.cpu_ns >= 0 and elapsed.resources.status_max_rss_bytes > 0
  match stdrun.run_once(binary.display(), script, 0, room, room) {
    Ok(_) => fail "the unexpected status was accepted"
    Err(failure) => {
      assert "exited 7, expected 0" in failure.message
      assert "seen" in failure.message
    }
  }
}

test test_a_measured_round_alternates_the_sides_and_keeps_every_sample { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-measure")?
  let binary = fp"{room}/ok"
  tool(binary, "exit 0")
  let here = fp"{room}/bench"
  here.mkdir()
  fp"{here}/cold_trivial.xsh".write("")
  let first = stdrun.measure(binary.display(), binary.display(), "cold_trivial", 3, 0, here, room)?
  assert first.warmup_order == ["reference", "candidate"]
  assert first.sample_order == [["reference", "candidate"], ["candidate", "reference"], ["reference", "candidate"]]
  assert first.reference_samples_ms.len() == 3 and first.candidate_samples_ms.len() == 3
  assert first.reference_resources.len() == 3 and first.candidate_resources.len() == 3
  assert [sample.cpu_ns >= 0 and sample.status_max_rss_bytes > 0 for sample in first.reference_resources] == [true, true, true]
  let second = stdrun.measure(binary.display(), binary.display(), "cold_trivial", 2, 1, here, room)?
  assert second.warmup_order == ["candidate", "reference"]
  assert second.sample_order == [["candidate", "reference"], ["reference", "candidate"]]
  assert second.index == 1
}

test test_the_unicode_workload_is_restored_when_its_bytes_change { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-unicode")?
  let file = fp"{room}/unicode.txt"
  let digest = port.ensure_unicode_fixture(file)?
  assert port.sha256_file(file)? == digest
  file.write("X")
  assert port.sha256_file(file)? != digest
  assert port.ensure_unicode_fixture(file)? == digest
  assert port.sha256_file(file)? == digest
  assert digest == "e79255e2291ef2494644e29bab78a32a0605e9cdfab8576b39d9d276a3d8e8c7"
}

test test_the_committed_fixtures_are_identified_by_digest { |ctx|
  let fixtures = port.ensure_fixtures(fp"{repository(ctx)?}/bench/stdlib-port/fixtures")?
  assert fixtures.get("fixtures/unicode.txt")? == "e79255e2291ef2494644e29bab78a32a0605e9cdfab8576b39d9d276a3d8e8c7"
  assert fixtures.keys().len() == 4
}

test test_the_workload_table_is_the_frozen_one { |ctx|
  let names = port.workload_names()
  assert names.len() == 31
  assert names[0] == "cold_trivial" and names[-1] == "native_hash_control"
  let linux = [item.name for item in port.workloads() if item.linux_only]
  assert linux == [
    "linux_uptime",
    "linux_meminfo",
    "linux_memory",
    "linux_os_release",
    "linux_modules_full",
    "linux_modules_partial",
  ]
  assert port.workload_named("json_lines_batch")?.samples == 10
  assert port.workload_named("cold_dynamic_ref")?.samples == 40
  for item in port.workloads() {
    assert fp"{repository(ctx)?}/bench/stdlib-port/{item.name}.xsh".exists()?
  }
}

type Pair = {root: Path, tree: parity.Tree, reference: Path, candidate: Path}

# A checkout of one workload and two fake binaries that print `reference_word`
# and `candidate_word` and exit 7.
proc pair(
  ctx: TestContext,
  name: Str,
  reference_word: Str,
  candidate_word: Str,
  extra = "",
) [fs, error] -> Result[Pair, Error] {
  let root = test.temp_dir(ctx, name:)?
  let tree = parity.tree_of(root)
  tree.here.mkdir()
  fp"{root}/core".mkdir()
  fp"{tree.here}/cold_trivial.xsh".write("")
  let reference = fp"{root}/reference"
  let candidate = fp"{root}/candidate"
  tool(reference, f"printf '{reference_word}\\n'\nprintf 'warn\\n' >&2\nexit 7")
  tool(candidate, f"printf '{candidate_word}\\n'\nprintf 'warn\\n' >&2\n{extra}\nexit 7")
  Ok(Pair(root:, tree:, reference:, candidate:))
}

test test_equal_runs_with_the_expected_status_pass { |ctx|
  let held = pair(ctx, "stdlib-parity-equal", "same", "same")?
  let result = parity.compare_workload(
    "cold_trivial",
    held.reference.display(),
    held.candidate.display(),
    7,
    null,
    held.tree,
  )?
  assert result.get("passed")? == true
  assert result.get("effect_scope")? == "benchmark directory and core tree"
  let reference = result.get("reference")?.require(Map[Any])?
  assert reference.get("status")? == 7
}

test test_a_different_output_fails_only_the_stdout_match { |ctx|
  let held = pair(ctx, "stdlib-parity-output", "same", "different")?
  let result = parity.compare_workload(
    "cold_trivial",
    held.reference.display(),
    held.candidate.display(),
    7,
    null,
    held.tree,
  )?
  assert result.get("passed")? == false
  let matches = result.get("matches")?.require(Map[Any])?
  assert matches.get("stdout")? == false
  assert matches.get("status")? == true
  assert matches.get("stderr")? == true
  assert matches.get("side_effects")? == true
}

test test_a_status_that_is_not_the_expected_one_fails_the_comparison { |ctx|
  let held = pair(ctx, "stdlib-parity-status", "same", "same")?
  let result = parity.compare_workload(
    "cold_trivial",
    held.reference.display(),
    held.candidate.display(),
    0,
    null,
    held.tree,
  )?
  let matches = result.get("matches")?.require(Map[Any])?
  assert matches.get("status")? == false
  assert result.get("passed")? == false
}

test test_a_file_written_into_the_benchmark_directory_is_an_effect { |ctx|
  let held = pair(ctx, "stdlib-parity-effect", "same", "same", "echo data > zz-effect")?
  let result = parity.compare_workload(
    "cold_trivial",
    held.reference.display(),
    held.candidate.display(),
    7,
    null,
    held.tree,
  )?
  let matches = result.get("matches")?.require(Map[Any])?
  assert matches.get("side_effects")? == false
  let candidate = result.get("candidate")?.require(Map[Any])?
  let effects = candidate.get("side_effects")?.require(Map[Any])?
  assert "bench/stdlib-port/zz-effect" in effects
  assert (effects.get("bench/stdlib-port/zz-effect")?.require(Map[Any])?).get("before")? == null
}

test test_snapshots_record_links_directories_and_files_without_following { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-snapshot")?
  fp"{room}/tree/sub".mkdir()
  fp"{room}/tree/file".write("data\n", mode: 0o640)
  fp"{room}/tree/link".symlink(to: p"sub")
  let snapshot = parity.snapshot_paths(room, [fp"{room}/tree", fp"{room}/missing"])?
  assert snapshot.keys().len() == 3
  let file = snapshot.get("tree/file")?.require(List[Any])?
  assert file[0] == "file" and file[1] == 416 and file[2] == hash.sha256(fp"{room}/tree/file")?.hex()
  assert snapshot.get("tree/link")?.require(List[Any])?[0] == "link"
  assert snapshot.get("tree/sub")?.require(List[Any])?[0] == "directory"
  fp"{room}/tree/new".write("x")
  let changes = parity.changed_paths(snapshot, parity.snapshot_paths(room, [fp"{room}/tree", fp"{room}/missing"])?)
  assert changes.keys() == ["tree/new"]
}

test test_self_timed_milliseconds_are_normalized_away { |_|
  let first = b"meminfo 1 ms bytes=5\n"
  let second = b"meminfo 2 ms bytes=5\n"
  assert first != second
  assert parity.normalize_milliseconds(first) == parity.normalize_milliseconds(second)
  assert parity.normalize_milliseconds(first) == b"meminfo <ms> bytes=5\n"
  # Only a whole number of milliseconds is replaced.
  assert parity.normalize_milliseconds(b"a1 ms 12 msg 7 ms") == b"a1 ms 12 msg <ms>"
  assert parity.normalize_milliseconds(b"100 ms 20 ms") == b"<ms> <ms>"
  assert parity.normalize_milliseconds(b"") == b""
}

# A fake `docker` in a directory of its own: `diff` lists `diff_lines` and
# every call is logged.
proc fake_docker(room: Path, body: Str) [fs, error] -> Result[Path, Error] {
  let bin = fp"{room}/bin"
  bin.mkdir()
  tool(fp"{bin}/docker", f"echo \"$*\" >> {room}/docker-log\n{body}")
  Ok(bin)
}

test test_a_linux_comparison_reports_the_container_layer_outside_the_mounts { |ctx|
  let held = pair(ctx, "stdlib-parity-linux", "same", "same")?
  let container = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
  let body = [
    "case \"$1\" in",
    f"  create) echo {container} ;;",
    "  start) echo guest-out ;;",
    "  inspect) echo 'exited 0' ;;",
    "  diff) printf 'D /tmp/removed\\nA /work/ignored\\nC /bench\\n' ;;",
    "esac",
  ].join("\n")
  let bin = fake_docker(held.root, body)?
  let linux = parity.Linux(
    "sha256:image",
    {"fixtures/modules-200.txt": "a", "fixtures/meminfo.txt": "b", "fixtures/uptime.txt": "c"},
  )
  let result = env ({PATH: f"{bin}:/usr/bin:/bin"}) {
    parity.compare_workload("cold_trivial", "/ref/xsh", "/cand/xsh", 0, linux, held.tree)?
  }?
  assert result.get("passed")? == true
  assert "container writable layer" in result.get("effect_scope")?.require(Str)?
  let effects = result.get("reference")?.require(Map[Any])?.get("side_effects")?.require(Map[Any])?
  assert effects.keys() == ["/tmp/removed"]
  assert effects.get("/tmp/removed")?.require(Map[Any])?.get("action")? == "D"
  let calls = fp"{held.root}/docker-log".read_text()?
  assert f"create --platform linux/arm64 --privileged -v {held.root}:/work:ro -v /ref/xsh:/bench/xsh:ro" in calls
  assert f"rm -f {container}" in calls
}

type Rows = {bin: Path, root: Path}

# A docker that prints the three fixture checksums and then `rows`.
proc linux_round_docker(ctx: TestContext, name: Str, rows: List[Str]) [fs, error] -> Result[Rows, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/dev".mkdir()
  fp"{root}/dev/images.lock".write("pinned-image\nlayout\n")
  let lines = [
    "echo 'a  /proc/modules'",
    "echo 'b  /proc/meminfo'",
    "echo 'c  /proc/uptime'",
    @[f"printf '%s\\n' '{row}'" for row in rows],
  ].join("\n")
  Ok(Rows(bin: fake_docker(root, lines)?, root:))
}

proc one_linux_round(held: Rows) [fs, process, env, error] -> Result[Map[stdrun.Round], Error] {
  let item = port.workload_named("linux_uptime")?
  env ({PATH: f"{held.bin}:/usr/bin:/bin", XSH_TEST_IMAGE: ""}) {
    stdrun.measure_linux_round("/ref/xsh", "/cand/xsh", [item], 1, FIXTURES, held.root)?
  }
}

test test_a_linux_round_is_read_from_the_container_rows_in_their_exact_order { |ctx|
  # Round 1 flips the sides: the candidate runs first in the warmup and in the
  # first sample, the reference first in the second.
  let rows = ["linux_uptime\twarmup\t0\tcandidate\t1000000\t1000\t65536", "linux_uptime\twarmup\t0\treference\t2000000\t2000\t65536"]
  var all = rows
  for index in range(30) {
    let flipped = (1 + index) % 2 != 0
    let first = if flipped { "candidate" } else { "reference" }
    let second = if flipped { "reference" } else { "candidate" }
    all += [f"linux_uptime\tsample\t{index}\t{first}\t3000000\t3000\t65536", f"linux_uptime\tsample\t{index}\t{second}\t5000000\t5000\t65536"]
  }

  let held = linux_round_docker(ctx, "stdlib-linux-round", all)?
  let round = one_linux_round(held)?["linux_uptime"]
  assert round.warmup_order == ["candidate", "reference"]
  assert round.sample_order.len() == 30
  assert round.sample_order[0] == ["candidate", "reference"]
  assert round.reference_samples_ms.len() == 30
  assert round.reference_resources.len() == 30 and round.candidate_resources.len() == 30
  assert round.reference_resources[0].cpu_ns == 5000
  assert round.candidate_resources[0].cpu_ns == 3000
  assert round.reference_resources[0].status_max_rss_bytes == 65536
  assert round.index == 1
  let calls = fp"{held.root}/docker-log".read_text()?
  assert f"run --rm --privileged --platform linux/arm64 -v {held.root}:/work:ro -v /ref/xsh:/bench/reference/xsh:ro" in calls
}

test test_a_reordered_or_short_linux_round_is_refused { |ctx|
  let held = linux_round_docker(ctx, "stdlib-linux-short", ["linux_uptime\twarmup\t0\tcandidate\t1000000\t1000\t65536"])?
  match try { one_linux_round(held)? } {
    Ok(_) => fail "the short round was accepted"
    Err(failure) => assert "incomplete or reordered" in failure.message
  }

  let broken = linux_round_docker(ctx, "stdlib-linux-bad", ["linux_uptime\twarmup\tzero\tcandidate\t1\t0\t65536"])?
  match try { one_linux_round(broken)? } {
    Ok(_) => fail "the bad row was accepted"
    Err(failure) => assert "invalid Linux benchmark" in failure.message
  }
}

# The checkout's own entry runs with the test's interpreter.
type Ran = {status: Int, stdout: Str, stderr: Str}

proc execute(ctx: TestContext, entry: Str, argv: List[Str]) [fs, process, env, error] -> Result[Ran, Error] {
  let program = fp"{repository(ctx)?}/dev/performance/{entry}"
  let done = run.capture --text --timeout=300s $ctx.xsh_bin $program -- @argv
  Ok(Ran(status: done.status.shell_code()?, stdout: done.stdout, stderr: done.stderr))
}

test test_the_run_command_refuses_what_argparse_refused { |ctx|
  let usage = stdrun.usage_text()
  let help = execute(ctx, "stdlib-port-run.xsh", ["-h"])?
  assert help.status == 0
  assert help.stdout.starts_with("usage: stdlib-port-run.xsh [-h] --reference REFERENCE --candidate CANDIDATE\n")
  assert "container; run the Linux-only workloads\n" in help.stdout
  let missing = execute(ctx, "stdlib-port-run.xsh", [])?
  assert missing.status == 2
  assert missing.stderr == f"{usage}stdlib-port-run.xsh: error: the following arguments are required: --reference, --candidate\n"
  let relative = execute(ctx, "stdlib-port-run.xsh", ["--reference", "xsh", "--candidate", "/xsh"])?
  assert relative.status == 2
  assert relative.stderr == f"{usage}stdlib-port-run.xsh: error: --reference and --candidate must be absolute paths\n"
  let rounds = execute(ctx, "stdlib-port-run.xsh", ["--reference", "/a", "--candidate", "/b", "--rounds", "0"])?
  assert rounds.stderr == f"{usage}stdlib-port-run.xsh: error: --rounds must be at least 1\n"
  let samples = execute(ctx, "stdlib-port-run.xsh", ["--reference", "/a", "--candidate", "/b", "--samples", "0"])?
  assert samples.stderr == f"{usage}stdlib-port-run.xsh: error: --samples must be positive\n"
  let linux = execute(
    ctx,
    "stdlib-port-run.xsh",
    ["--reference", "/a", "--candidate", "/b", "--workload", "linux_uptime"],
  )?
  assert linux.stderr == f"{usage}stdlib-port-run.xsh: error: selected workloads require --linux\n"
  let unknown = execute(ctx, "stdlib-port-run.xsh", ["--reference", "/a", "--candidate", "/b", "--workload", "nope"])?
  assert "argument --workload: invalid choice: 'nope' (choose from 'cold_trivial'" in unknown.stderr
}

test test_the_parity_command_refuses_what_argparse_refused { |ctx|
  let missing = execute(ctx, "stdlib-port-parity.xsh", ["--reference", "/a"])?
  assert missing.status == 2
  assert missing.stderr.ends_with("stdlib-port-parity.xsh: error: the following arguments are required: --candidate\n")
  let relative = execute(ctx, "stdlib-port-parity.xsh", ["--reference", "a", "--candidate", "/b"])?
  assert relative.status == 2
  assert relative.stderr.ends_with("stdlib-port-parity.xsh: error: binary paths must be absolute\n")
  let help = execute(ctx, "stdlib-port-parity.xsh", ["--help"])?
  assert help.status == 0
  assert "  --linux\n  --out OUT\n" in help.stdout
}

test test_the_run_command_times_parity_checked_workloads_and_writes_the_report { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-run-command")?
  let binary = fp"{room}/ok"
  tool(binary, "exit 0")
  let out = fp"{room}/result.json"
  let ran = execute(
    ctx,
    "stdlib-port-run.xsh",
    [
      "--reference",
      binary.display(),
      "--candidate",
      binary.display(),
      "--workload",
      "cold_trivial",
      "--rounds",
      "2",
      "--samples",
      "2",
      "--observe",
      "--out",
      out.display(),
    ],
  )?
  assert ran.status == 0, ran.stderr
  assert ran.stdout.starts_with("round=1 cold_trivial ")
  assert "no failures" in ran.stdout
  let report = json.decode(out.read_text()?)?.require(Map[Any])?
  assert report.get("rounds")? == 2
  assert report.get("failed")? == []
  assert report.get("parity_failed")? == []
  assert report.get("workload_order_by_round")? == [["cold_trivial"], ["cold_trivial"]]
  assert report.get("skipped")?.require(List[Any])?.len() == 0
  let entry = report.get("workloads")?.require(Map[Any])?.get("cold_trivial")?.require(Map[Any])?
  assert entry.get("kind")? == "cold"
  assert entry.get("samples_per_round")? == 2
  assert entry.get("verdict")? == "inconclusive"
  assert entry.get("passed")? == null
  let rounds = entry.get("round_data")?.require(List[Any])?
  assert rounds.len() == 2
  for round in rounds {
    let record = round.require(Map[Any])?
    for side in ["reference", "candidate"] {
      let wall = record.get(f"{side}_samples_ms")?.require(List[Any])?
      let resources = record.get(f"{side}_resources")?.require(List[Any])?
      assert resources.len() == wall.len() and resources.len() == 2
      for sample in resources {
        let usage = sample.require(Map[Any])?
        assert usage.get("cpu_ns")?.require(Int)? >= 0
        assert usage.get("status_max_rss_bytes")?.require(Int)? >= 0
      }
    }
  }
  assert report.get("reference_sha256")? == hash.sha256(binary)?.hex()
}

test test_the_run_command_fails_a_workload_whose_candidate_differs { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-run-differs")?
  let reference = fp"{room}/reference"
  let candidate = fp"{room}/candidate"
  tool(reference, "exit 0")
  tool(candidate, "echo different\nexit 0")
  let out = fp"{room}/result.json"
  let ran = execute(
    ctx,
    "stdlib-port-run.xsh",
    [
      "--reference",
      reference.display(),
      "--candidate",
      candidate.display(),
      "--workload",
      "cold_trivial",
      "--samples",
      "1",
      "--observe",
      "--out",
      out.display(),
    ],
  )?
  assert ran.status == 1
  assert "parity failures: cold_trivial" in ran.stdout
  let report = json.decode(out.read_text()?)?.require(Map[Any])?
  assert report.get("parity_failed")? == ["cold_trivial"]
  let entry = report.get("workloads")?.require(Map[Any])?.get("cold_trivial")?.require(Map[Any])?
  assert entry.get("passed")? == false
}

test test_a_failing_binary_ends_the_run_with_its_status_and_message { |ctx|
  let room = test.temp_dir(ctx, name: "stdlib-run-failure")?
  let binary = fp"{room}/fails"
  tool(binary, "echo broken >&2\nexit 3")
  let ran = execute(
    ctx,
    "stdlib-port-run.xsh",
    [
      "--reference",
      binary.display(),
      "--candidate",
      binary.display(),
      "--workload",
      "cold_trivial",
      "--samples",
      "1",
      "--out",
      fp"{room}/result.json".display(),
    ],
  )?
  assert ran.status == 1
  assert "stdlib-port-run.xsh: " in ran.stderr
  assert "exited 3, expected 0: broken" in ran.stderr
}
