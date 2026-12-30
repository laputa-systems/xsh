use lib.workload
use support.requires

type Report = {
  format: Str,
  argv: List[Str],
  exit_code: Int,
  signal: Int?,
  wall_us: Int,
  cpu_user_us: workload.Figure,
  cpu_system_us: workload.Figure,
  cpu_pressure_us: workload.Figure,
  cpu_wait_us: workload.Figure,
  peak_memory_bytes: workload.Figure,
  left_running: workload.Figure,
}

type Ran = {status: Status, stdout: Bytes, stderr: Bytes}

const MEASUREMENT_BARRIER = r"""cat /proc/self/cgroup > "$1"; i=0; while [ ! -s "$2" ] && [ "$i" -lt 200 ]; do i=$((i+1)); sleep 0.01; done; test -s "$2" """

proc simultaneous_measurement(files: List[Path], index: Int) [fs, process, env, time, error] -> Result[workload.Workload] {
  let own = files[index]
  let other = files[1 - index]
  let command = process.command_argv("sh", ["sh", "-c", MEASUREMENT_BARRIER, "sh", own, other])
  workload.measure_private(command)
}

test test_concurrent_measurements_keep_distinct_cgroups { |ctx|
  requires.linux_kernel("cgroup ownership requires Linux")
  let lines = [line[3..] for line in p"/proc/self/cgroup".read_lines()? if line.starts_with("0::")]
  if lines.len() != 1 { test.skip("cgroup v2 is not mounted"); return }
  let home = fp"/sys/fs/cgroup{lines[0]}"
  let probe = fp"{home}/workload-test-{process.current_pid()?}"
  if probe.mkdir() is Err(_) { test.skip("this host does not delegate its cgroup to the caller"); return }
  probe.remove_dir()
  let files = [test.temp_path(ctx, name: "first-cgroup"), test.temp_path(ctx, name: "second-cgroup")]
  let reports = [0, 1] |> par-map(jobs: 2) { |index| simultaneous_measurement(files, index)? } |> collect()
  assert reports[0].exit_code == 0 and reports[1].exit_code == 0
  assert reports[0].cpu_user_us.status == "complete" and reports[1].cpu_user_us.status == "complete", json.encode(reports)?
  let first = files[0].read_text()?.trim()
  let second = files[1].read_text()?.trim()
  assert first != second and first != f"0::{lines[0]}" and second != f"0::{lines[0]}", f"first={first}, second={second}, parent={lines[0]}"
  assert p"/proc/self/cgroup".read_lines()? |> any { . == f"0::{lines[0]}" }
}

test test_private_workload_omits_command_arguments {
  let secret = "workload-secret-argument"
  let command = process.command_argv("sh", ["sh", "-c", "test \"$1\" = workload-secret-argument", "sh", secret])
  let report = workload.measure_private(command)?
  assert report.exit_code == 0
  assert report.argv == []
  assert secret not in json.encode(report)?
}

test test_workload_private_flag_omits_command_arguments { |ctx|
  let secret = "workload-secret-argument"
  let ran = run_workload(ctx, ["--private", "--", "sh", "-c", "test \"$1\" = workload-secret-argument", "sh", secret])?
  assert ran.status.exited_with(0)
  let text = ran.stderr as Str
  let report = json.decode(text)?.require(Report)?
  assert report.argv == [] and secret not in text
}

proc measured(ctx: TestContext, script: Str) [fs, process, error] -> Result[Report] {
  let out = test.temp_path(ctx, name: "report.json")
  let _ = run_workload(ctx, ["--output", out.display(), "--", "sh", "-c", script])?
  json.read(out)?.require()?
}

# Ends the processes in `work`. The next measurement removes what they left,
# in this test or in one that runs beside it.
proc expect_reclaimed(ctx: TestContext, work: Path) [fs, process, time, error] {
  fp"{work}/cgroup.kill".write("1")
  wait until ! work.exists() or "populated 0" in (fp"{work}/cgroup.events".read_lines() ?? []) within 20s every 10ms
  let _ = measured(ctx, "true")?
  wait until ! work.exists() within 20s every 10ms
}

proc run_workload(ctx: TestContext, argv: List[Str]) [process, error] -> Result[Ran] {
  process.capture(process.command_argv(ctx.xsh_bin, ["xsh", "core/workload.xsh", "--", @argv]))?
}

# A figure is present unless it is unavailable, and explains itself unless it is complete.
pure sound(figure: workload.Figure) -> Bool {
  match figure.status {
    "complete" => figure.value != null and figure.note == null
    "partial" => figure.value != null and figure.note != null
    "unavailable" => figure.value == null and figure.note != null
    else => false
  }
}

test test_workload_keeps_the_streams_and_the_exit_code { |ctx|
  let ran = run_workload(ctx, ["--", "sh", "-c", "echo out; echo err >&2; exit 7"])?
  assert ran.status.exited_with(7) and ran.stdout == b"out\n"
  let lines = ran.stderr.utf8()?.lines()
  assert lines.len() == 2 and lines[0] == "err"
  let report = json.decode(lines[1])?.require(Report)?
  assert report.format == workload.FORMAT and report.exit_code == 7 and report.signal == null
  assert report.argv == ["sh", "-c", "echo out; echo err >&2; exit 7"]
  for figure in [report.cpu_user_us, report.cpu_system_us, report.cpu_pressure_us, report.cpu_wait_us, report.peak_memory_bytes, report.left_running] {
    assert sound(figure), json.encode(figure)?
  }
}

test test_workload_reports_a_signal { |ctx|
  let report = measured(ctx, "kill -KILL $$")?
  assert report.exit_code == 137 and report.signal == 9
}

test test_workload_counts_what_a_shell_used { |ctx|
  let report = measured(ctx, "i=0; while [ $i -lt 60000 ]; do i=$((i+1)); done")?
  assert (report.cpu_user_us.value ?? 0) + (report.cpu_system_us.value ?? 0) >= 10000
  assert report.wall_us >= 10000 and (report.peak_memory_bytes.value ?? 0) > 0
}

test test_workload_names_what_still_runs { |ctx|
  requires.linux_kernel("what a command left running is read from its cgroup")
  let pid_file = test.temp_path(ctx, name: "left")
  let report = measured(ctx, f"setsid sh -c 'echo $$ >{pid_file}; exec sleep 60' </dev/null >/dev/null 2>&1 & child=$!; i=0; while ! [ -s {pid_file} ] && [ $i -lt 200 ]; do i=$((i+1)); sleep 0.01; done; if ! [ -s {pid_file} ]; then kill $child 2>/dev/null; wait $child 2>/dev/null; exit 1; fi")?
  let left = pid_file.read_text()?.trim() as Int
  let cgroup = [line[3..] for line in fp"/proc/{left}/cgroup".read_lines() ?? [] if line.starts_with("0::")]
  if report.left_running.status == "unavailable" { process.kill(left, signal: "KILL"); test.skip("this host does not delegate its cgroup to the caller") }
  let work = fp"/sys/fs/cgroup{cgroup[0]}"
  defer { let _ = process.kill(left, signal: "KILL") }
  assert report.left_running.value == 1 and report.left_running.status == "partial"
  assert report.cpu_user_us.status == "partial" and report.cpu_system_us.status == "partial"
  assert report.peak_memory_bytes.status == "partial"
  assert report.cpu_pressure_us.status != "complete"
  assert cgroup[0] in (report.left_running.note ?? "")
  let _ = measured(ctx, "true")?
  assert process.kill(left, signal: "0") is Ok(_) and work.exists()?, "a later measurement leaves running processes alone"
  expect_reclaimed(ctx, work)
}

test test_workload_reports_descendants_in_nested_cgroups { |ctx|
  requires.linux_kernel("nested cgroups require Linux")
  let pid_file = test.temp_path(ctx, name: "nested-left")
  let script = f"cg=$(cut -d: -f3 /proc/self/cgroup); mkdir /sys/fs/cgroup$cg/nested || exit 2; echo 0 >/sys/fs/cgroup$cg/nested/cgroup.procs; setsid sh -c 'echo $$ >{pid_file}; exec sleep 60' </dev/null >/dev/null 2>&1 & child=$!; i=0; while ! [ -s {pid_file} ] && [ $i -lt 200 ]; do i=$((i+1)); sleep 0.01; done; if ! [ -s {pid_file} ]; then kill $child 2>/dev/null; wait $child 2>/dev/null; exit 1; fi"
  let report = measured(ctx, script)?
  if report.left_running.status == "unavailable" { test.skip("this host does not delegate its cgroup to the caller"); return }
  let left = pid_file.read_text()?.trim() as Int
  let groups = [line[3..] for line in fp"/proc/{left}/cgroup".read_lines()? if line.starts_with("0::")]
  let nested = fp"/sys/fs/cgroup{groups[0]}"
  let work = nested.parent()
  defer { let _ = process.kill(left, signal: "KILL") }
  assert report.left_running.status == "partial" and report.left_running.value == 0
  assert report.cpu_user_us.status == "partial" and report.peak_memory_bytes.status == "partial"
  assert nested.exists()?
  expect_reclaimed(ctx, work)
}

test test_workload_reports_a_kill_it_was_refused { |ctx|
  requires.linux_kernel("cgroup cancellation requires Linux")
  let pid_file = test.temp_path(ctx, name: "unkillable")
  let script = f"cg=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup); [ -e $cg/cgroup.kill ] && chmod 000 $cg/cgroup.kill; setsid sh -c 'echo $$ >{pid_file}.part; mv {pid_file}.part {pid_file}; exec sleep 60' </dev/null >/dev/null 2>&1 & exec sleep 60"
  let errors = test.temp_path(ctx, name: "errors")
  let reporter = spawn process.command_argv(ctx.xsh_bin, ["xsh", "core/workload.xsh", "--", "--", "sh", "-c", script], stderr: errors)?
  wait until pid_file.exists() within 20s every 10ms
  let left = pid_file.read_text()?.trim() as Int
  defer { let _ = process.kill(left, signal: "KILL") }
  let groups = [line[3..] for line in fp"/proc/{left}/cgroup".read_lines()? if line.starts_with("0::")]
  let work = fp"/sys/fs/cgroup{groups[0]}"
  let delegated = work.basename().starts_with(f"workload-locked-{reporter.pid}-")
  let refuses = ! fs.access(fp"{work}/cgroup.kill", write: true)?
  process.kill(reporter.pid, signal: "TERM")
  let _ = process.wait_any([reporter])?
  if ! delegated { test.skip("this host does not delegate its cgroup to the caller") }
  if ! refuses { test.skip("file modes do not refuse this user") }
  let reported = errors.read_text()?
  assert "cannot end the processes in" in reported and "cannot remove it" in reported, reported
  fp"{work}/cgroup.kill".chmod(0o600)
  expect_reclaimed(ctx, work)
}

test test_workload_timeout_ends_a_detached_descendant { |ctx|
  requires.linux_kernel("cgroup cancellation requires Linux")
  let pid_file = test.temp_path(ctx, name: "timed-out")
  let script = r"""setsid sh -c 'echo $$ >"$1.part"; mv "$1.part" "$1"; exec sleep 60' sh "$1" </dev/null >/dev/null 2>&1 & exec sleep 60"""
  let ended = workload.measure_private(process.command_argv("sh", ["sh", "-c", script, "sh", pid_file], timeout: 1s))
  let left = pid_file.read_text()?.trim() as Int
  defer { let _ = process.kill(left, signal: "KILL") }
  assert ended is Err(is Timeout)
  let groups = [line[3..] for line in fp"/proc/{left}/cgroup".read_lines() ?? [] if line.starts_with("0::")]
  let own = [line[3..] for line in p"/proc/self/cgroup".read_lines()? if line.starts_with("0::")]
  if groups == own { test.skip("this host does not delegate its cgroup to the caller") }
  wait until process.kill(left, signal: "0") is Err(_) within 10s every 10ms
}

test test_workload_removes_empty_nested_cgroups { |ctx|
  requires.linux_kernel("nested cgroups require Linux")
  let group_file = test.temp_path(ctx, name: "nested-group")
  let script = f"cg=$(cut -d: -f3 /proc/self/cgroup); echo $cg >{group_file}; mkdir /sys/fs/cgroup$cg/nested"
  let report = measured(ctx, script)?
  if report.left_running.status == "unavailable" { test.skip("this host does not delegate its cgroup to the caller"); return }
  assert report.exit_code == 0 and report.left_running.status == "complete"
  let work = fp"/sys/fs/cgroup{group_file.read_text()?.trim()}"
  assert ! work.exists()?
}

test test_workload_refuses_what_it_cannot_start { |ctx|
  assert run_workload(ctx, [])?.status.exited_with(125)
  assert run_workload(ctx, ["--", "/no/such/program"])?.status.exited_with(127)
}

test test_workload_ends_its_program_when_it_is_told_to_stop { |ctx|
  let pid_file = test.temp_path(ctx, name: "running")
  let reporter = spawn process.command_argv(ctx.xsh_bin, ["xsh", "core/workload.xsh", "--", "--", "sh", "-c", f"echo $$ >{pid_file}; exec sleep 60"], stderr: p"/dev/null")?
  wait until (pid_file.read_text() ?? "") != "" within 20s every 10ms
  process.kill(reporter.pid, signal: "TERM")
  let _ = process.wait_any([reporter])?
  let program = pid_file.read_text()?.trim() as Int
  wait until process.kill(program, signal: "0") is Err(_) within 10s every 10ms
}

test test_workload_cancellation_ends_a_detached_descendant { |ctx|
  requires.linux_kernel("cgroup cancellation requires Linux")
  let lines = [line[3..] for line in p"/proc/self/cgroup".read_lines()? if line.starts_with("0::")]
  if lines.len() != 1 { test.skip("cgroup v2 is not mounted"); return }
  let home = fp"/sys/fs/cgroup{lines[0]}"
  let probe = fp"{home}/workload-cancel-test-{process.current_pid()?}"
  if probe.mkdir(parents: false) is Err(_) { test.skip("this host does not delegate its cgroup to the caller"); return }
  probe.remove_dir()
  let pid_file = test.temp_path(ctx, name: "detached")
  let script = f"cg=$(cut -d: -f3 /proc/self/cgroup); mkdir /sys/fs/cgroup$cg/nested; echo 0 >/sys/fs/cgroup$cg/nested/cgroup.procs; setsid sh -c 'echo $$ >{pid_file}; exec sleep 60' </dev/null >/dev/null 2>&1 & exec sleep 60"
  let reporter = spawn process.command_argv(ctx.xsh_bin, ["xsh", "core/workload.xsh", "--", "--", "sh", "-c", script], stderr: p"/dev/null")?
  var reaped = false
  defer { if ! reaped { let _ = process.kill(reporter.pid, signal: "TERM"); let _ = process.wait_any([reporter]) } }
  wait until (pid_file.read_text() ?? "") != "" within 20s every 10ms
  let descendant = pid_file.read_text()?.trim() as Int
  var scoped = false
  defer { if ! scoped { let _ = process.kill(descendant, signal: "KILL") } }
  let groups = [line[3..] for line in fp"/proc/{descendant}/cgroup".read_lines()? if line.starts_with("0::")]
  assert groups.len() == 1 and groups[0] != lines[0]
  let nested = fp"/sys/fs/cgroup{groups[0]}"
  let work = nested.parent()
  assert nested.basename() == "nested" and work.parent().resolve()? == home.resolve()? and work.basename().starts_with(f"workload-locked-{reporter.pid}-"), f"nested={nested}, work={work}, home={home}, reporter={reporter.pid}"
  defer {
    if work.exists() ?? false {
      let _ = fp"{work}/cgroup.kill".write("1")
      wait until "populated 0" in (fp"{work}/cgroup.events".read_lines() ?? ["populated 0"]) within 10s every 10ms
      let _ = nested.remove_dir()
      let _ = work.remove_dir()
    }
  }
  scoped = true
  process.kill(reporter.pid, signal: "TERM")
  let _ = process.wait_any([reporter])?
  reaped = true
  wait until ! work.exists() within 10s every 10ms
}
