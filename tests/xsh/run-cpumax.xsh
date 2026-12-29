# `--cpumax` and `cpu_max` place the child in a transient cgroup scope below
# `XSH_CGROUP_ROOT`. These tests point that root at an ordinary directory, so
# they need no cgroup privileges, and require the scope to be gone afterwards.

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
