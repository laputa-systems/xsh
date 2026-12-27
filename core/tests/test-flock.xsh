type AppletRun = {success: Bool, status: Int, stdout: Str, stderr: Str, stdout_bytes: Bytes, stderr_bytes: Bytes}

proc run_flock(ctx: TestContext, argv: List[Str]) -> AppletRun {
  test.run_script(ctx, fp"{ctx.core_dir}/flock.xsh".read_text()?, argv, {XSH_MODULE_PATH: ctx.core_dir}, b"", "flock")?
}

test test_flock_conflict_does_not_run_command_and_releases_on_exit { |ctx|
  let root = test.temp_dir(ctx, name: "flock")?
  let path_value = fp"{root}/lock"
  let marker = fp"{root}/ran"
  let held = fs.lock(path_value)?
  let blocked = run_flock(ctx, ["-n", "-E", "73", "-c", f"printf ran > {marker}", path_value.display()])
  assert blocked.status == 73, blocked.stderr
  assert ! marker.exists()?
  fs.unlock(held)
  let ran = run_flock(ctx, ["-c", f"printf ran > {marker}; exit 9", path_value.display()])
  assert ran.status == 9, ran.stderr
  assert marker.read_text()? == "ran"
  let released = fs.lock(path_value, nonblocking: true)?
  fs.unlock(released)
}

test test_flock_shared_locks_allow_other_readers { |ctx|
  let root = test.temp_dir(ctx, name: "flock-shared")?
  let path_value = fp"{root}/lock"
  let held = fs.lock(path_value, shared: true)?
  defer fs.unlock(held)
  let result = run_flock(ctx, ["-s", "-n", path_value.display(), "/bin/sh", "-c", "exit 4"])
  assert result.status == 4, result.stderr
}


test test_flock_holds_the_lock_while_the_child_runs { |ctx|
  let root = test.temp_dir(ctx, name: "flock-child")?
  let lock_path = fp"{root}/lock"
  let child = fp"{root}/child.xsh"
  child.write("let result = fs.lock(Path(args[0]), nonblocking: true)\nassert result is Err(_)\n")
  let result = run_flock(ctx, [lock_path.display(), ctx.xsh_bin.display(), child.display(), lock_path.display()])
  assert result.success, result.stderr
  let shell_form = run_flock(ctx, [lock_path.display(), "-c", "exit 6"])
  assert shell_form.status == 6, shell_form.stderr
}

test test_flock_gives_up_after_its_time_limit { |ctx|
  let root = test.temp_dir(ctx, name: "flock-timeout")?
  let path_value = fp"{root}/lock"
  let held = fs.lock(path_value)?
  let began = time.monotonic()?
  let late = run_flock(ctx, ["-w", "0.2", "-E", "9", path_value.display(), "true"])
  assert late.status == 9, late.stderr
  assert time.monotonic()? - began >= 200000000
  let said = run_flock(ctx, ["--verbose", "--nonblock", path_value.display(), "true"])
  assert said.status == 1
  assert said.stderr == "flock: failed to get lock\n"
  fs.unlock(held)
  assert run_flock(ctx, ["--timeout", "5", path_value.display(), "true"]).success
  let wrong = run_flock(ctx, ["-w", "soon", path_value.display(), "true"])
  assert wrong.status == 64 and "invalid timeout value: 'soon'" in wrong.stderr, wrong.stderr
}

test test_flock_locks_a_descriptor_that_the_shell_holds { |ctx|
  let root = test.temp_dir(ctx, name: "flock-descriptor")?
  let lock_path = fp"{root}/lock"
  let flock = f"{ctx.xsh_bin} {ctx.core_dir}/flock.xsh"
  let line = f"exec 9>{lock_path}; {flock} 9; echo $?; {flock} -n {lock_path} true; echo $?; {flock} -u 9; {flock} -n {lock_path} true; echo $?; {flock} 77; echo $?"
  let plan = process.command_argv("/bin/sh", ["sh", "-c", line], env: {XSH_MODULE_PATH: ctx.core_dir})
  let done = process.capture(plan)?
  assert done.stdout == b"0\n1\n0\n65\n", done.stderr as Str
}

test test_flock_can_become_the_command_and_can_keep_the_lock_to_itself { |ctx|
  let root = test.temp_dir(ctx, name: "flock-exec")?
  let lock_path = fp"{root}/lock"
  let free = f"{ctx.xsh_bin} {ctx.core_dir}/flock.xsh -n {lock_path} true"
  let became = run_flock(ctx, ["--no-fork", lock_path.display(), "/bin/sh", "-c", f"{free}; echo $?"])
  assert became.stdout == "1\n", became.stderr
  # What the command leaves running holds the lock, unless -o keeps it back.
  assert run_flock(ctx, [lock_path.display(), "-c", "sleep 2 >/dev/null 2>&1 &"]).success
  assert run_flock(ctx, ["-n", lock_path.display(), "true"]).status == 1
  let other = fp"{root}/other"
  assert run_flock(ctx, ["-o", other.display(), "-c", "sleep 2 >/dev/null 2>&1 &"]).success
  assert run_flock(ctx, ["-n", other.display(), "true"]).success
  let missing = run_flock(ctx, [other.display(), "no-such-command"])
  assert missing.status == 69
  assert missing.stderr.ends_with(": failed to execute no-such-command: No such file or directory\n")
}
