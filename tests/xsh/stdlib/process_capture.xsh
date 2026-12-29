pure shell(script: Str) -> Command { process.command_argv("sh", ["sh", "-c", script]) }

proc on_linux() [env, error] -> Result[Bool] { Ok(system.uname()?.sysname == "Linux") }

# Whether a process still runs. A zombie does not.
proc runs(pid: Int) [process] -> Bool { process.stats(pid) is Ok(_) and process.kill(pid, signal: "0") is Ok(_) }

test test_capture_returns_status_and_exact_bytes_of_a_plan { |ctx|
  let root = test.temp_dir(ctx, name: "capture-plan")?
  let script = r"""printf 'out\377\n'; printf "$KEPT:${HOME-none}:$(pwd -P)" >&2; cat; exit 7"""
  let plan = process.command_argv(
    "sh", ["sh", "-c", script], root, {PATH: env.get("PATH")?, KEPT: "yes"}, b"in\xfe", env_clear: true,
  )
  let output = process.capture(plan)?
  assert output.status.exited_with(7)
  assert output.stdout == b"out\xff\nin\xfe"
  assert output.stderr == bytes.from_text(f"yes:none:{root.resolve()?}")
}

test test_capture_with_a_cleared_environment_hides_an_inherited_git_dir {
  let argv = ["sh", "-c", r"""printf '%s:%s:' "${GIT_DIR-unset}" "$LC_ALL"; cat"""]
  let variables: Map[Bytes] = {PATH: bytes.from_text(env.get("PATH")?), LC_ALL: b"C"}
  let outputs = env ({GIT_DIR: "/elsewhere"}) {
    let inherited = process.capture(process.command_argv("sh", argv, env: variables, stdin: b"\xffin", timeout: 20s))?
    let cleared = process.capture(process.command_argv("sh", argv, env: variables, stdin: b"\xffin", timeout: 20s, env_clear: true))?
    [inherited.stdout, cleared.stdout]
  }?
  assert outputs == [b"/elsewhere:C:\xffin", b"unset:C:\xffin"]
}

test test_capture_applies_the_accept_policy_and_file_redirections_of_a_plan { |ctx|
  let root = test.temp_dir(ctx, name: "capture-policy")?
  let kept = fp"{root}/out"
  let accepted = process.capture(process.command_argv("sh", ["sh", "-c", "exit 3"], accept: [3]))?
  assert accepted.status.exited_with(3)
  let refused = process.capture(process.command_argv("sh", ["sh", "-c", "exit 4"], accept: [3]))
  assert refused is Err(ProcessError.UnexpectedExit {..})
  let written = process.capture(process.command_argv("sh", ["sh", "-c", "echo a; echo b >&2"], stdout: kept))?
  assert written.stdout == b"" and written.stderr == b"b\n"
  assert kept.read_text()? == "a\n"
  assert process.capture(process.command_argv("xsh-no-such-program", ["x"])) is Err(ProcessError.NotFound {..})
}

test test_capture_bounds_each_stream_separately {
  let both = process.capture(shell("head -c 1000 /dev/zero; head -c 1000 /dev/zero >&2"), max_output: 1000)?
  assert both.stdout.len() == 1000 and both.stderr.len() == 1000
  for script in ["head -c 1001 /dev/zero", "head -c 1001 /dev/zero >&2"] {
    assert process.capture(shell(script), max_output: 1000) is Err(ProcessError.CaptureLimit {..}), script
  }
  assert process.capture(shell("true"), max_output: 0)?.stdout == b""
  assert process.capture(shell("echo"), max_output: 0) is Err(ProcessError.CaptureLimit {..})
  assert process.capture(shell("true"), max_output: -1) is Err(ProcessError.Spawn {..})
}

test test_capture_limit_defaults_to_16_mib_and_can_be_raised {
  let full = "head -c 16777216 /dev/zero"
  let over = "head -c 16777217 /dev/zero"
  assert process.capture(shell(full))?.stdout.len() == 16777216
  assert process.capture(shell(over)) is Err(ProcessError.CaptureLimit {..})
  assert process.capture(shell(over), max_output: 16777217)?.stdout.len() == 16777217
}

test test_capture_over_the_limit_kills_the_group_and_reaps_the_child { |ctx|
  let root = test.temp_dir(ctx, name: "capture-overflow")?
  let pids = fp"{root}/pids"
  for flood in ["cat /dev/zero", "head -c 2000 /dev/zero; exit 0"] {
    let script = r"""sleep 60 >/dev/null 2>&1 & echo $! >"$1"; echo $$ >>"$1"; """ + flood
    let plan = process.command_argv("sh", ["sh", "-c", script, "sh", pids])
    let outcome = within 20s { process.capture(plan, max_output: 1000) }?
    assert outcome is Err(ProcessError.CaptureLimit {..}), flood
    let started = [line as Int for line in pids.read_lines()?]
    assert started.len() == 2
    within 5s {
      while (started |> any(runs)) { time.sleep(2ms) }
    }
  }
}

test test_capture_ends_at_deadlines_and_kills_the_group { |ctx|
  let root = test.temp_dir(ctx, name: "capture-deadline")?
  let pids = fp"{root}/pids"
  let script = "sleep 60 & echo $! >\"$1\"; echo $$ >>\"$1\"; wait"
  let argv = [p"sh", p"-c", fp"{script}", p"sh", pids]
  let timed = process.capture(process.command_argv("sh", argv, timeout: 500ms))
  assert timed is Err(ProcessError.Timeout {..})
  let first = pids.read_text()?
  let scoped = within 500ms {
    let _ = process.capture(process.command_argv("sh", argv))
    0
  }
  assert scoped is Err(is Timeout)
  let started = [line as Int for line in (first + pids.read_text()?).lines()]
  assert started.len() == 4
  within 5s {
    while (started |> any(runs)) { time.sleep(2ms) }
  }
}

type Launch = {code: Int?, stdout: Str, stderr: Str}

proc launched(xsh_bin: Path, root: Path, source: Str, signal: Str) [fs, process, error, time, env] -> Result[Launch, Error] {
  root.mkdir()
  let ready = fp"{root}/ready"
  let script = fp"{root}/launch.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  fs.mkfifo(fp"{root}/pipe", 0o600)
  script.write("let ready = Path(args[0])\nlet fifo = Path(args[1])\n" + source)
  let launcher = spawn process.command_argv(
    xsh_bin, [xsh_bin, script, ready, fp"{root}/pipe"], root, {}, b"", stdout, stderr,
  )?
  defer {
    if let Ok(_) = process.kill(launcher.pid, signal: "0") {
      launcher.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  if signal != "" {
    within 10s {
      while ! ready.exists() { time.sleep(2ms) }
    }
    time.sleep(50ms)
    process.kill(launcher.pid, signal:)
  }
  let finished = process.wait_timeout([launcher], 10s)?
  let code = if let child = finished { child.status.shell_code()? } else { null }
  Ok({code, stdout: stdout.read_text()?, stderr: stderr.read_text()?})
}

test test_capture_ends_on_signals_hooks_and_failed_siblings { |ctx|
  let root = test.temp_dir(ctx, name: "capture-signal")?
  let linux = on_linux()?
  let busy = "process.capture(process.command_argv(\"sh\", [\"sh\", \"-c\", \"echo x >\\\"$1\\\"; sleep 60\", \"sh\", ready.display()]))"
  let waits = "process.capture(process.command_argv(\"cat\", [\"cat\"], stdin: fifo))"
  for body in if linux { [busy, waits] } else { [busy] } {
    let announce = if body == waits { "ready.write(\"x\")\n" } else { "" }
    let name = f"{body.byte_len()}"
    let hooked = launched(ctx.xsh_bin, fp"{root}/hook-{name}", f"""
on TERM [io] {{
  print "hook"
  exit 7
}}
{announce}let result = {body}
print "after"
""", "TERM")?
    assert hooked == {code: 7, stdout: "hook\n", stderr: ""}, f"{body}: {hooked.stdout}{hooked.stderr}"
    for signal in ["TERM", "INT"] {
      let plain = launched(ctx.xsh_bin, fp"{root}/{signal}-{name}", f"""
defer {{ print "cleanup" }}
{announce}let result = {body}
print "after"
""", signal)?
      assert plain.code == 3 and plain.stdout == "cleanup\n", f"{signal} {body}: {plain.stdout}{plain.stderr}"
    }
    let sibling = launched(ctx.xsh_bin, fp"{root}/sibling-{name}", f"""
proc work(index: Int, ready: Path, fifo: Path) [process, error, time, fs, env] -> Result[Int, Error] {{
  if index == 0 {{
    time.sleep(100ms)
    fail "sibling"
  }}
  let _ = {body}
  Ok(index)
}}
let _ = [0, 1] |> par-map(jobs: 2) {{ |index| work(index, ready, fifo)? }} |> collect()
print "after"
""", "")?
    assert sibling.code == 3 and sibling.stdout == "" and "sibling" in sibling.stderr, f"{body}: {sibling.stdout}{sibling.stderr}"
  }
}

test test_capture_address_space_limits_only_the_child {
  if ! on_linux() { test.skip("requires Linux RLIMIT_AS") }
  let before = process.rlimit("as")?
  let limit = 256MiB
  let seen = process.capture(shell("ulimit -Sv; ulimit -Hv; sh -c 'ulimit -v'"), address_space: limit)?
  assert seen.stdout == b"262144\n262144\n262144\n"
  let grow = shell("dd if=/dev/zero of=/dev/null bs=300000000 count=1 2>/dev/null")
  assert process.capture(grow)?.status.ok
  assert ! process.capture(grow, address_space: limit)?.status.ok
  assert process.rlimit("as")? == before
  let unlimited = process.capture(shell("ulimit -v"), address_space: null)?
  assert unlimited.stdout == process.capture(shell("ulimit -v"))?.stdout
}

test test_capture_address_space_keeps_a_lower_inherited_bound { |ctx|
  if ! on_linux() { test.skip("requires Linux RLIMIT_AS") }
  let root = test.temp_dir(ctx, name: "capture-inherited")?
  let script = fp"{root}/inner.xsh"
  script.write("let seen = process.capture(process.command_argv(\"sh\", [\"sh\", \"-c\", \"ulimit -Hv\"]), address_space: 1099511627776)?\nprint seen.stdout.utf8()?.trim()\n")
  let output = run.text sh -c "ulimit -v 536870912; exec \"$1\" \"$2\"" sh $ctx.xsh_bin $script
  assert output == "536870912\n"
}

test test_capture_refuses_an_address_space_it_cannot_apply { |ctx|
  let root = test.temp_dir(ctx, name: "capture-refused")?
  let ran = fp"{root}/ran"
  let plan = process.command_argv("touch", ["touch", ran])
  let values = if on_linux() { [0, -1] } else { [0, -1, 1073741824] }
  for address_space in values {
    assert process.capture(plan, address_space:) is Err(ProcessError.Spawn {..}), f"{address_space}"
  }
  assert ! ran.exists()?
}
