use performance.consolidation_fixtures as fixtures
use performance.consolidation_harness as harness

const SECOND = 1000000000

# Runs `script` through an entry that holds the signal hooks and invokes `child`.
const WRAPPER = r"""
use performance.consolidation_harness as harness

on INT [io] { exit 130 }
on TERM [io] { exit 143 }

proc run_child() [fs, net, process, time, error] -> Result[Int, Error] {
  let row = harness.invoke(["/bin/sh", "-c", args[1]], fp"{args[0]}/work", fp"{args[0]}/capture", {}, 60000000000)?
  Ok(0)
}

exit run_child()?
"""

# The working and capture directories of one run.
type Arena = {base: Path, work: Path, capture: Path}

# The checkout that holds the tests: dev/tests/FILE is two levels below it.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

proc arena(ctx: TestContext, name: Str) [fs, error] -> Result[Arena, Error] {
  let base = test.temp_dir(ctx, name:)?
  let work = fp"{base}/work"
  work.mkdir()
  let capture = fp"{base}/capture"
  capture.mkdir()
  Ok(Arena(base:, work:, capture:))
}

# Runs `script` with `sh` in the arena for at most `timeout_ns`.
proc launch(
  room: Arena,
  script: Str,
  timeout_ns = 10 * SECOND,
) [fs, net, process, time, error] -> Result[Map[Any], Error] {
  harness.invoke(["/bin/sh", "-c", script], room.work, room.capture, {}, timeout_ns)
}

proc text_of(row: Map[Any], name: Str) [error] -> Result[Str, Error] {
  (row.get(name) ?? null).require()
}

proc output_of(row: Map[Any], name: Str) [error] -> Result[Bytes, Error] {
  text_of(row, name)?.base64_decode()
}

# The readings of the test clock are 100, 200, 300 and so on, counted in the file
# `fake-clock` of the current directory. The second reading also releases a
# child that waits on the FIFO `release` there.
proc fake_clock() [fs, time, error] -> Result[Int, Error] {
  let counter = p"fake-clock"
  let taken = if counter.exists() { counter.read_text()?.trim() as Int } else { 0 }
  counter.write(f"{taken + 1}")
  if taken + 1 == 2 and p"../release".exists() { p"../release".write("release") }
  Ok(100 * (taken + 1))
}

# Whether `failing` refuses with a message that contains `detail`.
proc refused(failing: Result[Any, Error], detail: Str) [error] -> Bool {
  match failing {
    Ok(_) => false
    Err(failure) => detail in failure.message
  }
}

# A generated fixture tree and a lock file that pins its manifest.
type Pinned = {root: Path, lock: Path}

proc pinned_fixtures(ctx: TestContext, name: Str) [fs, error] -> Result[Pinned, Error] {
  let base = test.temp_dir(ctx, name:)?
  let root = fp"{base}/fixtures"
  fixtures.generate(root, 2048)
  let lock = fp"{base}/versions.lock.json"
  lock.write(json.encode({fixtures_sha256: hash.sha256(fp"{root}/manifest.json")?.hex()})?)
  Ok(Pinned(root:, lock:))
}

test test_fixture_manifest_rejects_changed_bytes_and_symlink_targets { |ctx|
  let held = pinned_fixtures(ctx, "manifest")?
  assert fixtures.validate_fixtures(held.root, held.lock)? == hash.sha256(fp"{held.root}/manifest.json")?.hex()
  let link = fp"{held.root}/tree/link-dangling"
  link.remove()
  link.symlink(to: p"different")
  assert refused(fixtures.validate_fixtures(held.root, held.lock), "differ from manifest")
}

test test_a_rewritten_manifest_cannot_bless_different_inputs { |ctx|
  let held = pinned_fixtures(ctx, "rewritten")?
  fp"{held.root}/manifest.json".write("{}\n")
  assert refused(fixtures.validate_fixtures(held.root, held.lock), "differ from the pinned workload") == false
  assert refused(
    fixtures.validate_fixtures(held.root, fp"{repository(ctx)?}/bench/consolidation/versions.lock.json"),
    "pinned workload",
  )
}

test test_the_committed_pin_names_the_generated_manifest_on_linux { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    return test.skip("the pin records the symlink modes of Linux")
  }

  let base = test.temp_dir(ctx, name: "pin")?
  fixtures.generate(fp"{base}/fixtures", 2048)
  let lock = fp"{repository(ctx)?}/bench/consolidation/versions.lock.json"
  assert fixtures.validate_fixtures(fp"{base}/fixtures", lock) is Ok(_)
}

test test_equal_stdout_does_not_hide_failure_stderr_or_effects { |_|
  let base: Map[Any] = {status: 0, timed_out: false, stdout_base64: b"ok\n".base64(), stderr_base64: "", effects: {}}
  assert harness.equivalent(base, b"ok\n")?
  let changes: List[Map[Any]] = [
    {status: 1},
    {stderr_base64: "ZXJyb3I="},
    {effects: {file: {after: "new"}}},
    {timed_out: true},
  ]
  for change in changes {
    let changed: Map[Any] = {...base, ...change}
    assert ! harness.equivalent(changed, b"ok\n")?
  }
}

test test_group_cleanup_treats_eperm_as_gone_only_after_the_leader_is_reaped {
  # ESRCH says no process of the group is left, with or without the status.
  assert harness.group_cleanup_problem(3, "process does not exist", leader_reaped: true) == null
  assert harness.group_cleanup_problem(3, "process does not exist", leader_reaped: false) == null
  # Darwin can report EPERM for a group whose last member is exiting; once we
  # hold the leader's status, the group we created is gone.
  assert harness.group_cleanup_problem(1, "permission denied", leader_reaped: true) == null
  # Before the leader is reaped the group may still exist, so fail closed.
  assert harness.group_cleanup_problem(1, "permission denied", leader_reaped: false) == "permission denied"
  assert harness.group_cleanup_problem(22, "invalid argument", leader_reaped: true) == "invalid argument"
  assert harness.group_cleanup_problem(null, "process-kill failed", leader_reaped: true) == "process-kill failed"
}

test test_bun_selector_authenticates_the_requested_executable { |ctx|
  let base = test.temp_dir(ctx, name: "bun")?
  let executable = fp"{base}/bun"
  executable.write(b"test binary", 0o755)
  let digest = hash.sha256(b"test binary").hex()
  assert harness.selected_tools(executable, digest)?[-1] == "bun"
  assert harness.selected_tools(executable, digest, ["xsh", "bun", "python"])? == ["xsh", "bun", "python"]
  assert refused(harness.selected_tools(executable, digest, ["bun"]), "XSH and Bun")
  assert refused(harness.selected_tools(executable, digest, ["xsh", "bun", "bun"]), "repeated")
  assert "bun" not in harness.selected_tools(null, null)?
  assert refused(
    harness.selected_tools(executable, "0000000000000000000000000000000000000000000000000000000000000000"),
    "digest",
  )
  assert refused(harness.selected_tools(executable, null), "together")
  assert refused(harness.selected_tools(executable, "short"), "invalid")
  assert refused(harness.selected_tools(null, null, ["bun"]), "unavailable")
  let argv = harness.argv_for("bun", "spawn", base, base, p"/xsh", executable)
  assert argv[0] == executable.display()
  assert argv[-1] == base.display()
  assert argv[-2].ends_with("/bun/spawn.js")
}

test test_bun_measurement_requires_all_workload_parity { |_|
  assert refused(harness.validate_measure_workloads(p"/bun", true, ["startup"]), "all workloads")
  assert harness.validate_measure_workloads(p"/bun", true, []) is Ok(_)
  assert harness.validate_measure_workloads(p"/bun", true, ["startup", "spawn", "pipeline", "directory", "json"]) is Ok(_)
  assert harness.validate_measure_workloads(p"/bun", false, ["startup"]) is Ok(_)
  assert harness.validate_measure_workloads(null, true, ["startup"]) is Ok(_)
}

test test_rotation_includes_explicit_bun { |_|
  let tools = ["xsh", "dash", "bash", "nushell", "ysh", "elvish", "python", "bun"]
  let positions: List[Int] = collect {
    for index in range(16) {
      let order = harness.order_for(0, index, tools)
      let arranged = order |> sort
      assert arranged == (tools |> sort)
      yield @[position for position in range(order.len()) if order[position] == "bun"]
    }
  }

  let distinct = positions |> sort |> take(16)
  assert positions.len() == 16
  for position in range(8) {
    assert position in distinct
  }
}

test test_every_counterbalanced_sample_contains_every_tool_once { |_|
  let tools = ["a", "b", "c", "d", "e", "f", "g"]
  for round_index in range(3) {
    for sample_index in range(60) {
      let arranged = harness.order_for(round_index, sample_index, tools) |> sort
      assert arranged == tools
    }
  }

  var seen: Map[List[Int]] = {}
  for sample_index in range(14) {
    let order = harness.order_for(0, sample_index, tools)
    for position in range(order.len()) {
      let before = seen.get(order[position]) ?? []
      seen[order[position]] = [@before, position] when position not in before
    }
  }

  for tool in tools {
    assert seen[tool].len() == 7
  }
}

test test_the_order_matches_the_python_runner_on_a_fixed_table { |_|
  # Computed by bench/consolidation/run.py before it was deleted.
  let tools = ["xsh", "dash", "bash"]
  assert harness.order_for(0, 0, tools) == ["xsh", "dash", "bash"]
  assert harness.order_for(0, 1, tools) == ["bash", "dash", "xsh"]
  assert harness.order_for(1, 0, tools) == ["xsh", "bash", "dash"]
  assert harness.order_for(1, 1, tools) == ["dash", "bash", "xsh"]
  assert harness.order_for(2, 3, tools) == ["bash", "dash", "xsh"]
  assert harness.order_for(3, 5, tools) == ["bash", "xsh", "dash"]
}

test test_round_medians_use_each_round_instead_of_the_pooled_samples { |_|
  let rounds = [[1, 3, 5], [10, 20, 30], [100, 200, 300]]
  let samples: List[harness.Timing] = collect {
    for round_index in range(3) {
      for value in rounds[round_index] {
        yield harness.Timing(tool: "dash", workload: "pipeline", round: round_index, wall_ns: value)
      }
    }
  }

  let summary = harness.summarize_samples(samples, "dash", "pipeline")?
  assert summary["median_ns"] == 20
  assert summary["round_medians_ns"] == [3, 20, 200]
  assert summary["samples"] == 9
  assert summary["mad_ns"] == 17
  let single = harness.summarize_samples(samples[..3], "dash", "pipeline")?
  assert single["round_medians_ns"] == [3]
  let even = harness.summarize_samples(samples[..2], "dash", "pipeline")?
  assert even["median_ns"] == 2.0
  assert even["mad_ns"] == 1.0
}

test test_container_resource_limits_must_match_the_recorded_cpuset_and_memory { |_|
  let limit = harness.MEMORY_LIMIT_BYTES
  let resources = harness.validate_container_resources(3, limit, [3], limit, 0)?
  assert resources["affinity_cpus"] == [3]
  assert resources["memory_limit_bytes"] == limit
  assert resources["cpuset_cpus"] == "3"
  assert refused(
    harness.validate_container_resources(3, limit, [2, 3], limit, 0),
    "CPU affinity differs from its cpuset: [2, 3]",
  )
  assert refused(harness.validate_container_resources(3, limit, [3], limit * 2, 0), "memory limit")
  assert refused(
    harness.validate_container_resources(3, limit, [3], null, 0),
    "memory limit differs from the pinned 4294967296-byte limit: None",
  )
  assert refused(harness.validate_container_resources(3, limit, [3], limit, 1), "swap limit")
}

test test_a_timeout_kills_children_before_they_can_write { |ctx|
  let room = arena(ctx, "timeout")?
  let row = launch(room, "(sleep 0.4; echo child > leaked) & sleep 5", 50000000)?
  assert row["timed_out"] == true
  time.sleep(900ms)
  assert ! fp"{room.work}/leaked".exists()?
  assert row["effects"].require(Map[Any])?.is_empty()
}

test test_the_first_useful_line_precedes_completion_and_both_pipes_drain { |ctx|
  let room = arena(ctx, "useful")?
  let release = fp"{room.base}/release"
  fs.mkfifo(release, 0o600)
  let script = f"printf re; head -c 200000 /dev/zero | tr '\\0' x >&2; printf 'ady\\n'; cat {release} >/dev/null; echo done"
  let row = cd (room.work) {
    harness.invoke(
      ["/bin/sh", "-c", script],
      room.work,
      room.capture,
      {},
      20 * SECOND,
      measured: true,
      useful_prefix: b"ready\n",
      clock: fake_clock,
    )?
  }?
  assert row["useful_stdout_observed"] == true
  assert row["first_useful_stdout_ns"] == 100
  assert row["wall_ns"] == 200
  assert output_of(row, "stdout_base64")? == b"ready\ndone\n"
  assert row["stderr_bytes"] == 200000
  assert output_of(row, "stderr_base64")?.len() == 200000
  assert row["timed_out"] == false
  assert row["status"] == 0
}

type Quiet = {script: Str, status: Int}

test test_no_output_early_failure_and_wrong_output_have_no_useful_line { |ctx|
  let cases = [Quiet("true", 0), Quiet("printf failure >&2; exit 7", 7), Quiet("echo wrong", 0)]
  for case in cases {
    let room = arena(ctx, f"wrong-{case.status}-{case.script.byte_len()}")?
    let row = cd (room.work) {
      harness.invoke(
        ["/bin/sh", "-c", case.script],
        room.work,
        room.capture,
        {},
        20 * SECOND,
        measured: true,
        useful_prefix: b"ready\n",
        clock: fake_clock,
      )?
    }?
    assert row["status"] == case.status
    assert row["first_useful_stdout_ns"] == null
    assert row["useful_stdout_observed"] == false
    assert row["wall_ns"] == 100
    assert ! harness.equivalent(row, b"ready\n")?
  }
}

test test_parity_observes_the_useful_line_without_emitting_timestamps { |ctx|
  let room = arena(ctx, "parity")?
  let row = harness.invoke(
    ["/bin/sh", "-c", "echo ready"],
    room.work,
    room.capture,
    {},
    10 * SECOND,
    useful_prefix: b"ready\n",
  )?
  assert harness.equivalent(row, b"ready\n")?
  assert row["useful_stdout_observed"] == true
  assert row["first_useful_stdout_ns"] == null
  assert row["wall_ns"] == null
  assert row["useful_stdout_prefix_bytes"] == 6
}

test test_an_empty_useful_prefix_is_refused { |ctx|
  let room = arena(ctx, "prefix")?
  assert refused(harness.invoke(["/bin/true"], room.work, room.capture, {}, SECOND, useful_prefix: b""), "nonempty")
}

test test_the_environment_of_a_child_is_the_given_one_over_the_runners { |ctx|
  let room = arena(ctx, "environment")?
  let row = harness.invoke(
    ["/bin/sh", "-c", "printf %s \"$HARNESS_A-$HARNESS_B\""],
    room.work,
    room.capture,
    {HARNESS_A: "one", HARNESS_B: "two"},
    10 * SECOND,
  )?
  assert output_of(row, "stdout_base64")? == b"one-two"
}

test test_a_memory_report_is_read_once_the_group_is_gone_and_removed { |ctx|
  let room = arena(ctx, "report")?
  let report = fp"{room.work}/rss-kib"
  let row = harness.invoke(
    ["/bin/sh", "-c", "echo 1234 > rss-kib"],
    room.work,
    room.capture,
    {},
    10 * SECOND,
    rss_report: report,
  )?
  assert row["max_rss_bytes"] == 1234KiB
  assert row["resource_scope"] == "time_wait4_child_peak"
  assert ! report.exists()?
  assert row["effects"].require(Map[Any])?.is_empty()
}

test test_a_missing_memory_report_is_unresolved_cleanup_and_a_failed_launch_removes_the_report { |ctx|
  let room = arena(ctx, "missing-report")?
  let report = fp"{room.work}/rss-kib"
  if let Err(harness.HarnessError.CleanupUnresolved {message, child_status}) = harness.invoke(
    ["/bin/sh", "-c", "exit 3"],
    room.work,
    room.capture,
    {},
    10 * SECOND,
    rss_report: report,
  ) {
    assert child_status == 3
    assert "cleanup unresolved" in message
  } else {
    assert false, "a missing report must fail the run"
  }

  report.write("77\n")
  let failed = harness.invoke(
    [f"{room.base}/no-such-program"],
    room.work,
    room.capture,
    {},
    10 * SECOND,
    rss_report: report,
  )
  assert refused(failed, "executable not found")
  assert ! report.exists()?
}

test test_an_exited_parent_with_a_descendant_holding_the_pipes_hits_the_deadline { |ctx|
  let room = arena(ctx, "descendant")?
  test.expect(ctx, r"""
use performance.consolidation_harness as harness

let row = harness.invoke(["/bin/sh", "-c", "sleep 30 & echo ready"], Path(args[0]), Path(args[1]), {}, 100000000)?
assert row["timed_out"] == true
assert row["status"] == 0
assert row["stdout_base64"].require(Str)?.base64_decode()? == b"ready\n"
assert ! harness.equivalent(row, b"ready\n")?
""", status: 0, args: [room.work, room.capture], env: {XSH_MODULE_PATH: fp"{repository(ctx)?}/dev"})?
}

test test_resource_fields_are_null_for_unmeasured_runs { |ctx|
  let room = arena(ctx, "resources")?
  let row = launch(room, "echo ready")?
  assert row["cpu_ns"] == null
  assert row["status_max_rss_bytes"] == null
  assert row["max_rss_bytes"] == null
  assert row["resource_scope"] == null
}

test test_child_cpu_excludes_sleep_and_keeps_waited_usage { |ctx|
  let room = arena(ctx, "child-cpu")?
  let script = fp"{room.work}/busy.xsh"
  script.write("let deadline = time.monotonic()? + 200 * 1000 * 1000\nvar i = 0\nwhile time.monotonic()? < deadline { i += 1 }\nassert i > 0\n")
  let idle = harness.invoke(
    ["/bin/sh", "-c", "sleep 0.2"], room.work, room.capture, {}, 10 * SECOND, measured: true,
  )?
  let busy = harness.invoke(
    [ctx.xsh_bin.display(), script.display()], room.work, room.capture, {}, 10 * SECOND, measured: true,
  )?
  assert idle["status"] == 0 and busy["status"] == 0
  assert idle["wall_ns"].require(Int)? >= 150 * 1000 * 1000
  assert busy["cpu_ns"].require(Int)? >= idle["cpu_ns"].require(Int)? + 20 * 1000 * 1000
  assert busy["status_max_rss_bytes"].require(Int)? > 0
  assert busy["max_rss_bytes"] == null and busy["resource_scope"] == null
}

test test_consolidation_exec_replaces_image_environment_and_process { |ctx|
  let room = arena(ctx, "clean-exec")?
  let entry = fp"{repository(ctx)?}/dev/performance/consolidation-exec.xsh"
  let output = fp"{room.base}/stdout"
  let environment = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, entry, "--", p"/usr/bin/env"],
    env: {IMAGE_ONLY: "discard", LANG: "discard"},
    stdout: output,
  )
  let launched = spawn environment
  let handle = launched?
  let finished = wait handle
  assert finished?.shell_code()? == 0
  let lines = output.read_text()?.trim().split("\n") |> sort
  assert lines == [
    "LANG=C",
    "LC_ALL=C",
    "NO_COLOR=1",
    "PATH=/opt/comparators/bin:/usr/local/bin:/usr/bin:/bin",
    "PYTHONDONTWRITEBYTECODE=1",
    "TZ=UTC",
  ]

  let probe = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, entry, "--", p"/bin/sh", "-c", "printf '%s' \"$$\"; exit 23"],
    stdout: output,
  )
  let probing = spawn probe
  let child = probing?
  let status = wait child
  assert status?.shell_code()? == 23
  assert output.read_text()? == f"{child.pid}"
}

proc signal_fixture_process_missing(pid: Int) [process, error] -> Bool {
  let probe = process.kill(pid, "0")
  return false when probe is Ok(_)
  test.error_kind(probe, "process-missing")
  true
}

test test_a_termination_signal_cleans_the_group_of_the_running_child { |ctx|
  let room = arena(ctx, "signal")?
  let wrapper = fp"{room.base}/wrapper.xsh"
  wrapper.write(WRAPPER)
  let pids = fp"{room.base}/pids"
  let child = f"echo $$ > {pids}; sleep 60 & echo $! >> {pids}; wait"
  let module = f"{repository(ctx)?}/dev"
  let out_path = fp"{room.base}/stdout"
  let err_path = fp"{room.base}/stderr"
  let command = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, wrapper, "--", room.base, child],
    env: {XSH_MODULE_PATH: module},
    stdout: out_path,
    stderr: err_path,
  )
  let started = spawn command
  let handle = started?
  # Existence only proves the shell opened the file for its first PID.
  # The second newline means the sleeper's PID has also been published.
  wait until pids.exists() and pids.read_text()?.split("\n").len() == 3 within 10s every 20ms
  let lines = pids.read_text()?.split("\n")
  let leader = lines[0] as Int
  let sleeper = lines[1] as Int
  assert leader > 1 and sleeper > 1 and leader != sleeper
  assert process.group_id(leader)? == leader and process.group_id(sleeper)? == leader
  assert process.kill(handle.pid, "TERM") is Ok(_), "the wrapper must accept the test TERM"

  guard let finished = process.wait_timeout([handle], 5s)? else {
    test.fail("the wrapper did not exit after TERM")
    return
  }
  assert finished.status.shell_code()? == 143
  assert out_path.read_text()? == "" and err_path.read_text()? == ""
  wait until signal_fixture_process_missing(leader) and signal_fixture_process_missing(sleeper) within 5s every 20ms
}

test test_an_escaped_descendant_holding_the_pipes_rejects_unresolved_cleanup { |ctx|
  if process.which("setsid") is Err(_) {
    return test.skip("this host has no setsid to escape the process group")
  }

  let room = arena(ctx, "escaped")?
  let pids = fp"{room.base}/escaped.pid"
  let script = f"setsid sh -c 'echo $$ > {pids}; exec sleep 30' & sleep 0.2; exit 1"
  let outcome = test.expect(ctx, r"""
use performance.consolidation_harness as harness

if let Err(harness.HarnessError.CleanupUnresolved {message, child_status}) = harness.invoke(["/bin/sh", "-c", args[2]], Path(args[0]), Path(args[1]), {}, 500000000) {
  assert child_status == 1
  assert "cleanup unresolved" in message
} else {
  assert false, "an escaped holder of the pipes must fail the cleanup"
}
""", status: 0, args: [room.work, room.capture, script], env: {XSH_MODULE_PATH: fp"{repository(ctx)?}/dev"})
  if pids.exists() {
    let pid = pids.read_text()?.trim() as Int
    let _ = try { process.kill(pid, "KILL") }
  }
  let _ = outcome?
}

test test_a_command_line_reads_as_the_python_runner_read_it { |_|
  let request = harness.parse_request(
    [
      "--source-commit",
      "abc",
      "--tool",
      "xsh",
      "--tool=dash",
      "--workload",
      "json",
      "--rounds",
      "5",
      "--measure",
      "--timeout",
      "2.5",
    ],
  )?
  assert request.tools == ["xsh", "dash"]
  assert request.workloads == ["json"]
  assert request.rounds == 5 and request.measure and request.timeout == 2.5
  assert request.samples == null and request.source_dirty == "unknown"
  assert refused(harness.parse_request([]), "the following arguments are required: --source-commit")
  assert refused(
    harness.parse_request(["--source-commit", "abc", "--rounds", "0"]),
    "rounds and samples must be positive",
  )
  assert refused(
    harness.parse_request(["--source-commit", "abc", "--samples", "0"]),
    "rounds and samples must be positive",
  )
  assert refused(harness.parse_request(["--source-commit", "abc", "--tool", "perl"]), "invalid choice: 'perl'")
  assert refused(harness.parse_request(["--source-commit", "abc", "--timeout", "slow"]), "invalid float value: 'slow'")
  assert refused(harness.parse_request(["--source-commit", "abc", "--bogus"]), "unrecognized arguments: --bogus")
  if let Err(harness.CommandLine.Help {message}) = harness.parse_request(["-h"]) {
    assert message == harness.HELP and message.starts_with(harness.USAGE)
  } else {
    assert false, "-h must give the help text"
  }
}

test test_the_command_prints_usage_errors_and_help_and_refuses_unsupported_requests { |ctx|
  let entry = fp"{repository(ctx)?}/dev/performance/consolidation-run.xsh"
  let module = f"XSH_MODULE_PATH={repository(ctx)?}/dev"
  let none = run.capture --text --timeout=60s env $module $ctx.xsh_bin $entry
  assert none.status.shell_code()? == 2
  assert none.stderr == harness.USAGE + "consolidation-run.xsh: error: the following arguments are required: --source-commit\n"
  let help = run.capture --text --timeout=60s env $module $ctx.xsh_bin $entry -- -h
  assert help.status.shell_code()? == 0 and help.stdout == harness.HELP and help.stderr == ""
  let bare = run.capture --text --timeout=60s env $module $ctx.xsh_bin $entry -- --source-commit abc
  assert bare.status.shell_code()? == 1
  assert "supply --image, --xsh, --fixtures, --output, and --scratch" in bare.stderr
  let outside = run.capture --text --timeout=60s env $module $ctx.xsh_bin $entry -- --inside --source-commit abc
  assert outside.status.shell_code()? == 1
  assert "explicitly identified test image overlay" in outside.stderr
}
