use core.lib.procps

pure row(pid: Int, name: Str, argv: Str, uid = 1000, parent = 1) -> ProcessEntry {
  {pid: pid, parent_pid: parent, command: name, argv: argv, argv0: name, user: "fixture", uid: uid, status: "S", start_time: "", start_time_ms: pid * 1000, runtime_seconds: 10, user_ticks: null, system_ticks: null, cpu_ticks: null, start_ticks: null, ticks_per_second: null, rss_bytes: null, vsize_bytes: null, pgrp: null, session: null, tty_number: null, nice: null, priority: null, thread_count: null, processor: null, tty: null}
}

test test_procps_selector_matches_fields_and_excludes_self {
  let rows = [row(1, "worker", "worker --serve"), row(2, "helper", "helper worker"), row(3, "worker2", "worker2")]
  let base = procps.selector()
  assert [p.pid for p in procps.select(rows, {...base, pattern: "worker", exact: true}, 99)?] == [1]
  assert [p.pid for p in procps.select(rows, {...base, pattern: "worker", full: true}, 99)?] == [1, 2, 3]
  assert [p.pid for p in procps.select(rows, {...base, pattern: "worker"}, 1)?] == [3]
  assert [p.pid for p in procps.select(rows, {...base, pids: [2]}, 99)?] == [2]
  assert [p.pid for p in procps.select(rows, {...base, users: ["1000"], parents: [1]}, 99)?] == [1, 2, 3]
  assert [p.pid for p in procps.select(rows, {...base, pattern: "worker", newest: true}, 99)?] == [3]
  assert [p.pid for p in procps.select(rows, {...base, pattern: "worker", oldest: true}, 99)?] == [1]
  assert procps.select(rows, {...base, pattern: "["}, 99) is Err(_)
  assert procps.select(rows, {...base, groups: [1]}, 99) is Err(_)
  let tied = [row(2, "worker", "worker"), {...row(1, "worker", "worker"), start_time_ms: 2000}]
  assert procps.select(tied, {...base, newest: true}, 99)?[0].pid == 2
  assert procps.select(tied, {...base, oldest: true}, 99)?[0].pid == 1
}

test test_procps_pid_lists_reject_bad_ids {
  assert procps.ids("1,20")? == [1, 20]
  for input in ["", "1,", "-1", "0", "abc"] { assert procps.ids(input) is Err(_), input }
}

test test_procps_cli_selects_owned_child { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let ready = test.temp_path(ctx, name: "owned-child.ready")
  let release = test.temp_path(ctx, name: "owned-child.release")
  let fixture = test.temp_file(ctx, name: "owned-child.xsh", contents: bytes.from_text("""
fp"{args[0]}".write_atomic(f"{process.current_pid()?}")
let release = fp"{args[1]}"
while ! release.exists()? { time.sleep(10ms) }
"""))?
  let child = spawn run ${ctx.xsh_bin} $fixture -- $ready $release ?
  # Publish the complete PID after interpreter naming; neither an empty file
  # nor a process row alone proves the child finished startup.
  wait until ready.exists() within 5s every 10ms
  assert ready.read_text()?.trim() == f"{child.pid}"
  let owned: List[ProcessEntry] = process.list()? |> where .pid == child.pid |> collect
  assert owned.len() == 1
  let parent = owned[0].parent_pid
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/pgrep.xsh" -- -P $parent -x owned[0].command
  assert f"{child.pid}" in output.split("\n")
  let delivered = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/pkill.xsh" -- --signal 0 -P $parent -x owned[0].command
  assert delivered.status.exited_with(0)
  # Sibling tests of the same runner share the parent and name; one may exit between selection and signal.
  for line in delivered.stderr.lines() {
    assert line.ends_with(": process does not exist") and ! line.starts_with(f"pkill: {child.pid}:"), delivered.stderr
  }
  let ps = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/ps.xsh" -- -p ${child.pid} -o pid=,comm=
  assert ps.trim() == f"{child.pid} {owned[0].command}"
  let pidof = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/pidof.xsh" -- owned[0].command
  assert f"{child.pid}" in pidof.trim().split(" ")
  release.write("done")
  let child_pid = child.pid
  assert (wait child?).exited_with(0)
  test.error_kind(process.kill(child_pid, signal: "0"), "process-missing")
}

test test_procps_cli_reports_no_matches { |ctx|
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/pgrep.xsh" -- -x xsh_fixture_name_that_cannot_exist
  assert status.exited_with(1)
  let bad_regex = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/pgrep.xsh" -- "["
  assert bad_regex.status.exited_with(2)
  let unknown = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/ps.xsh" -- -o invented
  assert ! unknown.status.exited_with(0)
}

test test_free_renders_memory_units_and_bounded_samples { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("free requires Linux /proc/meminfo fields"); return }
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/free.xsh" -- -m
  assert "Mem:" in output and "Swap:" in output and "available" in output
  let samples = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/free.xsh" -- -h -s 0.01 -c 2
  assert samples.split("Mem:").len() == 3
  assert "Gi" in samples or "Mi" in samples

  # The total is the sum of the two lines above it, and buffers and cache can stand apart.
  let summed = (run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/free.xsh" -- -b -t -w).lines()
  assert summed[0].words() == ["total", "used", "free", "shared", "buffers", "cache", "available"]
  assert summed[1].words().len() == 8 and summed[3].words()[0] == "Total:"
  for column in [1, 2, 3] {
    assert summed[1].words()[column] as Int + summed[2].words()[column] as Int == summed[3].words()[column] as Int, summed.join("\n")
  }
  # A number of three digits has no decimal place.
  assert rx"^Mem: +([0-9]|[0-9]\.[0-9]|[0-9]{2,4})[KMGT]i ".matches((run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/free.xsh" -- -h).lines()[1])
}


test test_procps_cpu_sampling_counts_ticks_and_rejects_reset {
  let first: LinuxCpuSample = {user: 20, nice: 5, system: 10, idle: 50, iowait: 5, irq: 4, softirq: 4, steal: 2}
  let cpu_usage = procps.cpu_percent(first, null)?
  assert cpu_usage.user == 20.0 and cpu_usage.nice == 5.0 and cpu_usage.system == 10.0 and cpu_usage.irq == 4.0 and cpu_usage.softirq == 4.0 and cpu_usage.idle == 50.0 and cpu_usage.wait == 5.0 and cpu_usage.steal == 2.0
  let second: LinuxCpuSample = {...first, user: 30, idle: 60}
  let interval = procps.cpu_percent(second, first)?
  assert interval.user == 50.0 and interval.idle == 50.0
  assert procps.cpu_percent(first, second) is Err(_)
  let corrected: LinuxCpuSample = {...first, user: 30, iowait: 3}
  assert procps.cpu_percent(corrected, first)?.user == 100.0
  assert procps.sampling_args(["0", "1"]) is Err(_)
}

test test_procps_sampling_tools_render_bounded_samples { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  for tool in ["vmstat", "iostat", "pidstat"] {
    let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/{tool}.xsh" -- 0.01 2
    assert ! output.trim().is_empty(), tool
  }
  let top = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/top.xsh" -- -b -n 2 -d 0.01
  assert top.split("Tasks:").len() == 3
  assert top.split("    PID USER      PR  NI    VIRT    RES    SHR S  %CPU  %MEM     TIME+ COMMAND\n").len() == 3, top
  let ps = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/ps.xsh" -- aux
  assert "%CPU" in ps and "RSS" in ps and "TTY" in ps
}


test test_procps_sampling_native_fixture_retains_units {
  guard system.uname()?.sysname == "Linux" else { test.skip("linux.sample requires Linux /proc sampling"); return }
  let root = fs.tempdir()?
    root.write(p"stat", "cpu 20 5 10 50 5 4 4 2\nbtime 1000\nctxt 100\nprocesses 30\nprocs_running 2\nprocs_blocked 1\nintr 50 0 0\n")
  root.write(p"vmstat", "pgpgin 10\npgpgout 20\npswpin 3\npswpout 4\n")
  root.write(p"uptime", "20.25 10.00\n")
  root.write(p"meminfo", "MemTotal: 1000 kB\nMemFree: 100 kB\nMemAvailable: 300 kB\nBuffers: 40 kB\nCached: 80 kB\nShmem: 10 kB\nSReclaimable: 20 kB\nSwapTotal: 400 kB\nSwapFree: 200 kB\n")
  root.write(p"diskstats", "8 0 fixture 1 2 3 4 5 6 7 8 9 10 11\n")
  let snapshot = linux.sample(proc_root: root.host_path()?)?
  assert snapshot.uptime_ms == 20250
  assert snapshot.memory.total == 1024000 and snapshot.memory.shared == 10240
  assert snapshot.page_in_kib == 10 and snapshot.swap_in_pages == 3
  assert snapshot.disks[0].sectors_read == 3 and snapshot.disks[0].writes_completed == 5
  assert snapshot.processes.is_empty()
}

test test_procps_inspection_finds_owned_directory_descriptor { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let root = fs.tempdir()?
    let directory = root.host_path()?
  let pid = process.current_pid()?
  let listing = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/lsof.xsh" -- -p $pid $directory
  assert "DIR" in listing and f"{pid}" in listing
  let terse = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/lsof.xsh" -- -t -p $pid $directory
  assert terse.trim() == f"{pid}"
  let owners = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/fuser.xsh" -- $directory
  assert owners.status.exited_with(0)
  assert owners.stderr.trim() == f"{directory}:", owners.stderr
  assert f"{pid}" in owners.stdout.trim().split(" ")
}


test test_ps_orders_secondary_keys_within_primary_ties { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/ps.xsh" -- -e -o uid=,pid= --sort uid,-pid
  var previous_uid = -1
  var previous_pid = 9223372036854775807
  for line in output.trim().split("\n") {
    let fields = line.split(" ") |> where . != ""
    let uid = fields[0] as Int
    let pid = fields[1] as Int
    assert uid >= previous_uid
    if uid == previous_uid { assert pid < previous_pid }
    previous_uid = uid
    previous_pid = pid
  }
}

test test_procps_watch_stops_after_command_error_and_killall_reports_no_match { |ctx|
  let watched = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/watch.xsh" -- -x -e -t false
  assert watched.status.exited_with(1)
  assert "\u{1b}[H" in watched.stdout
  let absent = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/killall.xsh" -- xsh_fixture_process_name_that_cannot_exist
  assert absent.status.exited_with(1)
  assert "no process found" in absent.stderr
}

# Process names are unique to the runner (pid) and to the test (checksum of its
# name): tests run concurrently inside one runner, and a name shared between
# them would let one test's pkill signal another test's children. The result
# fits the 15-byte kernel command name.
proc unique_name(ctx: TestContext, tag: Str) [process, error] -> Result[Str, Error] {
  f"xs{process.current_pid()?}{hash.crc32(bytes.from_text(ctx.name)) % 10000:04}{tag}"
}

# A sleeper is an XSH child started through a symlink with a unique name, so
# name selectors under test can only ever match processes this file started. It
# exits on its own after about ten seconds if a test fails before releasing it.
type Sleeper = {name: Str, pid: Int, release: Path, child: ProcessHandle}

proc start_sleeper(ctx: TestContext, tag: Str, token = "", reading: Path? = null, appending: Path? = null) [fs, process, time, error] -> Result[Sleeper, Error] {
  let name = unique_name(ctx, tag)?
  let link = fp"{test.temp_dir(ctx, name:)?}/{name}"
  link.symlink(to: ctx.xsh_bin)
  let ready = test.temp_path(ctx, name: f"{name}.ready")
  let release = test.temp_path(ctx, name: f"{name}.release")
  let script = test.temp_file(ctx, name: f"{name}.xsh", contents: bytes.from_text("""
fp"{args[0]}".write("up")
let release = fp"{args[1]}"
for _ in range(1000) {
  break when release.exists()?
  time.sleep(10ms)
}
"""))?
  let child = if reading != null {
    spawn run $link $script -- $ready $release $token < $reading ?
  } else if appending != null {
    spawn run $link $script -- $ready $release $token >> $appending ?
  } else {
    spawn run $link $script -- $ready $release $token ?
  }
  for _ in range(200) {
    break when ready.exists()
    time.sleep(10ms)
  }
  assert ready.exists()?, f"sleeper {name} did not announce readiness"
  {name: name, pid: child.pid, release: release, child: child}
}

proc alive(pid: Int) [process] -> Bool {
  process.kill(pid, signal: "0") is Ok(_)
}

proc stop(sleeper: Sleeper) [fs, error] {
  sleeper.release.write("done")
}

type Captured = {status: Status, stdout: Str, stderr: Str}

# Runs the killall applet with a plain, well-formed argument vector.
proc killall(ctx: TestContext, args: List[Str]) [process, error] -> Result[Captured, Error] {
  run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/killall.xsh" -- @args
}

# Runs the pkill applet with a plain, well-formed argument vector.
proc pkill(ctx: TestContext, args: List[Str]) [process, error] -> Result[Captured, Error] {
  run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/pkill.xsh" -- @args
}

test test_pkill_signals_only_the_named_child { |ctx|
  let target = start_sleeper(ctx, "a")?
  let bystander = start_sleeper(ctx, "b")?
  defer stop(bystander)
  let sent = pkill(ctx, ["-USR1", "-x", target.name])?
  assert sent.status.exited_with(0)
  let status = wait target.child?
  assert status.signaled() and status.signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  assert alive(bystander.pid)
}

test test_pkill_sends_term_by_default_and_honours_signal_option { |ctx|
  let target = start_sleeper(ctx, "a")?
  let named = start_sleeper(ctx, "b")?
  assert pkill(ctx, ["-x", target.name])?.status.exited_with(0)
  assert ! (wait target.child?).exited_with(0)
  assert pkill(ctx, ["--signal", "HUP", "-x", named.name])?.status.exited_with(0)
  let status = wait named.child?
  assert status.signaled() and status.signal_number()? == 1
}

test test_pkill_name_and_full_command_matching { |ctx|
  let token = f"needle-{process.current_pid()?}"
  let target = start_sleeper(ctx, "a", token:)?
  defer stop(target)
  let prefix = target.name.byte_slice(0, target.name.byte_len() - 1)
  assert pkill(ctx, ["--signal", "0", prefix])?.status.exited_with(0), "an unanchored pattern matches part of the name"
  assert pkill(ctx, ["--signal", "0", "-x", prefix])?.status.exited_with(1), "-x requires the whole name"
  assert pkill(ctx, ["--signal", "0", token])?.status.exited_with(1), "the argument is not part of the process name"
  assert pkill(ctx, ["--signal", "0", "-f", token])?.status.exited_with(0), "-f searches the whole command line"
  assert pkill(ctx, ["--signal", "0", "-i", "-x", target.name.upper()])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", target.name.upper()])?.status.exited_with(1)
  assert alive(target.pid)
}

test test_pkill_counts_matches_and_selects_newest_or_oldest { |ctx|
  let first = start_sleeper(ctx, "n")?
  let second = start_sleeper(ctx, "n")?
  defer stop(first)
  defer stop(second)
  let counted = pkill(ctx, ["--signal", "0", "-c", "-x", first.name])?
  assert counted.status.exited_with(0) and counted.stdout.trim() == "2"
  assert pkill(ctx, ["-USR1", "-n", "-x", first.name])?.status.exited_with(0)
  assert (wait second.child?).signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  assert alive(first.pid)
  let third = start_sleeper(ctx, "n")?
  defer stop(third)
  assert pkill(ctx, ["-USR1", "-o", "-x", first.name])?.status.exited_with(0)
  assert (wait first.child?).signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  assert alive(third.pid)
}

test test_pkill_filters_by_user_and_parent { |ctx|
  let target = start_sleeper(ctx, "a")?
  defer stop(target)
  let me = user.current()?
  let owner: List[ProcessEntry] = process.list()? |> where .pid == target.pid |> collect
  let parent = owner[0].parent_pid
  assert pkill(ctx, ["--signal", "0", "-x", "-u", me.name, target.name])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", "-u", f"{me.uid}", target.name])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", "-u", f"{me.uid + 1}", target.name])?.status.exited_with(1)
  assert pkill(ctx, ["--signal", "0", "-x", "-P", f"{parent}", target.name])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", "-P", f"{target.pid}", target.name])?.status.exited_with(1)
  assert alive(target.pid)
}

test test_pkill_filters_by_process_group_and_session { |ctx|
  let target = start_sleeper(ctx, "a")?
  defer stop(target)
  let owner: List[ProcessEntry] = process.list()? |> where .pid == target.pid |> collect
  let pgroup = owner[0].pgrp ?? -1
  let session = owner[0].session ?? -1
  if pgroup <= 0 or session <= 0 { test.skip("process group or session is outside the PID namespace") }
  assert pkill(ctx, ["--signal", "0", "-x", "-g", f"{pgroup}", target.name])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", "-s", f"{session}", target.name])?.status.exited_with(0)
  assert pkill(ctx, ["--signal", "0", "-x", "-g", f"{pgroup + 1}", target.name])?.status.exited_with(1)
  assert alive(target.pid)
}

test test_pkill_reports_usage_and_selection_errors_with_distinct_statuses { |ctx|
  assert pkill(ctx, ["-x", "xsh_fixture_name_that_cannot_exist"])?.status.exited_with(1)
  let no_criteria = pkill(ctx, [])?
  assert no_criteria.status.exited_with(2) and ! no_criteria.stderr.is_empty()
  assert pkill(ctx, ["["])?.status.exited_with(2)
  assert pkill(ctx, ["--signal", "NOSUCHSIGNAL", "x"])?.status.exited_with(2)
  assert pkill(ctx, ["-x", "a", "b"])?.status.exited_with(2)
  assert pkill(ctx, ["--no-such-option", "x"])?.status.exited_with(2)
}

test test_pkill_and_killall_never_select_their_own_process { |ctx|
  let name = unique_name(ctx, "s")?
  let link = fp"{test.temp_dir(ctx, name:)?}/{name}"
  link.symlink(to: ctx.xsh_bin)
  let own = run.capture --text $link fp"{ctx.core_dir}/pkill.xsh" -- -x $name
  assert own.status.exited_with(1), "pkill matched its own process"
  let full = run.capture --text $link fp"{ctx.core_dir}/pkill.xsh" -- -f $name
  assert full.status.exited_with(1), "pkill matched its own command line"
  let killed = run.capture --text $link fp"{ctx.core_dir}/killall.xsh" -- $name
  assert killed.status.exited_with(1), "killall matched its own process"
  assert f"{name}: no process found" in killed.stderr
}

test test_killall_signals_exact_names_and_reports_the_signal_number { |ctx|
  let target = start_sleeper(ctx, "a")?
  let bystander = start_sleeper(ctx, "b")?
  defer stop(bystander)
  let prefix = target.name.byte_slice(0, target.name.byte_len() - 1)
  let partial = killall(ctx, [prefix])?
  assert partial.status.exited_with(1), "killall names are exact, not substrings"
  assert f"{prefix}: no process found" in partial.stderr
  assert alive(target.pid)
  let sent = killall(ctx, ["-v", "-s", "USR1", target.name])?
  assert sent.status.exited_with(0)
  let usr1 = if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number }
  assert sent.stderr.trim() == f"Killed {target.name}({target.pid}) with signal {usr1}"
  let status = wait target.child?
  assert status.signaled() and status.signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  assert alive(bystander.pid)
}

test test_killall_signal_shorthand_and_default_term { |ctx|
  let hup = start_sleeper(ctx, "a")?
  let term = start_sleeper(ctx, "b")?
  assert killall(ctx, ["-HUP", hup.name])?.status.exited_with(0)
  assert (wait hup.child?).signal_number()? == 1
  assert killall(ctx, [term.name])?.status.exited_with(0)
  assert ! (wait term.child?).exited_with(0)
}

test test_killall_missing_names_fail_after_signaling_the_rest { |ctx|
  let target = start_sleeper(ctx, "a")?
  let absent = unique_name(ctx, "z")?
  let mixed = killall(ctx, ["-s", "USR1", absent, target.name])?
  assert mixed.status.exited_with(1)
  assert f"{absent}: no process found" in mixed.stderr
  assert (wait target.child?).signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  let quiet = killall(ctx, ["-q", absent])?
  assert quiet.status.exited_with(1) and quiet.stderr.is_empty()
  assert killall(ctx, [])?.status.exited_with(1)
  let unknown = killall(ctx, ["-s", "NOSUCHSIGNAL", absent])?
  assert unknown.status.exited_with(1) and "NOSUCHSIGNAL: unknown signal" in unknown.stderr
  assert killall(ctx, ["--no-such-option", absent])?.status.exited_with(1), "psmisc reports every usage error with status 1"
}

test test_killall_ignore_case_regexp_and_user_filters { |ctx|
  let target = start_sleeper(ctx, "a")?
  defer stop(target)
  let me = user.current()?
  let prefix = target.name.byte_slice(0, target.name.byte_len() - 1)
  assert killall(ctx, ["-s", "0", target.name.upper()])?.status.exited_with(1)
  assert killall(ctx, ["-s", "0", "-I", target.name.upper()])?.status.exited_with(0)
  assert killall(ctx, ["-s", "0", "-r", f"^{prefix}."])?.status.exited_with(0)
  assert killall(ctx, ["-s", "0", "-r", f"^{prefix}$"])?.status.exited_with(1)
  assert killall(ctx, ["-s", "0", "-u", me.name, target.name])?.status.exited_with(0)
  let other = if me.uid == 0 { "nobody" } else { "root" }
  if user.lookup(other) is Ok(_) {
    assert killall(ctx, ["-s", "0", "-u", other, target.name])?.status.exited_with(1)
  }
  let missing = killall(ctx, ["-s", "0", "-u", "xsh-no-such-user", target.name])?
  assert missing.status.exited_with(1) and "Cannot find user xsh-no-such-user" in missing.stderr
  assert alive(target.pid)
}

# Runs the fuser applet with a plain, well-formed argument vector.
proc fuser(ctx: TestContext, args: List[Str]) [process, error] -> Result[Captured, Error] {
  run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/fuser.xsh" -- @args
}

test test_fuser_lists_the_holders_of_a_file { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let held = test.temp_file(ctx, name: "held.txt", contents: bytes.from_text("held"))?
  let idle = test.temp_file(ctx, name: "idle.txt", contents: bytes.from_text("idle"))?
  let holder = start_sleeper(ctx, "h", reading: held)?
  defer stop(holder)
  let found = fuser(ctx, [f"{held}"])?
  assert found.status.exited_with(0)
  assert found.stdout.fields() == [f"{holder.pid}"]
  assert found.stderr.trim() == f"{held}:"
  let unused = fuser(ctx, [f"{idle}"])?
  assert unused.status.exited_with(1) and unused.stdout.is_empty()
  let missing = fuser(ctx, [f"{idle}.missing"])?
  assert missing.status.exited_with(1) and missing.stdout.is_empty()
  assert missing.stderr.trim() == f"Specified filename {idle}.missing does not exist."
}

test test_fuser_verbose_table_shows_user_pid_access_and_command { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let read_path = test.temp_file(ctx, name: "read.txt", contents: bytes.from_text("r"))?
  let write_path = test.temp_file(ctx, name: "write.txt", contents: bytes.from_text("w"))?
  let reader = start_sleeper(ctx, "r", reading: read_path)?
  let writer = start_sleeper(ctx, "w", appending: write_path)?
  defer stop(reader)
  defer stop(writer)
  let table = fuser(ctx, ["-v", f"{read_path}", f"{write_path}"])?
  assert table.status.exited_with(0)
  let lines = table.stderr.split("\n")
  assert lines[0] == "                     USER        PID ACCESS COMMAND"
  assert lines[1].starts_with(f"{read_path}:") and lines[1].ends_with(f" {reader.pid} f.... {reader.name}")
  assert lines[2].starts_with(f"{write_path}:") and lines[2].ends_with(f" {writer.pid} F.... {writer.name}")
  assert lines.len() == 4 and lines[3].is_empty()
  let pids = table.stdout.fields()
  assert pids == [f"{reader.pid}", f"{writer.pid}"]
}

test test_fuser_reports_executable_holders_with_access_letters { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let holder = start_sleeper(ctx, "e")?
  defer stop(holder)
  let table = fuser(ctx, ["-v", f"{ctx.xsh_bin}"])?
  assert table.status.exited_with(0)
  let mine = table.stderr.lines() |> where .ends_with(f" {holder.pid} ...e. {holder.name}") |> collect
  assert mine.len() == 1, "the sleeper holds the XSH binary only as its executable"
  let plain = fuser(ctx, [f"{ctx.xsh_bin}"])?
  assert f"{holder.pid}" in plain.stdout.fields()
  assert plain.stderr.starts_with(f"{ctx.xsh_bin}:") and plain.stderr.trim().ends_with("e")
}

test test_fuser_silent_all_and_usage_statuses { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let held = test.temp_file(ctx, name: "held.txt", contents: bytes.from_text("h"))?
  let idle = test.temp_file(ctx, name: "idle.txt", contents: bytes.from_text("i"))?
  let holder = start_sleeper(ctx, "h", reading: held)?
  defer stop(holder)
  let quiet = fuser(ctx, ["-s", f"{held}"])?
  assert quiet.status.exited_with(0) and quiet.stdout.is_empty() and quiet.stderr.is_empty()
  let none = fuser(ctx, ["-s", f"{idle}"])?
  assert none.status.exited_with(1) and none.stdout.is_empty() and none.stderr.is_empty()
  let everything = fuser(ctx, ["-a", f"{idle}"])?
  assert everything.status.exited_with(1) and everything.stdout.is_empty()
  assert everything.stderr == f"{idle}:\n"
  let nothing = fuser(ctx, [])?
  assert nothing.status.exited_with(1) and "No process specification given" in nothing.stderr
  assert fuser(ctx, ["-n", "nosuchspace", f"{held}"])?.status.exited_with(1)
}

test test_fuser_mount_lists_holders_of_the_whole_filesystem { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let held = test.temp_file(ctx, name: "held.txt", contents: bytes.from_text("h"))?
  let sibling = test.temp_file(ctx, name: "sibling.txt", contents: bytes.from_text("s"))?
  let holder = start_sleeper(ctx, "h", reading: held)?
  defer stop(holder)
  let exact = fuser(ctx, [f"{sibling}"])?
  assert exact.status.exited_with(1), "only the named file is searched without -m"
  let mount = fuser(ctx, ["-m", f"{sibling}"])?
  assert mount.status.exited_with(0)
  assert f"{holder.pid}" in mount.stdout.fields()
}

test test_fuser_kill_sends_the_requested_signal_to_holders_only { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let first = test.temp_file(ctx, name: "first.txt", contents: bytes.from_text("1"))?
  let second = test.temp_file(ctx, name: "second.txt", contents: bytes.from_text("2"))?
  let target = start_sleeper(ctx, "t", reading: first)?
  let default_target = start_sleeper(ctx, "d", reading: second)?
  let bystander = start_sleeper(ctx, "b")?
  defer stop(bystander)
  let sent = fuser(ctx, ["-k", "-USR1", f"{first}"])?
  assert sent.status.exited_with(0)
  assert (wait target.child?).signal_number()? == (if system.uname()?.sysname == "Linux" { 10 } else { process.signal("USR1")?.number })
  assert fuser(ctx, ["-k", f"{second}"])?.status.exited_with(0)
  assert (wait default_target.child?).signal_number()? == 9, "SIGKILL is the default"
  assert alive(bystander.pid)
}

# A connection this process closed first leaves a TIME_WAIT row with inode 0
# in the host TCP table. Descriptors of other kinds must not be matched to it,
# so lsof still lists a held regular file as REG and never as sock.
test test_lsof_lists_a_regular_file_as_reg_while_tcp_time_wait_rows_exist { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let c = linux.net_constants()
  let listener = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  linux.bind(listener, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(listener, 1)
  let address = linux.getsockname(listener)?
  let client = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  linux.connect(client, address)
  let peer = linux.accept(listener)?
  unix.close_fd(peer.fd)
  unix.close_fd(client)

  let held = test.temp_file(ctx, name: "lsof-held.txt", contents: bytes.from_text("held"))?
  let holder = start_sleeper(ctx, "l", reading: held)?
  defer stop(holder)
  let pid = holder.pid
  let operand = f"{held}"
  let listing = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/lsof.xsh" -- -p $pid $operand
  let rows = listing.lines() |> where operand in . |> collect
  assert rows.len() == 1, listing
  assert " REG " in rows[0] and " sock " not in rows[0], rows[0]
}

test test_fuser_namespace_finds_the_owner_of_a_listening_port { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("fuser requires Linux process open-file and socket observations"); return }
  let c = linux.net_constants()
  let server = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(server)
  linux.bind(server, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(server, 1)
  let port = linux.getsockname(server)?.port
  let me = f"{process.current_pid()?}"
  let named = fuser(ctx, ["-n", "tcp", f"{port}"])?
  assert named.status.exited_with(0)
  assert me in named.stdout.fields()
  assert named.stderr.starts_with(f"{port}/tcp:")
  let suffix = fuser(ctx, [f"{port}/tcp"])?
  assert suffix.status.exited_with(0) and me in suffix.stdout.fields()
  assert fuser(ctx, ["-n", "udp", f"{port}"])?.status.exited_with(1)
  let closed = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  linux.bind(closed, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(closed, 1)
  let gone = linux.getsockname(closed)?.port
  unix.close_fd(closed)
  assert fuser(ctx, ["-n", "tcp", f"{gone}"])?.status.exited_with(1)
}

# The sampling applets read the host's /proc, which no fake covers, so these
# tests pin the report layout (headers, column counts, number formats and the
# number of reports) and never a host-dependent value.
proc sample_tool(ctx: TestContext, tool: Str, args: List[Str]) [process, error] -> Result[Captured, Error] {
  run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/{tool}.xsh" -- @args
}

pure is_fixed_point(word: Str) -> Bool {
  rx"^[0-9]+\.[0-9]{2}$".matches(word)
}

pure are_fixed_point(words: List[Str]) -> Bool {
  for word in words {
    return false when ! is_fixed_point(word)
  }
  true
}

pure data_rows(text: Str) -> List[Str] {
  let rows = collect {
    for line in text.lines() {
      yield line when ! line.trim().starts_with("UID")
    }
  }
  rows
}

test test_iostat_prints_cpu_and_device_blocks_for_each_report { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let output = sample_tool(ctx, "iostat", ["0.01", "2"])?
  assert output.status.exited_with(0)
  let lines = output.stdout.lines()
  assert (lines |> where . == "avg-cpu:  %user   %nice %system %iowait  %steal   %idle" |> collect).len() == 2
  assert (lines |> where . == "Device             tps    kB_read/s    kB_wrtn/s    kB_read    kB_wrtn" |> collect).len() == 2
  var in_devices = false
  var cpu_next = false
  for line in lines {
    if line.starts_with("avg-cpu:") { cpu_next = true; continue }
    if cpu_next {
      let shares = line.fields()
      assert shares.len() == 6 and are_fixed_point(shares), line
      var total = 0.0
      for share in shares { total = total + share as Float }
      # An interval too short to cross a kernel tick reports all zeros.
      assert total == 0.0 or (total > 99.9 and total < 100.1), "the six CPU shares add up to the whole interval"
      cpu_next = false
      continue
    }
    if line.starts_with("Device") { in_devices = true; continue }
    if line.is_empty() { in_devices = false; continue }
    assert in_devices, f"unexpected line {line}"
    let columns = line.fields()
    assert columns.len() == 6, line
    assert is_fixed_point(columns[1]) and is_fixed_point(columns[2]) and is_fixed_point(columns[3])
    assert columns[4].parse_int() is Ok(_) and columns[5].parse_int() is Ok(_)
  }
}

test test_iostat_selects_blocks_and_units_with_options { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let cpu_only = sample_tool(ctx, "iostat", ["-c", "0.01", "1"])?
  assert cpu_only.status.exited_with(0) and "avg-cpu:" in cpu_only.stdout and "Device" not in cpu_only.stdout
  let devices_only = sample_tool(ctx, "iostat", ["-d", "0.01", "1"])?
  assert devices_only.status.exited_with(0) and "Device             tps    kB_read/s    kB_wrtn/s    kB_read    kB_wrtn" in devices_only.stdout
  assert "avg-cpu" not in devices_only.stdout
  let mebibytes = sample_tool(ctx, "iostat", ["-d", "-m", "0.01", "1"])?
  assert "Device             tps    MB_read/s    MB_wrtn/s    MB_read    MB_wrtn" in mebibytes.stdout
  let skipped = sample_tool(ctx, "iostat", ["-y", "-c", "0.01", "2"])?
  assert skipped.status.exited_with(0)
  assert (skipped.stdout.lines() |> where .starts_with("avg-cpu:") |> collect).len() == 2, "-y drops the since-boot report, then COUNT reports follow"
  assert sample_tool(ctx, "iostat", ["0", "1"])?.status.exited_with(0) == false
  assert sample_tool(ctx, "iostat", ["1", "2", "3"])?.status.exited_with(0) == false
}

test test_pidstat_reports_one_row_per_selected_process_and_report { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let first = start_sleeper(ctx, "a")?
  let second = start_sleeper(ctx, "b")?
  defer stop(first)
  defer stop(second)
  let me = user.current()?
  let one = sample_tool(ctx, "pidstat", ["-p", f"{first.pid}", "0.01", "2"])?
  assert one.status.exited_with(0)
  let lines = one.stdout.lines()
  assert (lines |> where . == "  UID       PID    %usr %system    %CPU   CPU  Command" |> collect).len() == 2
  let rows = data_rows(one.stdout)
  assert rows.len() == 2, "one row per report for the selected pid"
  for process_row in rows {
    let columns = process_row.fields()
    assert columns.len() == 7, process_row
    assert columns[0] == f"{me.uid}" and columns[1] == f"{first.pid}" and columns[6] == first.name
    assert is_fixed_point(columns[2]) and is_fixed_point(columns[3]) and is_fixed_point(columns[4])
    assert columns[5].parse_int() is Ok(_)
  }
  let both = sample_tool(ctx, "pidstat", ["-p", f"{first.pid},{second.pid}", "0.01", "1"])?
  let pids = [process_row.fields()[1] for process_row in data_rows(both.stdout)]
  assert pids == [f"{first.pid}", f"{second.pid}"] or pids == [f"{second.pid}", f"{first.pid}"]
}

test test_pidstat_command_filter_and_memory_columns { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let target = start_sleeper(ctx, "m")?
  defer stop(target)
  let report = sample_tool(ctx, "pidstat", ["-r", "-C", f"^{target.name}$", "0.01", "1"])?
  assert report.status.exited_with(0)
  let lines = report.stdout.lines()
  assert lines[0] == "  UID       PID     VSZ     RSS   %MEM  Command"
  let rows = data_rows(report.stdout)
  assert rows.len() == 1
  let columns = rows[0].fields()
  assert columns.len() == 6 and columns[1] == f"{target.pid}" and columns[5] == target.name
  assert columns[2] as Int > 0 and columns[3] as Int > 0 and is_fixed_point(columns[4])
  let none = sample_tool(ctx, "pidstat", ["-C", f"^{target.name}x$", "0.01", "1"])?
  assert none.status.exited_with(0)
  assert none.stdout == "  UID       PID    %usr %system    %CPU   CPU  Command\n"
  assert sample_tool(ctx, "pidstat", ["-p", "0", "0.01", "1"])?.status.exited_with(0) == false
  assert sample_tool(ctx, "pidstat", ["0", "1"])?.status.exited_with(0) == false
}

# Each run of this command appends to a counter. `change_at` makes the output
# differ from that run onward, `fail_at` makes it fail from that run onward, and
# `numbered` appends the run number to the output (which then always differs).
proc counting_command(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  test.temp_file(ctx, name:, contents: bytes.from_text("""
let counter = fp"{args[0]}"
let seen = (if counter.exists()? { counter.read_text()?.trim().parse_int()? } else { 0 }) + 1
counter.write(f"{seen}")
let change_at = args[1].parse_int()?
let fail_at = args[2].parse_int()?
print f"{if seen >= change_at { "changed" } else { "same" }}{if args[3] == "numbered" { f" {seen}" } else { "" }}"
if seen >= fail_at { exit 7 }
"""))
}

proc watch(ctx: TestContext, args: List[Str]) [process, error] -> Result[Captured, Error] {
  run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/watch.xsh" -- @args
}

test test_watch_reruns_the_command_each_interval_until_errexit { |ctx|
  let script = counting_command(ctx, "count.xsh")?
  let counter = test.temp_path(ctx, name: "count")
  let run_log = watch(ctx, ["-x", "-e", "-n", "0.1", f"{ctx.xsh_bin}", f"{script}", f"{counter}", "99", "3", "numbered"])?
  assert run_log.status.exited_with(1)
  let screens = run_log.stdout.split("\u{1b}[H\u{1b}[2J") |> drop(1) |> collect
  assert screens.len() == 3, "every run repaints the screen once"
  for index in [0, 1, 2] {
    let screen = screens[index]
    assert screen.starts_with("Every 0.1s: ")
    assert f"{script} {counter} 99 3 numbered" in screen.split("\n")[0]
    assert screen.trim().ends_with(f"same {index + 1}")
  }
  assert counter.read_text()? == "3"
}

test test_watch_no_title_and_interval_floor { |ctx|
  let script = counting_command(ctx, "count.xsh")?
  let counter = test.temp_path(ctx, name: "count")
  let quick = watch(ctx, ["-x", "-t", "-e", "-n", "0", f"{ctx.xsh_bin}", f"{script}", f"{counter}", "99", "2", "numbered"])?
  assert quick.status.exited_with(1)
  assert "Every" not in quick.stdout
  assert quick.stdout == "\u{1b}[H\u{1b}[2Jsame 1\n\u{1b}[H\u{1b}[2Jsame 2\n"
  let titled = watch(ctx, ["-x", "-e", "-n", "-5", f"{ctx.xsh_bin}", f"{script}", f"{counter}", "99", "3", "numbered"])?
  assert "Every 0.1s: " in titled.stdout, "an interval below 0.1 second is raised to 0.1"
}

test test_watch_chgexit_stops_with_success_when_output_changes { |ctx|
  let script = counting_command(ctx, "count.xsh")?
  let counter = test.temp_path(ctx, name: "count")
  let changed = watch(ctx, ["-x", "-t", "-g", "-n", "0.1", f"{ctx.xsh_bin}", f"{script}", f"{counter}", "3", "99", "plain"])?
  assert changed.status.exited_with(0)
  assert changed.stdout == "\u{1b}[H\u{1b}[2Jsame\n\u{1b}[H\u{1b}[2Jsame\n\u{1b}[H\u{1b}[2Jchanged\n"
}

test test_watch_runs_a_line_of_shell_without_x { |ctx|
  let once = watch(ctx, ["-q", "1", "-t", "-n", "0.1", "echo one | tr a-z A-Z; echo two >&2"])?
  assert once.status.exited_with(0), once.stderr
  assert once.stdout == "\u{1b}[H\u{1b}[2JONE\ntwo\n".repeat(2)?, once.stdout
  let marked = watch(ctx, ["-d", "-q", "1", "-n", "0.1", "echo", "same"])?
  assert "Every 0.1s: echo same\n\nsame\n" in marked.stdout, marked.stdout
}

test test_watch_rejects_unusable_invocations_with_status_one { |ctx|
  assert watch(ctx, ["-x"])?.status.exited_with(1)
  let bad_interval = watch(ctx, ["-x", "-n", "soon", "true"])?
  assert bad_interval.status.exited_with(1) and "failed to parse argument: 'soon'" in bad_interval.stderr
  assert watch(ctx, ["--no-such-option", "true"])?.status.exited_with(1)
}

test test_ps_takes_the_words_of_its_old_form { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let script = fp"{ctx.core_dir}/ps.xsh"
  let own = process.current_pid()?
  for words in [["axo", "pid,comm"], ["ax"], ["aux"], ["-aux"], ["auxww"], ["-ef"], ["x"]] {
    let lines = (run.text ${ctx.xsh_bin} $script -- @words).lines()
    assert "PID" in lines[0], words.join(" ")
    let shown = lines |> where f"{own}" in .words()
    assert ! shown.is_empty(), words.join(" ")
  }
  assert (run.text ${ctx.xsh_bin} $script -- $own).lines().len() == 2
  let refused = run.capture --text ${ctx.xsh_bin} $script -- axz
  assert refused.status.exited_with(2)
  assert refused.stderr == "ps: unsupported option 'axz'\n"
}

test test_ps_selects_by_user_and_name_and_aligns_its_columns { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let script = fp"{ctx.core_dir}/ps.xsh"
  let own = process.current_pid()?
  let name = [entry.command for entry in linux.sample()?.processes if entry.pid == own][0]
  for words in [["-C", name], ["-u", f"{applet.current_euid()}"]] {
    let found = run.text ${ctx.xsh_bin} $script -- @words -o pid=
    assert f"{own}" in found.words(), words.join(" ")
  }
  let lines = (run.text ${ctx.xsh_bin} $script -- -eo user,pid,stat,comm).lines()
  let end = (lines[0].find("PID") ?? 0) + 3
  for line in lines { assert line.byte_at(end) == 32 and line.byte_at(end - 1) != 32, line }
}

# A new pseudo-terminal has 0 rows and 0 columns, as a serial line does.
test test_watch_shows_the_output_on_a_terminal_without_a_size { |ctx|
  # The host and the time, which take the more room the longer the host's name is.
  let least = (system.hostname() ?? "").count_chars() + 26
  for case in [
    {env: {LINES: "", COLUMNS: ""}, shown: 21, width: 80},
    {env: {LINES: "6", COLUMNS: f"{least}"}, shown: 4, width: least},
    {env: {LINES: "6", COLUMNS: f"{least + 2}"}, shown: 4, width: least + 2},
    {env: {LINES: "6", COLUMNS: f"{least + 9}"}, shown: 4, width: least + 9},
    {env: {LINES: "none", COLUMNS: "-3"}, shown: 21, width: 80},
  ] {
    let pty = unix.open_pty()?
    defer unix.close_fd(pty.master)
    defer unix.close_fd(pty.replica)
    let side = fp"{pty.name}"
    let line = "i=1; while [ $i -le 21 ]; do echo row$i; i=$((i + 1)); done; exit 1"
    let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/watch.xsh".display(), "--", "-e", line]
    let plan = process.command_argv(ctx.xsh_bin, argv, env: {...case.env, LC_ALL: "C", XSH_MODULE_PATH: ctx.core_dir}, stdin: p"/dev/null", stdout: side, stderr: side, timeout: 20s)
    assert process.run(plan)?.exit_code()? == 1
    let text = unix.read_fd(pty.master, 65536)?.decode_lossy().replace("\r\n", with: "\n")
    assert f"row{case.shown}" in text, text
    assert f"row{case.shown + 1}\x1b" not in text, text
    # The title is as wide as the screen, or left out where it has no room.
    let title = rx"\x1b\[[0-9;?]*[A-Za-z]".replace(text.lines()[0], with: "")
    assert title.count_chars() == (if case.width < least { 0 } else { case.width }), title
  }
}

test test_procps_sampling_tools_line_up_their_columns { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("linux.sample requires Linux /proc sampling"); return }
  assert procps.columns(["1", "22", "333"], [3, 2, 2]) == "  1 22 333"
  let vmstat = fp"{ctx.core_dir}/vmstat.xsh"
  let lines = (run.text ${ctx.xsh_bin} $vmstat -- 0.01 24).lines().collect()
  # Twenty-two lines fill a screen, and then the header comes again.
  assert lines.len() == 28 and lines[0] == lines[24] and lines[1] == lines[25], f"{lines.len()}"
  assert lines[1] == " r  b   swpd   free   buff  cache   si   so    bi    bo   in   cs us sy id wa st"
  assert rx"^ ?[0-9]+ +[0-9]+ +[0-9]+ +[0-9]+ ".matches(lines[2]) and lines[2].split(" ").len() > 17, lines[2]
  assert (run.text ${ctx.xsh_bin} $vmstat -- -n -y 0.01 24).lines().collect().len() == 25
  let iostat = (run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/iostat.xsh" -- -c).lines().collect()
  assert iostat[0].byte_len() == iostat[1].byte_len(), iostat.join("\n")
  let own = process.current_pid()?
  let named = (run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/pidstat.xsh" -- -p $own).lines().collect()
  assert named.len() == 2 and rx"^ +[0-9]+ +[0-9]+ +[0-9.]+ +[0-9.]+ +[0-9.]+ +[0-9]+  [^ ]".matches(named[1]), named.join("\n")
  let active = (run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/pidstat.xsh").lines().collect()
  assert ! ([line for line in active if "    0.00    0.00    0.00 " in line and "%" not in line].len() == active.len() - 1), active.join("\n")
}

type Listed = {status: Int, out: List[Str], err: Str}

proc lsof(ctx: TestContext, words: List[Str]) [process, error] -> Result[Listed] {
  let ran = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/lsof.xsh" -- @words
  Ok({status: ran.status.exit_code()?, out: ran.stdout.lines().collect(), err: ran.stderr})
}

test test_lsof_finds_the_owner_of_a_port { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("lsof requires Linux process open-file and socket observations"); return }
  let c = linux.net_constants()
  let server = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(server)
  linux.bind(server, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(server, 1)
  let address = linux.getsockname(server)?
  let port = address.port
  let client = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(client)
  linux.connect(client, address)
  let pid = f"{process.current_pid()?}"

  for words in [["-nP", f"-iTCP:{port}", "-sTCP:LISTEN"], ["-P", "-i", f"tcp@127.0.0.1:{port}", "-s", "tcp:^ESTABLISHED"], ["-nP", "-i", "-a", "-p", pid, "-d", f"{server}"], [f"-Pi4:{port}", "-sTCP:listen"]] {
    let found = lsof(ctx, words)?
    assert found.status == 0 and found.out.len() == 2, f"{words.join(" ")}: {found.out.join("\n")}{found.err}"
    assert found.out[0].words().collect() == ["COMMAND", "PID", "USER", "FD", "TYPE", "DEVICE", "SIZE/OFF", "NODE", "NAME"]
    let cells = found.out[1].words().collect()
    assert cells[1] == pid and cells[3] == f"{server}u" and cells[4] == "IPv4" and cells[6..] == ["0t0", "TCP", f"127.0.0.1:{port}", "(LISTEN)"], found.out[1]
  }
  let both = lsof(ctx, ["-P", f"-i:1-1,{port}"])?.out.join("\n")
  assert f"->127.0.0.1:{port} (ESTABLISHED)" in both, both
  assert lsof(ctx, ["-t", f"-i:{port}"])? == {status: 0, out: [pid], err: ""}
  # For scripts: a line for each field, or a zero byte after each.
  let fields = lsof(ctx, ["-nP", "-a", "-p", pid, "-d", f"{server}", "-F", "cfnPT"])?
  assert fields.status == 0 and fields.out[0] == f"p{pid}" and fields.out[1].starts_with("c"), fields.out.join("|")
  assert fields.out[2..] == [f"f{server}", "PTCP", f"n127.0.0.1:{port}", "TST=LISTEN", "TQR=1", "TQS=0"], fields.out.join("|")
  assert lsof(ctx, ["-nP", "-a", "-p", pid, "-d", f"{server}", "-Fn0"])?.out == [f"p{pid}\0", f"n127.0.0.1:{port}\0"]
  assert lsof(ctx, ["-Fz"])?.status == 1
  let none = lsof(ctx, ["-i", f"udp:{port}"])?
  assert none == {status: 1, out: [], err: ""}
}

test test_lsof_lists_what_any_or_all_conditions_hold_for { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("lsof requires Linux process open-file observations"); return }
  let dir = test.temp_dir(ctx, name: "lsof")?
  let held = fp"{dir}/held file"
  held.write("12345")
  let holder = start_sleeper(ctx, "o", reading: held)?
  defer stop(holder)
  let pid = f"{holder.pid}"
  let name = f"{held}"

  let file = lsof(ctx, [name])?
  assert file.status == 0 and file.out.len() == 2 and file.out[1].ends_with(f" {name}"), file.err
  let shown = file.out[1].words().collect()
  assert shown[1] == pid and shown[3] == "0r" and shown[4] == "REG" and shown[6] == "5" and shown[7] == f"{fs.stat(held)?.ino}", file.out[1]
  let device = fs.stat(held)?.dev
  assert shown[5] == f"{fs.dev_major(device)},{fs.dev_minor(device)}", file.out[1]
  # Without -a the conditions add up.
  let either = lsof(ctx, ["-p", pid, name])?.out
  assert either.len() > 2 and (either |> any { |line| " cwd " in line }) and (either |> any { |line| " txt " in line })
  assert lsof(ctx, ["-a", "-p", pid, name])?.out == file.out
  assert lsof(ctx, ["-a", "-p", pid, "-d", "0"])?.out == file.out
  assert lsof(ctx, ["-a", "-p", pid, "-d", "0-0,^1"])?.out == file.out
  assert lsof(ctx, ["-t", "+D", f"{dir}"])?.out == [pid]
  assert lsof(ctx, ["-t", "+d", f"{dir}"])?.out == [pid]
  assert lsof(ctx, ["-a", "-t", "-p", f"^{pid}", name])?.status == 1
  held.remove()
  let gone = lsof(ctx, ["-a", "-p", pid, "-d", "0"])?.out
  assert gone[1].ends_with(f" {name} (deleted)"), gone[1]
}

test test_lsof_says_what_is_wrong { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("lsof requires Linux process open-file observations"); return }
  for case in [
    {words: ["/no/such"], err: "lsof: status error on /no/such: No such file or directory\n"},
    {words: ["-iTCP:nosuchservice"], err: "lsof: unknown service: 'nosuchservice'\n"},
    {words: ["-p", "999999999"], err: ""},
  ] {
    let failed = lsof(ctx, case.words)?
    assert failed == {status: 1, out: [], err: case.err}, failed.err
  }
  let unknown = lsof(ctx, ["-Z"])?
  assert unknown.status == 1 and "'-Z' is not supported" in unknown.err, unknown.err
}

test test_ps_draws_the_tree_of_processes { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let script = fp"{ctx.core_dir}/ps.xsh"
  let own = process.current_pid()?
  let child = start_sleeper(ctx, "t")?
  defer stop(child)
  let other = start_sleeper(ctx, "u")?
  defer stop(other)
  let pids = f"{own},{child.pid},{other.pid}"
  let lines = (run.text ${ctx.xsh_bin} $script -- --forest --sort=-pid -p $pids -o pid=,ppid=,comm=).lines()
  assert lines.len() == 3 and " \\_ " not in lines[0], lines.join("\n")
  assert lines[1].words().collect()[..3] == [f"{other.pid}", f"{own}", "\\_"], lines[1]
  assert lines[2].words().collect()[..3] == [f"{child.pid}", f"{own}", "\\_"], lines[2]
  assert (run.text ${ctx.xsh_bin} $script -- axjf).lines()[0].words().collect() == ["PPID", "PID", "PGID", "SID", "TTY", "STAT", "UID", "TIME", "COMMAND"]
}

test test_ps_knows_the_other_names_of_a_field { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let script = fp"{ctx.core_dir}/ps.xsh"
  let own = process.current_pid()?
  let lines = (run.text ${ctx.xsh_bin} $script -- -p $own -o nice,pgrp,sess,ucmd,cputime,psr).lines()
  assert lines[0].words().collect() == ["NI", "PGRP", "SESS", "CMD", "TIME", "PSR"], lines[0]
  let nice = [f"{entry.nice}" for entry in linux.sample()?.processes if entry.pid == own][0]
  assert lines[1].words().collect()[0] == nice, lines[1]
  for keys in ["nice,-pid", "-etimes", "tty,args"] {
    assert ! (run.text ${ctx.xsh_bin} $script -- -eo pid= --sort $keys).is_empty(), keys
  }
}

test test_vmstat_counts_since_the_start_and_for_each_disk { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let script = fp"{ctx.core_dir}/vmstat.xsh"
  let counters = (run.text ${ctx.xsh_bin} $script -- -s).lines()
  assert counters.len() == 28 and counters[0].ends_with(" K total memory") and counters[-1].ends_with(" forks"), counters.join("\n")
  let boot = [line.words().collect()[1] for line in p"/proc/stat".read_lines()? if line.starts_with("btime ")][0]
  assert f"{boot:>13} boot time" in counters
  assert (run.text ${ctx.xsh_bin} $script -- -s -S M).lines()[0].ends_with(" M total memory")
  let active = (run.text ${ctx.xsh_bin} $script -- -a).lines()
  assert active[1].words().collect()[4..6] == ["inact", "active"], active[1]
  let disks = (run.text ${ctx.xsh_bin} $script -- -d).lines()
  assert disks[0].starts_with("disk- ") and disks.len() == 2 + p"/sys/block".glob("*")?.collect().len(), disks.join("\n")
}

# The lines that one look of top has below its heading.
proc top_processes(ctx: TestContext, args: List[Str]) -> List[Str] {
  let text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/top.xsh" -- -b -n 1 @args
  [line for line in text.lines()[7..] if line != ""]
}

test test_top_sorts_and_picks_processes { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let own = process.current_pid()?
  let child = start_sleeper(ctx, "t")?
  defer stop(child)
  let picked = top_processes(ctx, ["-o", "PID", "-p", f"{own},{child.pid}"])
  let larger = if own > child.pid { own } else { child.pid }
  assert picked.len() == 2 and picked[0].words().collect()[0] == f"{larger}", picked.join("\n")
  let named = top_processes(ctx, ["-c", "-p", f"{child.pid}"])
  assert "test_top_sorts" in named[0], named[0]
  assert top_processes(ctx, ["-u", "nobody-has-this-name"]).is_empty()
  let refused = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/top.xsh" -- -b -n 1 -o COLOR
  assert refused.status.exited_with(1) and "unknown field 'COLOR'" in refused.stderr, refused.stderr
}

test test_top_takes_keys_on_a_terminal { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("procps observation requires Linux /proc and socket APIs"); return }
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let side = fp"{pty.name}"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/top.xsh".display(), "--", "-d", "60"]
  # Keys: sort by memory, one user, a wrong process number, the keys, back, leave.
  unix.write_all_fd(pty.master, b"Munobody-has-this-name\rknone\rh q")
  let plan = process.command_argv(ctx.xsh_bin, argv, env: {TERM: "xterm", LC_ALL: "C", XSH_MODULE_PATH: ctx.core_dir}, stdin: side, stdout: side, stderr: side, timeout: 20s)
  assert process.run(plan)?.exit_code()? == 0
  let text = unix.read_fd(pty.master, 65536)?.decode_lossy()
  assert "\x1b[?1049h" in text and text.trim_end().ends_with("\x1b[?1049l"), text
  assert "\x1b[7m    PID USER" in text, text
}
