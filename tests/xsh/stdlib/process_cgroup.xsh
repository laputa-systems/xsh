const LEAVE_GROUPS = r"""setsid sh -c 'sleep 600' & sh -c 'sleep 600' & cat /proc/self/cgroup >"$1.part"; mv "$1.part" "$1"; exec sleep 600"""

pure sleeper(cgroup: Path, seen: Path) -> Command {
  process.with_cgroup(process.command_argv("sh", ["sh", "-c", LEAVE_GROUPS, "sh", seen]), cgroup)
}

proc require_linux() [env, process, error] {
  if system.uname()?.sysname != "Linux" { test.skip("cgroups are Linux-only") }
}

# A cgroup below this test's own one, where the host lets the caller make it.
proc own_cgroup(name: Str) [fs, env, process, error] -> Result[Path] {
  require_linux()
  let lines = [line for line in p"/proc/self/cgroup".read_lines()? if line.starts_with("0::")]
  if lines.is_empty() { test.skip("cgroup v2 is not mounted") }
  let parent = fp"/sys/fs/cgroup{lines[0][3..]}"
  let made = fp"{parent}/{name}-{process.current_pid()?}"
  if made.mkdir() is Err(_) or fs.access(fp"{parent}/cgroup.procs", write: true) is Err(_) {
    let _ = made.remove_dir()
    test.skip("this host does not delegate its cgroup to the caller")
  }
  made
}

proc populated(cgroup: Path) [fs, error] -> Result[Bool] {
  "populated 1" in fp"{cgroup}/cgroup.events".read_lines()?
}

test test_a_command_joins_its_cgroup_before_it_starts { |ctx|
  require_linux()
  # A directory with a plain cgroup.procs shows what the child writes and when.
  let cgroup = test.temp_dir(ctx, name: "joined")?
  let procs = fp"{cgroup}/cgroup.procs"
  procs.write("")
  let seen = process.with_cgroup(process.command_argv("cat", ["cat", procs]), cgroup)
  assert process.capture(seen)?.stdout == b"0"
  let out = fp"{cgroup}/out"
  assert process.run(process.with_cgroup(process.command_argv("cat", ["cat", procs], stdout: out), cgroup))?.ok
  assert out.read_text()? == "0"
}

test test_a_failed_join_never_starts_the_program { |ctx|
  let marker = test.temp_path(ctx, name: "started")
  let gone = fp"{test.temp_dir(ctx, name: "gone")?}/none"
  let plan = process.with_cgroup(process.command_argv("touch", ["touch", marker]), gone)
  assert process.run(plan) is Err(ProcessError.Spawn {..})
  assert process.capture(plan) is Err(ProcessError.Spawn {..})
  assert process.spawn(plan) is Err(_)
  test.error_kind(unix.spawn_process_group(plan), "cgroup")
  test.error_kind(unix.exec(plan), "cgroup")
  if let Err(failure) = unix.spawn_process_group(plan) { assert "cannot join the child's cgroup" in failure.message, failure.message }
  assert ! marker.exists()?
}

test test_a_cgroup_holds_what_leaves_the_session_and_group { |ctx|
  let cgroup = own_cgroup("xsh-tree")?
  defer { let _ = fp"{cgroup}/cgroup.kill".write("1"); wait until ! populated(cgroup)? within 20s every 5ms; cgroup.remove_dir() }
  let root = test.temp_dir(ctx, name: "tree")?
  let child = unix.spawn_process_group(sleeper(cgroup, fp"{root}/seen"), new_session: true)?
  wait until fp"{root}/seen".exists()? within 20s every 5ms
  assert cgroup.basename() in fp"{root}/seen".read_text()?
  wait until fp"{cgroup}/cgroup.procs".read_lines()?.len() == 3 within 20s every 5ms
  process.kill_group(child.pid, "KILL")
  assert populated(cgroup)?, "the process that left the session is still in the cgroup"
}
