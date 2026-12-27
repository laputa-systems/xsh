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
  let text = ran.stderr.utf8()?
  let report = json.decode(text)?.require(Report)?
  assert report.argv == [] and secret not in text
}

proc measured(ctx: TestContext, script: Str) [fs, process, error] -> Result[Report] {
  let out = test.temp_path(ctx, name: "report.json")
  let _ = run_workload(ctx, ["--output", out.display(), "--", "sh", "-c", script])?
  json.read(out)?.require()?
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
  let report = measured(ctx, f"setsid sh -c 'echo $$ >{pid_file}; exec sleep 60' </dev/null >/dev/null 2>&1 & while ! [ -s {pid_file} ]; do sleep 0.01; done")?
  let left = pid_file.read_text()?.trim() as Int
  let cgroup = [line[3..] for line in fp"/proc/{left}/cgroup".read_lines() ?? [] if line.starts_with("0::")]
  process.kill(left, signal: "KILL")
  if report.left_running.status == "unavailable" { test.skip("this host does not delegate its cgroup to the caller") }
  assert report.left_running.value == 1 and report.left_running.status == "partial"
  assert cgroup[0] in (report.left_running.note ?? "")
  let work = fp"/sys/fs/cgroup{cgroup[0]}"
  wait until work.remove_dir() is Ok(_) within 20s every 10ms
  let _ = fp"{work}-report".remove_dir()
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
