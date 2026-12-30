# `--cpumax` and `cpu_max` place the child in a transient cgroup scope below
# `XSH_CGROUP_ROOT`. Most of these tests point that root at an ordinary directory,
# so they need no cgroup privileges, and require the scope to be gone afterwards.
# Those that call `limited_root` need a cgroup that can pass on the cpu
# controller: this test's own one or, as a cgroup with processes cannot, its parent.

# Leaves a process outside the child's group and session, names it in `$1`, and runs on.
const DETACH = r"""setsid sh -c 'echo $$ >"$1.part"; mv "$1.part" "$1"; exec sleep 600' sh "$1" </dev/null >/dev/null 2>&1 & while [ ! -e "$1" ]; do sleep 0.01; done; """

proc limited_root(name: Str) [fs, env, process, error] -> Result[Path] {
  if system.uname()?.sysname != "Linux" { test.skip("cgroups are Linux-only") }
  let lines = [line for line in p"/proc/self/cgroup".read_lines()? if line.starts_with("0::")]
  if lines.is_empty() { test.skip("cgroup v2 is not mounted") }
  let own = fp"/sys/fs/cgroup{lines[0][3..]}"
  for home in [own, own.parent()] {
    let root = fp"{home}/xsh-cpumax-{name}-{process.current_pid()?}"
    continue when root.mkdir(parents: false) is Err(_)
    return root when fp"{root}/cgroup.subtree_control".write("+cpu") is Ok(_)
    root.remove_dir()
  }
  test.skip("this host does not delegate the cpu controller to the caller")
  fail "unreachable"
}

proc scopes(root: Path) [fs, error] -> Result[List[Path]] {
  [entry.path for entry in fs.children(root)? if entry.kind == "dir"]
}

# Ends whatever a failed test left in `root` and removes it.
proc remove_root(root: Path) [fs, time, error] {
  fp"{root}/cgroup.kill".write("1")
  wait until "populated 0" in fp"{root}/cgroup.events".read_lines()? within 20s every 5ms
  for scope in scopes(root)? { scope.remove_dir() }
  root.remove_dir()
}

proc running(pid: Int) [process] -> Bool {
  process.kill(pid, signal: "0") is Ok(_)
}

test test_a_later_cpu_limit_removes_the_scope_a_background_child_left { |ctx|
  let root = limited_root("background")?
  defer remove_root(root)
  let left = test.expect(ctx, r"""let left = run.text --cpumax=80 sh -c r"sleep 600 </dev/null >/dev/null 2>&1 & echo $!"
print (left.trim())
""", status: 0, env: {XSH_CGROUP_ROOT: root})?.stdout.trim() as Int
  assert running(left), "a child left in the background runs on"
  assert scopes(root)?.len() == 1

  let output = test.expect(ctx, r"""let left = run.text --cpumax=80 sh -c r"sleep 600 </dev/null >/dev/null 2>&1 & echo $!"
let root = Path(args[0])
let earlier = [entry.path for entry in fs.children(root)? if entry.kind == "dir"]
assert earlier.len() == 2, "a scope with a process in it stays"
process.kill(args[1] as Int, signal: "KILL")
process.kill(left.trim() as Int, signal: "KILL")
wait until "populated 0" in (fp"{root}/cgroup.events".read_lines()?) within 20s every 5ms
run --cpumax=80 true
""", status: 0, args: [root, f"{left}"], env: {XSH_CGROUP_ROOT: root})?
  assert scopes(root)? == []
}

test test_a_child_that_forks_at_once_shares_its_limit { |ctx|
  let root = limited_root("fork")?
  defer remove_root(root)
  test.expect(ctx, r"""let output = run.text --cpumax=80 sh -c r"cat /proc/self/cgroup & cat /proc/self/cgroup; wait; cat /sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/cpu.max"
let seen = output.lines()
assert seen.len() == 3 and seen[0] == seen[1] and "/xsh-" in seen[0], seen.join(", ")
assert seen[2] == "80000 100000", seen[2]
""", status: 0, env: {XSH_CGROUP_ROOT: root})?
  assert scopes(root)? == []
}

test test_canceling_a_limited_command_ends_what_left_its_group { |ctx|
  let root = limited_root("cancel")?
  defer remove_root(root)
  let seen = test.temp_path(ctx, name: "detached")
  test.expect(ctx, r"""let seen = Path(args[1])
let child = spawn process.command_argv("sh", ["sh", "-c", args[0], "sh", seen], cpu_max: 80)?
wait until seen.exists()? within 20s every 5ms
let detached = seen.read_text()?.trim() as Int
assert "xsh-spawn-" in fp"/proc/{detached}/cgroup".read_text()?
child.cancel()?
wait until process.kill(detached, signal: "0") is Err(_) within 20s every 5ms
""", status: 0, args: [DETACH + "exec sleep 600", seen], env: {XSH_CGROUP_ROOT: root})?
  assert scopes(root)? == []
}

test test_a_timeout_ends_what_left_the_limited_group { |ctx|
  let root = limited_root("timeout")?
  defer remove_root(root)
  let seen = test.temp_path(ctx, name: "detached")
  test.expect(ctx, r"""let seen = Path(args[1])
let script = args[0]
let ended = try run.text --timeout=2s --cpumax=80 sh -c $script sh $seen
assert ended is Err(ProcessError.Timeout {..})
let detached = seen.read_text()?.trim() as Int
wait until process.kill(detached, signal: "0") is Err(_) within 20s every 5ms
""", status: 0, args: [DETACH + "exec sleep 600", seen], env: {XSH_CGROUP_ROOT: root})?
  assert scopes(root)? == []
}

test test_a_limited_pipeline_aborted_at_its_second_stage_leaves_no_scope { |ctx|
  let root = limited_root("pipeline")?
  defer remove_root(root)
  let missing = fp"{test.temp_dir(ctx, name: "pipeline")?}/missing/out"
  test.expect(ctx, r"""let missing = Path(args[0])
let ended = try run --cpumax=80 sh -c "setsid sleep 600 & exec sleep 600" | run cat > $missing
assert ended is Err(_)
""", status: 0, args: [missing], env: {XSH_CGROUP_ROOT: root})?
  assert scopes(root)? == []
}

test test_a_deadline_seen_by_a_wait_over_handles_ends_what_left_the_group { |ctx|
  let root = limited_root("waits")?
  defer remove_root(root)
  for operation in ["wait_any(handles)", "wait_ready(handles)", "wait_timeout(handles, 20s)"] {
    let seen = test.temp_path(ctx, name: "detached")
    test.expect(ctx, f"""let seen = Path(args[1])
let handles = [spawn process.command_argv("sh", ["sh", "-c", args[0], "sh", seen], cpu_max: 80, timeout: 1s)?]
let ended = process.{operation}
let detached = seen.read_text()?.trim() as Int
defer {{ let _ = process.kill(detached, signal: "KILL") }}
wait until process.kill(detached, signal: "0") is Err(_) within 10s every 5ms
assert ended is Err(is Timeout)
assert process.wait_any(handles) is Err(ProcessError.Unknown {{..}}), "the wait consumed the child"
""", status: 0, args: [DETACH + "exec sleep 600", seen], env: {XSH_CGROUP_ROOT: root})?
    seen.remove()
    assert scopes(root)? == [], operation
  }
}

test test_a_relative_cgroup_root_holds_for_a_command_in_another_directory { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("cgroups are Linux-only"); return }
  let base = test.temp_dir(ctx, name: "relative-cgroup-root")?
  let script = fp"{base}/limited.xsh"
  fp"{base}/elsewhere".mkdir()
  script.write(r"""let elsewhere = Path(args[0])
let status = process.run(process.command_argv("true", ["true"], cwd: elsewhere, cpu_max: 80))?
assert status.ok
cd (elsewhere) { run --cpumax=80 true }
""")
  let ran = process.capture(process.command_argv(ctx.xsh_bin, ["xsh", script, fp"{base}/elsewhere"], cwd: base, env: {XSH_CGROUP_ROOT: "scopes"}))?
  assert ran.status.ok, ran.stderr as Str
  assert (fs.children(fp"{base}/scopes")? |> count()) == 0
}

test test_run_cpumax_leaves_no_scope_under_the_cgroup_root { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("--cpumax uses cgroups, which are Linux-only")
    return
  }
  let root = test.temp_dir(ctx, name: "run-cpumax-cgroup")?
  test.expect(ctx, "run --cpumax=80 true\n", status: 0, env: {XSH_CGROUP_ROOT: root})?
  assert (fs.children(root)? |> count()) == 0
}

test test_spawn_and_command_plan_cpumax_leave_no_scope { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-cpumax-cgroup")?
  let output = test.expect(
    ctx,
    r"""let first = spawn run --cpumax=80 true ?
let first_status = wait first?
let command = process.command_argv("true", ["true"], cpu_max: 80)
let second = spawn command?
let second_status = wait second?
print ${first_status.ok} ${second_status.ok}
""",
    status: 0,
    env: {XSH_CGROUP_ROOT: root},
  )?
  assert output.stdout == "true true\n"
  assert (fs.children(root)? |> count()) == 0
}

test test_cpu_limit_joins_before_the_program_starts { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("cgroups are Linux-only"); return }
  let root = test.temp_dir(ctx, name: "cpu-limit-before-exec")?
  test.expect(ctx, r"""let observed = run.text --cpumax=80 sh -c r"cat $XSH_CGROUP_ROOT/*/cgroup.procs"
assert observed == "0", observed
""", status: 0, env: {XSH_CGROUP_ROOT: root})?
  assert (fs.children(root)? |> count()) == 0
}

test test_cpu_limit_rejects_an_explicit_cgroup { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("cgroups are Linux-only"); return }
  let root = test.temp_dir(ctx, name: "cpu-limit-conflict")?
  let marker = fp"{root}/started"
  let procs = fp"{root}/cgroup.procs"
  procs.write("")
  test.expect(ctx, r"""let marker = Path(args[0])
let command = process.command_argv("touch", ["touch", marker], cpu_max: 80)
let placed = process.with_cgroup(command, marker.parent())
assert process.run(placed) is Err(_)
assert ! marker.exists()?
""", status: 0, args: [marker], env: {XSH_CGROUP_ROOT: root})?
  procs.remove()
  assert (fs.children(root)? |> count()) == 0
}

test test_unix_spawn_rejects_an_unowned_cpu_limit { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("cgroups are Linux-only"); return }
  let root = test.temp_dir(ctx, name: "unix-cpu-limit")?
  test.expect(ctx, r"""let limited = process.command_argv("true", ["true"], cpu_max: 80)
let plain = process.command_argv("true", ["true"])
assert unix.spawn_process_group(limited) is Err(_)
let log = Path(args[0])
assert unix.spawn_process_group_log(limited, log) is Err(_)
assert ! log.parent().exists()?
assert unix.spawn_logged_process_group(limited, plain) is Err(_)
assert unix.spawn_logged_process_group(plain, limited) is Err(_)
""", status: 0, args: [fp"{root}/logs/stdout"], env: {XSH_CGROUP_ROOT: root})?
  assert (fs.children(root)? |> count()) == 0
}
