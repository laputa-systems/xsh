use formal.scripts.fresh
use formal.scripts.sandbox

proc repository(ctx: TestContext) [fs, error] -> Result[Path] {
  Ok(ctx.file.resolve()?.parent().parent().parent().parent())
}

# Descriptors for a guarded run's output and errors, written to files in `directory`.
type Capture = {output: Path, errors: Path, output_fd: Int, errors_fd: Int}

proc capture(directory: Path) [fs, process, net, error] -> Result[Capture] {
  let output = fp"{directory}/output"
  let errors = fp"{directory}/errors"
  output.write("")
  errors.write("")
  Ok(Capture(output:, errors:, output_fd: unix.open_fd(output, write: true)?, errors_fd: unix.open_fd(errors, write: true)?))
}

proc environment() [env, error] -> Result[Map[Str]] {
  var values: Map[Str] = {}
  for variable in env.list()? { values = values.set(variable.name, variable.value) }
  Ok(values)
}

test test_checker_progress_survives_a_deadline { |ctx|
  let directory = test.temp_dir(ctx)?
  let streams = capture(directory)?
  let status = fresh.run_guarded(["/bin/sh", "-c", "echo 'checker progress'; exec sleep 30"], directory, environment()?, "checker", 1000,
    output: streams.output_fd, errors: streams.errors_fd)?
  assert status == 124
  assert "checker progress" in streams.output.read_text()?
  assert "checker exceeded 1s and was terminated" in streams.errors.read_text()?
}

test test_deadline_covers_output_held_by_descendant_after_leader_exits { |ctx|
  let directory = test.temp_dir(ctx)?
  let streams = capture(directory)?
  let ready = fp"{directory}/ready"
  let stopped = fp"{directory}/stopped"
  let descendant = "trap 'touch \"$2\"; exit 0' TERM; touch \"$1\"; echo 'descendant ready'; sleep 3 & wait"
  let leader = "sh -c \"$1\" descendant \"$2\" \"$3\" & while [ ! -e \"$2\" ]; do sleep 0.01; done"
  let started = time.monotonic()?
  let status = fresh.run_guarded(["/bin/sh", "-c", leader, "leader", descendant, ready.display(), stopped.display()], directory, environment()?,
    "checker", 500, output: streams.output_fd, errors: streams.errors_fd)?
  let elapsed_ms = (time.monotonic()? - started) / 1000000
  assert status == 124
  assert elapsed_ms < 2000, f"{elapsed_ms}ms"
  assert stopped.exists()?
  let output = streams.output.read_text()?
  assert "descendant ready" in output
  assert !("checker passed" in output)
  assert "checker exceeded 0.5s" in streams.errors.read_text()?
}

test test_checker_output_is_written_while_the_checker_runs { |ctx|
  let directory = test.temp_dir(ctx)?
  let streams = capture(directory)?
  # The child exits only once its line has reached the relayed output, so a relay that waited for the
  # child would run into the deadline instead.
  let child = "echo 'first kernel accepted'; until grep -q 'first kernel accepted' \"$1\"; do sleep 0.05; done"
  let status = fresh.run_guarded(["/bin/sh", "-c", child, "child", streams.output.display()], directory, environment()?, "checker", 5000,
    output: streams.output_fd, errors: streams.errors_fd)?
  assert status == 0
  assert streams.output.read_text()? == "first kernel accepted\nchecker passed\n"
}

test test_exit_status_and_start_failures_are_reported {  |ctx|
  let directory = test.temp_dir(ctx)?
  let streams = capture(directory)?
  assert fresh.run_guarded(["/bin/sh", "-c", "exit 17"], directory, environment()?, "build", 5000, output: streams.output_fd, errors: streams.errors_fd)? == 17
  assert fresh.run_guarded(["/bin/sh", "-c", "kill -9 $$"], directory, environment()?, "build", 5000, output: streams.output_fd, errors: streams.errors_fd)? == -9
  assert fresh.run_guarded(["no-such-lake-xyz"], directory, environment()?, "build", 5000, output: streams.output_fd, errors: streams.errors_fd)? == 2
  assert streams.output.read_text()? == ""
  assert streams.errors.read_text()? == "could not start build: [Errno 2] No such file or directory: 'no-such-lake-xyz'\n"
}

test test_child_runs_with_the_address_space_limit { |ctx|
  if system.uname()?.sysname == "Darwin" {
    test.skip("Darwin refuses a finite RLIMIT_AS below the address space a process already maps, so fresh.run_guarded sets none")
    return
  }
  let directory = test.temp_dir(ctx)?
  let streams = capture(directory)?
  let status = fresh.run_guarded(["/bin/sh", "-c", "ulimit -H -v; ulimit -S -v"], directory, environment()?, "limit", 5000,
    output: streams.output_fd, errors: streams.errors_fd)?
  assert status == 0
  assert streams.output.read_text()? == "8388608\n8388608\nlimit passed\n"
}

test test_sandbox_forwards_the_project_worker_limit_to_con_leche {
  let leche = sandbox.sandbox_args(["--ro-bind", "/", "/", "--", "/lean/bin/con-leche", "/work/export"], threads: "3", stack_size_kb: "32768")?
  assert leche == ["--ro-bind", "/", "/", "--tmpfs", "/run", "--setenv", "LEAN_NUM_THREADS", "3", "--setenv", "LEAN_STACK_SIZE_KB", "32768", "--",
    "/lean/bin/con-leche", "--jobs=3", "/work/export"]
  let ron = sandbox.sandbox_args(["--ro-bind", "/", "/", "--", "/lean/bin/con-ron", "/work/export"], threads: "3", stack_size_kb: "32768")?
  assert ron[-3..] == ["/lean/bin/con-ron", "--jobs=1", "/work/export"]
  let other = sandbox.sandbox_args(["--dev", "/dev", "--ro-bind", "/", "/", "--", "/lean/bin/leanchecker", "/work/export"], threads: "3", stack_size_kb: "32768")?
  assert other[..7] == ["--dev", "/dev", "--ro-bind", "/", "/", "--tmpfs", "/run"]
  assert other[-2..] == ["/lean/bin/leanchecker", "/work/export"]
  match sandbox.sandbox_args(["--ro-bind", "/home", "/", "--", "true"], threads: "3", stack_size_kb: "32768") {
    Ok(_) => test.fail("a sandbox without Lake's read-only root mount was accepted")
    Err(failure) => assert failure.message == "expected Lake's read-only root mount"
  }
}

test test_sandbox_adapter_replaces_itself_with_bwrap { |ctx|
  let root = repository(ctx)?
  let directory = test.temp_dir(ctx)?
  let show = fp"{directory}/show-arguments"
  show.write("#!/bin/sh\nprintf '%s\\n' \"$@\"\n", mode: 0o700)
  let wrapper = fp"{directory}/check-sandbox"
  let limits = fresh.LeanLimits(threads: "3", stack_size_kb: "32768")
  wrapper.write(fresh.sandbox_wrapper(ctx.xsh_bin, fp"{root}/formal/scripts/check-sandbox.xsh", show, limits), mode: 0o700)
  let result = run.capture --text $wrapper --ro-bind / / -- /lean/bin/con-leche "it's here"
  assert result.status.ok, result.stderr
  assert result.stdout.lines() == ["--ro-bind", "/", "/", "--tmpfs", "/run", "--setenv", "LEAN_NUM_THREADS", "3", "--setenv", "LEAN_STACK_SIZE_KB",
    "32768", "--", "/lean/bin/con-leche", "--jobs=3", "it's here"]
}

test test_closed_roots_are_the_closed_obligations_of_the_ledger { |ctx|
  assert "Xsh.Proofs.Base.Num.numeric_semantics" in fresh.closed_roots(fp"{repository(ctx)?}/formal/coverage.json".read_text()?)?
  let mixed = r"""{"universal_theorems": [{"status": "closed", "declaration": "A"}, {"status": "open"}, {"status": "closed", "declaration": "B"}]}"""
  assert fresh.closed_roots(mixed)? == ["A", "B"]
  for broken in [r"""{"universal_theorems": [{"status": "open"}]}""", r"""{"universal_theorems": [{"status": "closed"}]}"""] {
    assert fresh.closed_roots(broken) is Err(_), broken
  }
}

type Checked = {status: Status, stdout: Str, stderr: Str, copy: Path, calls: List[Str]}

# Run the checker in a small repository with its own copy, so the run changes no file of this one. The fake
# `lake` logs each call and exits 17 at the call whose arguments start with `failing`.
proc check_with_fake_lake(ctx: TestContext, failing: Str) [fs, process, net, env, error] -> Result[Checked] {
  let root = repository(ctx)?
  let directory = test.temp_dir(ctx)?
  let copy = fp"{directory}/repository"
  fp"{copy}/formal/scripts".mkdir()
  for script in ["check-fresh.xsh", "fresh.xsh", "sandbox.xsh", "check-sandbox.xsh"] {
    let _ = fs.copy_file(fp"{root}/formal/scripts/{script}", fp"{copy}/formal/scripts/{script}")?
  }
  for file in ["lakefile.toml", "lean-toolchain", "coverage.json"] { let _ = fs.copy_file(fp"{root}/formal/{file}", fp"{copy}/formal/{file}")? }
  fp"{copy}/formal/Xsh.lean".write("theorem t : True := trivial\n")
  run git init -q $copy
  let tools = fp"{directory}/tools"
  tools.mkdir()
  let log = fp"{directory}/lake.log"
  let lake = fp"{tools}/lake"
  lake.write("#!/bin/sh\n[ \"$MALLOC_ARENA_MAX\" = \"$LEAN_NUM_THREADS\" ] || exit 99\ncase \"$TMPDIR\" in \"$PWD\"|\"$PWD\"/*) ;; *) exit 98 ;; esac\n[ -x \"$COMPARATOR_BWRAP\" ] || exit 97\necho incomplete > \"$TMPDIR/interrupted-export\"\nshift\necho \"$PWD $LEAN_ABORT_ON_PANIC|$*|$(ls formal)|$(cat closed-roots.ndjson 2>/dev/null)\" >> \"$FAKE_LAKE_LOG\"\ncase \"$*\" in \"$FAKE_LAKE_FAILS\"*) exit 17 ;; \"env leanexport\"*) echo exported ;; esac\n", mode: 0o700)
  let bwrap = fp"{tools}/bwrap"
  bwrap.write("#!/bin/sh\nexit 1\n", mode: 0o700)
  let search = env.get_or("PATH", "/usr/bin:/bin")?
  let result = run.capture --text /usr/bin/env f"PATH={tools}:{search}" f"FAKE_LAKE_LOG={log}" f"FAKE_LAKE_FAILS={failing}" $ctx.xsh_bin fp"{copy}/formal/scripts/check-fresh.xsh"
  Ok(Checked(status: result.status, stdout: result.stdout, stderr: result.stderr, copy:, calls: log.read_lines()?))
}

test test_failed_build_stops_check_and_removes_its_scratch { |ctx|
  let result = check_with_fake_lake(ctx, "build")?
  assert result.status.exited_with(17), result.stderr
  assert result.stdout == "" and result.stderr == ""
  assert result.calls.len() == 1
  let workspace = result.calls[0].split(" ")[0]
  assert result.calls[0] == f"{workspace} |build|Xsh.lean|"
  assert workspace.starts_with(f"{result.copy.resolve()?}/.work/tmp/")
  assert !fp"{workspace}".exists()?
  assert ".work/" in fp"{result.copy}/.git/info/exclude".read_lines()?
}

test test_closed_roots_and_the_whole_root_are_rechecked_after_the_build { |ctx|
  let roots = fresh.closed_roots(fp"{repository(ctx)?}/formal/coverage.json".read_text()?)?
  let result = check_with_fake_lake(ctx, "no call")?
  assert result.status.ok, result.stderr
  let workspace = result.calls[0].split(" ")[0]
  let expected = [
    f"{workspace} |build|Xsh.lean|",
    # The export aborts on a panic, which is how leanexport reports a root it does not find.
    f"{workspace} 1|env leanexport Xsh -- {roots.join(" ")}|Xsh.lean|",
    f"{workspace} |check --paranoid --from-export={workspace}/closed-roots.ndjson|Xsh.lean|exported",
    f"{workspace} |env leanchecker --fresh Xsh|Xsh.lean|exported",
  ]
  assert result.calls == expected
  for step in range(1, expected.len()) {
    let failing = expected[step].split("|")[1].split(" ")[..2].join(" ")
    let stopped = check_with_fake_lake(ctx, failing)?
    assert stopped.status.exited_with(17), failing
    assert stopped.calls.len() == step + 1, failing
  }
}

test test_workspace_keeps_proof_sources_and_targets_inside_sandbox { |ctx|
  let root = repository(ctx)?
  let formal = fp"{root}/formal"
  let workspace = test.temp_dir(ctx)?
  fresh.prepare_workspace(formal, workspace)
  let original = toml.decode(fp"{formal}/lakefile.toml".read_text()?)?
  let staged = toml.decode(fp"{workspace}/lakefile.toml".read_text()?)?
  for field in ["name", "defaultTargets", "moreLeanArgs", "lean_lib"] {
    assert json.encode(original.require(Record)?.get(field) ?? null)? == json.encode(staged.require(Record)?.get(field) ?? null)?, field
  }
  for field in ["srcDir", "buildDir", "packagesDir"] {
    let value = staged.require(Record)?.get(field)?.require(Str)?
    assert !value.starts_with("/") and !(".." in value.split("/")), field
  }
  let sources = fp"{workspace}/{staged.require(Record)?.get("srcDir")?.require(Str)?}"
  let expected = [entry.path.relative_to(formal).display() for entry in fs.walk(formal, gitignore: false, stat: false, hidden: true)?
    if entry.name.ends_with(".lean") and entry.path.relative_to(formal).display().split("/")[0] != "scripts"] |> sort |> collect
  let actual = [entry.path.relative_to(sources).display() for entry in fs.walk(sources, gitignore: false, stat: false, hidden: true)?
    if entry.name.ends_with(".lean")] |> sort |> collect
  assert expected == actual
  assert !expected.is_empty()
  for relative in expected {
    assert fp"{formal}/{relative}".read_bytes()? == fp"{sources}/{relative}".read_bytes()?, relative
  }
  assert fp"{formal}/lean-toolchain".read_bytes()? == fp"{workspace}/lean-toolchain".read_bytes()?
  for adapter in ["check-sandbox.xsh", "sandbox.xsh"] {
    assert fp"{formal}/scripts/{adapter}".read_bytes()? == fp"{workspace}/{adapter}".read_bytes()?
    assert fs.stat(fp"{formal}/scripts/{adapter}")?.ino != fs.stat(fp"{workspace}/{adapter}")?.ino
  }
}

test test_real_sandbox_preserves_read_only_sources_and_hides_home { |ctx|
  let bwrap = if let Ok(found) = process.which("bwrap") {
    found
  } else {
    test.skip("bubblewrap is unavailable")
    return
  }
  let root = repository(ctx)?
  let workspace = test.temp_dir(ctx)?
  let source = fp"{workspace}/source"
  source.write("proof\n")
  let home = fp"{workspace}/home"
  home.mkdir()
  fp"{home}/sandbox-marker".write("visible before masking\n")
  let probe = "IFS= read -r contents < \"$1\"\ntest \"$contents\" = proof\ntest ! -e \"$2\"\ntest -d /run/user\ntest \"$LEAN_NUM_THREADS\" = 3\ntest \"$LEAN_STACK_SIZE_KB\" = 32768\nif (: >> \"$1\") 2>/dev/null; then\n  echo \"sandbox source opened for writing\" >&2\n  exit 1\nfi\n"
  let args = [
    "--ro-bind", "/", "/", "--ro-bind", home.display(), "/home", "--tmpfs", "/home", "--tmpfs", "/root", "--tmpfs", "/run/user", "--tmpfs", "/tmp", "--dev", "/dev", "--proc", "/proc",
    "--clearenv", "--ro-bind", workspace.display(), workspace.display(), "--unshare-all", "--die-with-parent", "--chdir", workspace.display(), "--",
    "/bin/sh", "-eu", "-c", probe, "sandbox-check", source.display(), "/home/sandbox-marker",
  ]
  let result = run.capture --text --timeout=10s /usr/bin/env -i $ctx.xsh_bin fp"{root}/formal/scripts/check-sandbox.xsh" -- $bwrap 3 32768 @args
  assert result.status.ok, result.stderr
}
