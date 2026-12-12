# Native tests of the comparative glue harness (`bench/consolidation`), ported
# from `test_harness.py`: evidence rejection, comparator selection, sample
# order and summaries, container limits, process-tree timeouts and cleanup,
# and overlay preparation against a fake `docker` on `PATH`.
#
# Python's cancellation tests patched `Popen`, `os.killpg`, `os.wait4` or
# `signal.signal` to inject a signal or failure at one instant. XSH has no
# such seam; the tests below that replace them name the invariant they keep.

use bench.consolidation.fixtures as fixture_data
use bench.consolidation.prepare as preparation
use bench.consolidation.runner

const PINNED_MANIFEST = "575c949c539ec7dc8a968b783555214197329d44b30a781719f105553d02f502"

# An entry script with the termination hook that `run.xsh` installs, which
# runs `invoke` until it is terminated.
const TERMINATED_WRAPPER = r"""
use runner

on TERM [process] { exit 143 }

proc main(...argv: List[Str]) [fs, process, env, time, net, io, error] {
  let child = ["/bin/sh", "-c", "echo $$ > \"$0\"; echo ready; exec sleep 60", argv[1]]
  let _ = runner.invoke(child, fp"{argv[0]}", {}, 30.0, useful_prefix: bytes.from_text("ready\n"))?
}
"""

# A fake `docker` that logs each call's arguments and answers from numbered
# response files beside it.
const FAKE_DOCKER = r"""#!/bin/sh
here=$(dirname "$0")
count=$(cat "$here/count" 2>/dev/null || echo 0)
count=$((count + 1))
echo "$count" > "$here/count"
printf '%s\n' "$*" >> "$here/calls"
if [ -f "$here/out.$count" ]; then cat "$here/out.$count"; fi
if [ -f "$here/status.$count" ]; then exit "$(cat "$here/status.$count")"; fi
exit 0
"""

# A fake `xsh` that logs the `fetch.xsh` call.
const FAKE_XSH = r"""#!/bin/sh
printf '%s\n' "$*" >> "$(dirname "$0")/fetch-calls"
"""

const OVERLAY_DOCKERFILE = r"""ARG BASE_REFERENCE
FROM ${BASE_REFERENCE}
"""

proc suite_dir(ctx: TestContext) [error] -> Path {
  fp"{ctx.core_dir.parent()}/bench/consolidation"
}

# The message of a failed result; a test failure when it succeeded.
proc failure_text(outcome) [error] -> Str {
  match outcome {
    Ok(_) => {
      test.fail("expected a failure")
      ""
    }
    Err(problem) => problem.message
  }
}

# A command line run by `/bin/sh -c`.
pure shell(script: Str) -> List[Str] {
  ["/bin/sh", "-c", script, "sh"]
}

pure text_bytes(text: Str) -> Bytes {
  bytes.from_text(text)
}

pure repeated(text: Str, count: Int) -> Str {
  [text for _ in range(count)].join("")
}

# The pid written to `file`, if the file exists.
proc written_pid(file: Path) [fs, error] -> Result[Int?, Error] {
  return Ok(null) unless file.exists()
  Ok(file.read_text()?.trim() as Int)
}

# Whether `pid` is gone or a zombie, waiting up to a second for its kill to land.
# A descendant orphaned by the leader is reparented to the nearest subreaper,
# so a killed one can stay a zombie.
proc stopped(pid: Int) [fs, time, error] -> Bool {
  for _ in range(50) {
    if let Ok(text) = fp"/proc/{pid}/stat".read_text() {
      return true when ") Z " in text
    } else {
      return true
    }

    time.sleep(20 * 1ms)
  }

  false
}

proc kill_written(file: Path) [fs, process, error] {
  if let Ok(found) = written_pid(file) {
    if let pid = found { let _ = process.kill(pid, signal: "KILL") }
  }
}

test test_fixture_manifest_rejects_changed_bytes_and_symlink_targets { |ctx|
  let root = fp"{test.temp_dir(ctx, name: "changed")?}/fixtures"
  fixture_data.generate(root)
  assert fixture_data.digest(fp"{root}/manifest.json")? == PINNED_MANIFEST
  assert runner.validate_fixtures(root, suite_dir(ctx))? == PINNED_MANIFEST
  let link = fp"{root}/tree/link-dangling"
  link.remove()
  link.symlink(to: p"different")
  assert "differ from manifest" in failure_text(runner.validate_fixtures(root, suite_dir(ctx)))
}

test test_a_rewritten_manifest_cannot_bless_different_inputs { |ctx|
  let root = fp"{test.temp_dir(ctx, name: "rewritten")?}/fixtures"
  fixture_data.generate(root)
  fp"{root}/manifest.json".write("{}\n")
  assert "pinned workload" in failure_text(runner.validate_fixtures(root, suite_dir(ctx)))
}

test test_fixture_generation_refuses_unfrozen_shapes_and_existing_roots { |ctx|
  # No Python counterpart: the generator's own refusals, which `fixtures.py`
  # raised as `ValueError` and `FileExistsError`.
  let base = test.temp_dir(ctx, name: "shapes")?
  let root = fp"{base}/odd"
  assert "frozen shapes" in failure_text(fixture_data.generate(root, package_rows: 1000))
  assert ! root.exists()?
  assert "File exists" in failure_text(fixture_data.generate(base))
  assert fixture_data.PACKAGE_ROW_SHAPES == [2048, 4096, 8192]
  assert fixture_data.DEMANDING_PACKAGE_ROW_SHAPES == [16384, 32768, 65536]
}

pure observation_with(status: Int?, stderr: Str, effects: Map[runner.Change], timed_out: Bool) -> runner.Observation {
  {
    wall_ns: null,
    first_useful_stdout_ns: null,
    useful_stdout_observed: false,
    useful_stdout_prefix_bytes: null,
    cpu_ns: null,
    max_rss_bytes: null,
    resource_scope: null,
    status: status,
    timed_out: timed_out,
    stdout_base64: text_bytes("ok\n").base64(),
    stderr_base64: stderr,
    stdout_bytes: 3,
    stderr_bytes: 0,
    effects: effects,
  }
}

test test_equal_stdout_does_not_hide_failure_stderr_or_effects {
  let none: Map[runner.Change] = {}
  let added = runner.changes({}, {file: ["file", 420, "0"]})?
  let expected = text_bytes("ok\n")
  assert runner.equivalent(observation_with(0, "", none, false), expected)?
  assert ! runner.equivalent(observation_with(1, "", none, false), expected)?
  assert ! runner.equivalent(observation_with(0, "ZXJyb3I=", none, false), expected)?
  assert ! runner.equivalent(observation_with(0, "", added, false), expected)?
  assert ! runner.equivalent(observation_with(0, "", none, true), expected)?
  assert ! runner.equivalent(observation_with(null, "", none, false), expected)?
}

test test_bun_selector_authenticates_the_requested_executable { |ctx|
  let root = test.temp_dir(ctx, name: "bun")?
  let executable = fp"{root}/bun"
  executable.write("test binary", mode: 0o755)
  let expected = fixture_data.digest(executable)?
  let all = runner.selected_tools(executable, expected)?
  assert all == [@runner.TOOLS, "bun"]
  assert runner.selected_tools(executable, expected, requested: ["xsh", "bun", "python"])? == ["xsh", "bun", "python"]
  assert "XSH and Bun" in failure_text(runner.selected_tools(executable, expected, requested: ["bun"]))
  assert "repeated" in failure_text(runner.selected_tools(executable, expected, requested: ["xsh", "bun", "bun"]))
  assert "unavailable" in failure_text(runner.selected_tools(null, null, requested: ["xsh", "bun"]))
  assert runner.selected_tools(null, null)? == runner.TOOLS
  assert "digest differs" in failure_text(runner.selected_tools(executable, repeated("0", 64)))
  assert "together" in failure_text(runner.selected_tools(executable, null))
  executable.chmod(0o644)
  assert "invalid" in failure_text(runner.selected_tools(executable, expected))
  let argv = runner.argv_for("bun", "spawn", root, p"/xsh", executable, suite_dir(ctx))?
  assert argv == [executable.display(), fp"{suite_dir(ctx)}/bun/spawn.js".display(), root.display()]
}

test test_bun_directory_sorts_utf8_names_across_planes { |ctx|
  # Python read the Bun binary from `BUN_CODEC_TEST_BINARY` and failed
  # without it; this test passes vacuously when the variable is unset.
  let binary = env.get_or("BUN_CODEC_TEST_BINARY", "")?
  return when binary == ""
  let root = test.temp_dir(ctx, name: "bun-directory")?
  let tree = fp"{root}/tree"
  tree.mkdir()
  for name in ["𐀀", "", "a"] { fp"{tree}/{name}".write("") }
  let script = fp"{suite_dir(ctx)}/bun/directory.js"
  let done = run.capture --text $binary $script $root
  assert done.status.exited_with(0), done.stderr
  assert done.stdout == "a\tfile\n\tfile\n𐀀\tfile\n"
  assert done.stderr == ""
}

test test_argv_matches_the_python_runner {
  # No Python counterpart: the command lines that `run.py` built.
  let here = p"/suite"
  let fixtures = p"/fixtures"
  let xsh = p"/bench/xsh"
  assert runner.argv_for("xsh", "startup", fixtures, xsh, null, here)? == ["/bench/xsh", "/suite/xsh/startup.xsh"]
  assert runner.argv_for("xsh", "json", fixtures, xsh, null, here)? == [
    "/bench/xsh",
    "/suite/xsh/json.xsh",
    "--",
    "/fixtures",
  ]
  assert runner.argv_for("bash", "json", fixtures, xsh, null, here)? == [
    "/bin/bash",
    "--noprofile",
    "--norc",
    "/suite/posix/json.sh",
    "/fixtures",
    "/suite/python/json.py",
  ]
  assert runner.argv_for("python", "spawn", fixtures, xsh, null, here)? == [
    "/usr/bin/python3",
    "-I",
    "/suite/python/spawn.py",
    "/fixtures",
  ]
}

test test_bun_measurement_requires_all_workload_parity {
  assert runner.validate_measure_workloads(p"/bun", true, ["startup"]) is Err(_)
  assert runner.validate_measure_workloads(p"/bun", true, null) is Ok(_)
  assert runner.validate_measure_workloads(p"/bun", true, runner.WORKLOADS) is Ok(_)
  assert runner.validate_measure_workloads(p"/bun", false, ["startup"]) is Ok(_)
  assert runner.validate_measure_workloads(null, true, ["startup"]) is Ok(_)
}

# The positions that `tool` takes in the first `count` samples of round 0.
pure positions_of(tool: Str, tools: List[Str], count: Int) -> List[Int] {
  var seen = []
  for sample_index in range(count) {
    let order = runner.order_for(0, sample_index, tools)
    for position in range(order.len()) {
      if order[position] == tool and position not in seen { seen += [position] }
    }
  }

  seen |> sort
}

test test_rotation_includes_explicit_bun {
  let tools = ["xsh", "dash", "bash", "nushell", "ysh", "elvish", "python", "bun"]
  for index in range(16) {
    assert (runner.order_for(0, index, tools) |> sort) == (tools |> sort)
  }

  assert positions_of("bun", tools, 16) == [0, 1, 2, 3, 4, 5, 6, 7]
}

test test_every_counterbalanced_sample_contains_every_tool_once {
  let tools = ["a", "b", "c", "d", "e", "f", "g"]
  for round_index in range(3) {
    for sample_index in range(60) {
      assert (runner.order_for(round_index, sample_index, tools) |> sort) == tools
    }
  }

  for tool in tools {
    assert positions_of(tool, tools, 14).len() == 7, tool
  }
}

test test_round_medians_use_each_round_instead_of_the_pooled_samples {
  let rounds = [[1, 3, 5], [10, 20, 30], [100, 200, 300]]
  let samples: List[runner.Timing] = collect {
    for index in range(rounds.len()) {
      for value in rounds[index] {
        let sample: runner.Timing = runner.Timing(tool: "dash", workload: "pipeline", round: index, wall_ns: value)
        yield sample
      }
    }
  }
  let summary = runner.summarize_samples(samples, "dash", "pipeline")?
  assert json.encode(summary.get("median_ns")?)? == "20"
  assert json.encode(summary.get("round_medians_ns")?)? == "[3,20,200]"
  let single = runner.summarize_samples(samples[0..3], "dash", "pipeline")?
  assert json.encode(single.get("round_medians_ns")?)? == "[3]"
}

# A stand-in recorder for `collect_rss`: it counts its calls in a file in
# the session's scratch, and reports a failed oracle when `failing` exists
# there.
proc fake_recorder(
  session: runner.Session,
  tool: Str,
  workload: Str,
  measured: Bool,
  rss: Bool,
) [fs, net, process, env, time, error, io] -> Result[Map[Any], Error] {
  guard rss and ! measured else { fail "the RSS recorder was asked for a timed observation" }
  let calls = fp"{session.scratch}/calls"
  let before = if calls.exists() { calls.read_text()? } else { "" }
  calls.write(before + f"{tool}/{workload}\n")
  let count = before.split("\n").len()
  let equal = ! fp"{session.scratch}/failing".exists()?
  let observation: Map[Any] = {
    tool: tool,
    workload: workload,
    max_rss_bytes: count * 100,
    equal: equal,
    stdout_base64: "cmVhZHkK",
  }
  Ok(observation)
}

proc fake_session(scratch: Path) [error] -> runner.Session {
  let options: runner.Options = runner.Options(
    image: null,
    xsh: null,
    bun: null,
    bun_sha256: null,
    tool: null,
    fixtures: null,
    output: null,
    scratch: null,
    source_commit: "test",
    measure: true,
    workload: null,
    rounds: 1,
    samples: null,
    source_dirty: "unknown",
    timeout: 60.0,
    inside: true,
    image_id: null,
    base_image: null,
    cpuset_cpus: null,
    host_cpus_allowed: null,
    memory_bytes: null,
  )
  {
    here: scratch,
    options: options,
    fixtures: scratch,
    scratch: scratch,
    output: null,
    xsh: p"/xsh",
    timeout: 60.0,
    directories: {},
    environments: {},
    expected: {},
  }
}

proc empty_report() [error] -> runner.Report {
  let entry: Map[Any] = {}
  let method: Map[Any] = {}
  {head: {}, parity: [], samples: [], rss_samples: [], summary: {"bun/startup": entry}, method: method, complete: false}
}

test test_rss_uses_separate_fresh_observations_and_rejects_failed_oracle { |ctx|
  let scratch = test.temp_dir(ctx, name: "rss")?
  let done = runner.collect_rss(fake_session(scratch), ["bun"], ["startup"], empty_report(), fake_recorder)?
  assert fp"{scratch}/calls".read_text()? == "bun/startup\nbun/startup\nbun/startup\n"
  let summary = done.summary.get("bun/startup")?
  assert json.encode(summary.get("rss_median_bytes")?)? == "200"
  assert json.encode(summary.get("rss_range_bytes")?)? == "[100,300]"
  assert done.rss_samples.len() == 3
  for sample in done.rss_samples {
    assert "stdout_base64" not in json.encode(sample)?
  }

  let failing = test.temp_dir(ctx, name: "rss-failing")?
  fp"{failing}/failing".write("")
  # Python also showed the summary untouched; a failed result here returns
  # no report, so the refusal itself is the evidence.
  assert "RSS parity failed" in failure_text(
    runner.collect_rss(fake_session(failing), ["bun"], ["startup"], empty_report(), fake_recorder),
  )
}

test test_container_resource_limits_must_match_the_recorded_cpuset_and_memory {
  let limit = runner.MEMORY_LIMIT_BYTES
  let resources = runner.validate_container_resources(3, limit, [3], limit, 0)?
  assert resources.affinity_cpus == [3]
  assert resources.memory_limit_bytes == limit
  assert "CPU affinity" in failure_text(runner.validate_container_resources(3, limit, [2, 3], limit, 0))
  assert "memory limit" in failure_text(runner.validate_container_resources(3, limit, [3], limit * 2, 0))
  assert "swap limit" in failure_text(runner.validate_container_resources(3, limit, [3], limit, 1))
}

test test_timeout_kills_children_before_they_can_write { |ctx|
  let work = test.temp_dir(ctx, name: "timeout")?
  let observation = runner.invoke(shell("(sleep 0.4; echo child > leaked) & sleep 5"), work, {}, 0.05)?
  assert observation.timed_out
  time.sleep(500 * 1ms)
  assert ! fp"{work}/leaked".exists()?
}

# A stand-in clock: each call takes the next reading from `readings` in the
# token's directory and, at 200, writes the `release` file there.
proc fake_clock(token: Str) [fs, process, env, time, error] -> Result[Int, Error] {
  let state = fp"{token}/readings"
  let readings = state.read_text()?.trim().split(" ")
  let value = readings[0] as Int
  state.write(readings[1..].join(" "))
  if value == 200 { fp"{token}/release".write("release") }
  Ok(value)
}

test test_first_useful_line_precedes_completion_and_drains_both_pipes { |ctx|
  # Python's child blocked on a FIFO that the clock opened; this child polls
  # for the file the clock writes, which keeps the same ordering.
  let root = test.temp_dir(ctx, name: "useful")?
  let work = fp"{root}/work"
  work.mkdir()
  fp"{root}/readings".write("100 200 300")
  let script = f"printf re; head -c 200000 /dev/zero | tr '\\000' x >&2; printf 'ady\\n'; while [ ! -e '{root}/release' ]; do sleep 0.01; done; printf 'done\\n'"
  let observation = runner.invoke(
    shell(script),
    work,
    {},
    5.0,
    measured: true,
    useful_prefix: text_bytes("ready\n"),
    clock: fake_clock,
    callback_token: root.display(),
  )?
  assert observation.useful_stdout_observed
  assert observation.first_useful_stdout_ns == 100
  assert observation.wall_ns == 200
  assert observation.stdout_base64.base64_decode()? == text_bytes("ready\ndone\n")
  assert observation.stderr_bytes == 200000
  assert observation.stderr_base64.base64_decode()? == text_bytes(repeated("x", 200000))
  assert ! observation.timed_out
}

test test_no_output_early_failure_and_wrong_output_have_no_useful_line { |ctx|
  let root = test.temp_dir(ctx, name: "useless")?
  let work = fp"{root}/work"
  work.mkdir()
  for script in ["true", "printf failure >&2; exit 7", "echo wrong"] {
    let status = if "exit 7" in script { 7 } else { 0 }
    fp"{root}/readings".write("100 200")
    let observation = runner.invoke(
      shell(script),
      work,
      {},
      5.0,
      measured: true,
      useful_prefix: text_bytes("ready\n"),
      clock: fake_clock,
      callback_token: root.display(),
    )?
    assert observation.status == status, script
    assert observation.first_useful_stdout_ns == null, script
    assert ! observation.useful_stdout_observed, script
    assert ! runner.equivalent(observation, text_bytes("ready\n"))?, script
  }
}

test test_parity_observes_useful_line_without_emitting_timestamps { |ctx|
  let work = test.temp_dir(ctx, name: "parity")?
  let observation = runner.invoke(shell("echo ready"), work, {}, 5.0, useful_prefix: text_bytes("ready\n"))?
  assert runner.equivalent(observation, text_bytes("ready\n"))?
  assert observation.useful_stdout_observed
  assert observation.first_useful_stdout_ns == null
  assert observation.wall_ns == null
}

test test_effects_report_created_changed_and_removed_entries { |ctx|
  # No Python counterpart: the effects that `snapshot` and `changes` record.
  let work = test.temp_dir(ctx, name: "effects")?
  fp"{work}/kept".write("same")
  fp"{work}/changed".write("before")
  fp"{work}/removed".write("gone")
  let observation = runner.invoke(shell("echo after > changed; rm removed; mkdir made"), work, {}, 5.0)?
  assert (observation.effects.keys() |> sort) == ["changed", "made", "removed"]
  assert observation.effects.get("made")?.before == null
  assert observation.effects.get("removed")?.after == null
  assert ! runner.equivalent(observation, text_bytes(""))?
}

# A callback that appends the label after `|` in its token to the file
# named before it.
proc note(token: Str) [fs, process, env, time, error] {
  let parts = token.split("|")
  let log = fp"{parts[0]}"
  let before = if log.exists() { log.read_text()? } else { "" }
  log.write(before + parts[1] + "\n")
  Ok()
}

# A launch callback that records `launch` in the file its token names.
proc note_launch(token: Str) [fs, process, env, time, error] {
  note(token.split("|")[0] + "|launch")
}

test test_cleanup_callback_runs_after_success_timeout_and_spawn_failure { |ctx|
  let root = test.temp_dir(ctx, name: "cleanup")?
  let work = fp"{root}/work"
  work.mkdir()
  let log = fp"{root}/log"
  let success = runner.invoke(
    shell("echo ready"),
    work,
    {},
    5.0,
    on_cleanup_verified: note,
    callback_token: f"{log}|success",
  )?
  assert success.status == 0
  let timeout = runner.invoke(
    shell("sleep 30"),
    work,
    {},
    0.1,
    on_cleanup_verified: note,
    callback_token: f"{log}|timeout",
  )?
  assert timeout.timed_out
  let missing = runner.invoke(
    [fp"{root}/missing".display()],
    work,
    {},
    5.0,
    on_cleanup_verified: note,
    callback_token: f"{log}|spawn",
  )
  assert missing is Err(_)
  assert log.read_text()? == "success\ntimeout\nspawn\n"
}

test test_launch_callback_runs_only_after_preflight { |ctx|
  # Python patched `snapshot` to fail. A missing working directory fails the
  # same preflight snapshot here.
  let root = test.temp_dir(ctx, name: "launch")?
  let work = fp"{root}/work"
  work.mkdir()
  let log = fp"{root}/log"
  assert runner.invoke(
    shell("true"),
    fp"{root}/absent",
    {},
    5.0,
    on_launch: note_launch,
    callback_token: f"{log}|unused",
  ) is Err(_)
  assert ! log.exists()?
  let _ = runner.invoke(shell("true"), work, {}, 5.0, on_launch: note_launch, callback_token: f"{log}|unused")?
  assert log.read_text()? == "launch\n"
}

test test_exited_parent_with_descendant_holding_pipes_hits_deadline_and_cleans_group { |ctx|
  let root = test.temp_dir(ctx, name: "descendant")?
  let work = fp"{root}/work"
  work.mkdir()
  let pid_file = fp"{root}/descendant.pid"
  let observation = runner.invoke(
    shell(f"sleep 30 & echo $! > '{pid_file}'; echo ready"),
    work,
    {},
    0.1,
    useful_prefix: text_bytes("ready\n"),
  )?
  assert observation.timed_out
  assert observation.status == 0
  assert ! runner.equivalent(observation, text_bytes("ready\n"))?
  let descendant = written_pid(pid_file)? ?? 0
  assert stopped(descendant), "the descendant survived the group kill"
}

test test_group_cleanup_stops_a_descendant_that_closed_its_outputs { |ctx|
  # Python patched `os.killpg` to see the exited leader still unreaped at the
  # kill. `invoke` waits for the leader's zombie state in `/proc` without
  # reaping it, kills the group, and only then reaps, so the visible
  # consequence is kept: a group member that closed its outputs and outlived
  # the leader is stopped, and the leader's own status is kept.
  let root = test.temp_dir(ctx, name: "closed")?
  let work = fp"{root}/work"
  work.mkdir()
  let pid_file = fp"{root}/closed.pid"
  let observation = runner.invoke(
    shell(f"sleep 30 >/dev/null 2>&1 & echo $! > '{pid_file}'; echo ready; exit 5"),
    work,
    {},
    5.0,
    useful_prefix: text_bytes("ready\n"),
  )?
  assert ! observation.timed_out
  assert observation.status == 5
  let descendant = written_pid(pid_file)? ?? 0
  assert stopped(descendant), "the group member survived cleanup"
}

test test_resource_accounting_is_absent_without_wait4 { |ctx|
  # Python read `cpu_ns` and `max_rss_bytes` from `wait4` of the leader and
  # tested that a failed reap kept the primary failure. XSH reaps without
  # resource usage, so both stay null with no scope; RSS mode reads
  # `/usr/bin/time` instead.
  let work = test.temp_dir(ctx, name: "usage")?
  let observation = runner.invoke(shell("echo ready"), work, {}, 5.0, useful_prefix: text_bytes("ready\n"))?
  assert runner.equivalent(observation, text_bytes("ready\n"))?
  assert observation.cpu_ns == null
  assert observation.max_rss_bytes == null
  assert observation.resource_scope == null
}

test test_escaped_descendant_holding_pipe_rejects_unresolved_cleanup { |ctx|
  let root = test.temp_dir(ctx, name: "escaped")?
  let work = fp"{root}/work"
  work.mkdir()
  let pid_file = fp"{root}/escaped.pid"
  defer { kill_written(pid_file) }
  let parent = f"setsid sh -c 'echo $$ > \"$0\"; exec sleep 60' '{pid_file}' & sleep 60"
  assert "cleanup unresolved" in failure_text(runner.invoke(shell(parent), work, {}, 0.2))
}

test test_unresolved_cleanup_retains_observed_child_failure { |ctx|
  let root = test.temp_dir(ctx, name: "retained")?
  let work = fp"{root}/work"
  work.mkdir()
  let pid_file = fp"{root}/escaped.pid"
  let log = fp"{root}/log"
  defer { kill_written(pid_file) }
  let parent = f"setsid sh -c 'echo $$ > \"$0\"; exec sleep 60' '{pid_file}' & sleep 0.2; exit 1"
  match runner.invoke(
    shell(parent),
    work,
    {},
    0.5,
    on_launch: note_launch,
    on_cleanup_verified: note,
    callback_token: f"{log}|cleanup",
  ) {
    Err(runner.InvokeError.CleanupUnresolved {message: message, child_status: status}) => {
      assert "cleanup unresolved" in message
      assert status == 1
    }
    Err(failure) => test.fail(f"unexpected error: {failure.message}")
    Ok(_) => test.fail("an escaped descendant holding the output was accepted")
  }

  assert log.read_text()? == "launch\n"
}

test test_termination_signal_cleans_and_reaps_the_owned_child { |ctx|
  # Python's cancellation tests patched `Popen` and `signal.signal` to send
  # SIGTERM at chosen instants. Here a real entry script with the hook that
  # `run.xsh` installs is terminated while `invoke` waits: it exits 143 with
  # no output, and the workload child is gone.
  let root = test.temp_dir(ctx, name: "terminate")?
  let work = fp"{root}/work"
  work.mkdir()
  let pid_file = fp"{root}/child.pid"
  let script = fp"{root}/wrapper.xsh"
  script.write(TERMINATED_WRAPPER)
  defer { kill_written(pid_file) }
  let xsh = ctx.xsh_bin
  let module_path = suite_dir(ctx).display()
  env ({XSH_MODULE_PATH: module_path}) {
    let wrapper = spawn run $xsh $script -- $work $pid_file ?
    wait until pid_file.exists() within 5s every 20ms
    time.sleep(100 * 1ms)
    process.kill(wrapper.pid, signal: "TERM")
    let status = wait wrapper?
    assert status.exited_with(143)
  }
  let child = written_pid(pid_file)? ?? 0
  assert stopped(child), "the workload child survived the termination"
}

# A suite with its own locks and Dockerfile under `root`, and fake `docker`
# and `xsh` in `root/bin`.
proc fake_suite(root: Path, base: Str, sources: Str, dockerfile: Str) [fs, error] -> Result[Path, Error] {
  let suite = fp"{root}/suite"
  suite.mkdir()
  let images: Map[Any] = {amd64: base}
  let pins: Map[Any] = {base_images: images}
  fp"{suite}/versions.lock.json".write(json.encode(pins)?)
  fp"{suite}/sources.lock.json".write(sources)
  fp"{suite}/Dockerfile".write(dockerfile)
  let bin = fp"{root}/bin"
  bin.mkdir()
  fp"{bin}/docker".write(FAKE_DOCKER, mode: 0o755)
  fp"{bin}/xsh".write(FAKE_XSH, mode: 0o755)
  Ok(suite)
}

pure inspect_answer(id: Str) -> Str {
  f"[{{\"Architecture\": \"amd64\", \"Id\": \"{id}\"}}]"
}

proc docker_calls(root: Path) [fs, error] -> Result[List[Str], Error] {
  Ok(fp"{root}/bin/calls".read_text()?.trim().split("\n"))
}

proc receipt_field(context: Path, name: Str) [fs, error] -> Result[Str, Error] {
  let receipt = json.decode(fp"{context}/preparation.json".read_text()?)?.require(Map[Any])?
  json.encode(receipt.get(name) ?? null)
}

test test_prepare_pulls_missing_published_digest_and_records_local_id { |ctx|
  let root = test.temp_dir(ctx, name: "pull")?
  let base = f"registry.example/test@sha256:{repeated("a", 64)}"
  let base_id = f"sha256:{repeated("b", 64)}"
  let suite = fake_suite(root, base, "{}", "FROM scratch\n")?
  fp"{root}/bin/status.1".write("1")
  fp"{root}/bin/out.3".write(inspect_answer(base_id))
  let options: preparation.Options = preparation.Options(
    destination: fp"{root}/context",
    arch: "amd64",
    base_image: null,
    tag: "unused",
    build: false,
  )
  let search = f"{root}/bin:{env.get_or("PATH", "")?}"
  env ({PATH: search}) {
    let _ = preparation.prepare(options, suite, fp"{root}/bin/xsh")?
  }
  assert docker_calls(root)?[1] == f"pull --platform linux/amd64 {base}"
  assert receipt_field(fp"{root}/context", "base_image")? == json.encode(base)?
  assert receipt_field(fp"{root}/context", "base_image_id")? == json.encode(base_id)?
}

test test_overlay_does_not_build_if_base_alias_resolves_to_another_image { |ctx|
  let root = test.temp_dir(ctx, name: "alias")?
  let base = f"sha256:{repeated("a", 64)}"
  let suite = fake_suite(root, base, "{\"schema_version\": 1, \"inputs\": []}", OVERLAY_DOCKERFILE)?
  fp"{root}/bin/out.1".write(inspect_answer(base))
  fp"{root}/bin/out.3".write(f"sha256:{repeated("b", 64)}\n")
  let options: preparation.Options = preparation.Options(
    destination: fp"{root}/context",
    arch: "amd64",
    base_image: null,
    tag: "xsh-comparative:test",
    build: true,
  )
  let search = f"{root}/bin:{env.get_or("PATH", "")?}"
  env ({PATH: search}) {
    assert "base alias differs" in failure_text(preparation.prepare(options, suite, fp"{root}/bin/xsh"))
  }
  assert [call for call in docker_calls(root)? if call.starts_with("build ")].is_empty()
}

test test_overlay_build_uses_an_alias_and_records_the_immutable_parent { |ctx|
  let root = test.temp_dir(ctx, name: "build")?
  let base = f"sha256:{repeated("a", 64)}"
  let suite = fake_suite(root, base, "{\"schema_version\": 1, \"inputs\": []}", OVERLAY_DOCKERFILE)?
  fp"{root}/bin/out.1".write(inspect_answer(base))
  fp"{root}/bin/out.3".write(base + "\n")
  fp"{root}/bin/out.5".write(f"sha256:{repeated("c", 64)}\n")
  let context = fp"{root}/context"
  let options: preparation.Options = preparation.Options(
    destination: context,
    arch: "amd64",
    base_image: null,
    tag: "xsh-comparative:test",
    build: true,
  )
  let search = f"{root}/bin:{env.get_or("PATH", "")?}"
  env ({PATH: search}) {
    let _ = preparation.prepare(options, suite, fp"{root}/bin/xsh")?
  }
  let fetch = fp"{root}/bin/fetch-calls".read_text()?.trim()
  assert fetch == f"{suite}/fetch.xsh -- {suite}/sources.lock.json {context.resolve()?} amd64", fetch
  let build = [call for call in docker_calls(root)? if call.starts_with("build ")]
  assert build.len() == 1
  assert f"BASE_REFERENCE=xsh-comparative-base:amd64-{repeated("a", 64)}" in build[0]
  assert f"BASE_IMAGE={base}" in build[0]
  assert "cpu-quota=400000" in build[0]
  assert "memory=8g" in build[0]
  assert receipt_field(context, "base_image")? == json.encode(base)?
  assert receipt_field(context, "build_resources")? == "{\"cpu_quota\":400000,\"memory_bytes\":8589934592}"
  assert receipt_field(context, "image_id")? == json.encode(f"sha256:{repeated("c", 64)}")?
}

test test_entry_points_refuse_command_lines_as_argparse_did { |ctx|
  # No Python counterpart: the usage errors that `argparse` printed.
  let suite = suite_dir(ctx)
  let xsh = ctx.xsh_bin
  let run_script = fp"{suite}/run.xsh"
  let missing = run.capture --text $xsh $run_script
  assert missing.status.exited_with(2)
  assert "run.xsh: error: the following arguments are required: --source-commit" in missing.stderr, missing.stderr
  let rounds = run.capture --text $xsh $run_script -- --source-commit x --rounds 0
  assert rounds.status.exited_with(2)
  let tool = run.capture --text $xsh $run_script -- --source-commit x --tool foo
  assert tool.status.exited_with(2)
  assert "argument --tool: invalid choice: 'foo'" in tool.stderr, tool.stderr
  let ambiguous = run.capture --text $xsh $run_script -- --source-commit x --ima y
  assert ambiguous.status.exited_with(2)
  assert "ambiguous option: --ima could match --image, --image-id" in ambiguous.stderr, ambiguous.stderr
  let paths = run.capture --text $xsh $run_script -- --source-commit x
  assert paths.status.exited_with(1)
  assert "run.xsh: error: " in paths.stderr, paths.stderr
  let fixtures_script = fp"{suite}/fixtures.xsh"
  let destination = run.capture --text $xsh $fixtures_script
  assert destination.status.exited_with(2)
  assert "fixtures.xsh: error: the following arguments are required: destination" in destination.stderr, destination.stderr
  let prepare_script = fp"{suite}/prepare.xsh"
  let arch = run.capture --text $xsh $prepare_script -- dest --arch x
  assert arch.status.exited_with(2)
  assert "prepare.xsh: error: argument --arch: invalid choice: 'x'" in arch.stderr, arch.stderr
}
