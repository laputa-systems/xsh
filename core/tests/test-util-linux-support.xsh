use support.requires
use support.util_linux as ul
use support.uu

type LockReady = {method: Str, pid: Int, fd: Int, duplicate_fds: List[Int], device: Str, inode: Int, path: Str, lock_id: Int}
type WaiterReady = {method: Str, pid: Int, fd: Int, duplicate_fds: List[Int], device: Str, inode: Int, path: Str, lock_id: Int, owner_pid: Int}

test test_util_linux_private_context_rejects_advertised_misconfiguration {
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  for marker in ["", "0", "true"] {
    env ({XSH_UTIL_LINUX_PRIVATE: marker}) {
      test.error_kind(try { ul.require_private_namespace() }, "AssertionError.Failed")
    }
  }
  for identity in ["", "forged", "ipc:[0]", "ipc:[+1]", "ipc:[01]"] {
    env ({XSH_UTIL_LINUX_PRIVATE: "1", XSH_UTIL_LINUX_PARENT_ipc: identity}) {
      test.error_kind(try { ul.require_private_namespace() }, "AssertionError.Failed")
    }
  }
  let current = p"/proc/self/ns/ipc".readlink()?.display()
  env ({XSH_UTIL_LINUX_PRIVATE: "1", XSH_UTIL_LINUX_PARENT_ipc: current}) {
    test.error_kind(try { ul.require_private_namespace() }, "AssertionError.Failed")
  }
}

test test_util_linux_comparison_rejects_observable_mutants { |_|
  let reference: uu.Ran = uu.Ran(
    util: "lslocks",
    args: ["--raw"],
    status: 0,
    stdout: b"holder=21 blocker=22 inode=101\n",
    stderr: b"",
  )
  assert ul.equal(reference, reference, reference_state: b"owned=101", candidate_state: b"owned=101")
  for mutant in [
    {...reference, stdout: b"holder=21 blocker=22 inode=101 \n"},
    {...reference, stderr: b"warning\n"},
    {...reference, status: 1},
    {...reference, stdout: b"holder=22 blocker=21 inode=101\n"},
    {...reference, stdout: b"holder=21 blocker=22 inode=102\n"},
    {...reference, stdout: b"holder=PID blocker=PID inode=INODE\n"},
  ] {
    assert ! ul.equal(reference, mutant)
  }
  assert ! ul.equal(reference, reference, reference_state: b"owned=101", candidate_state: b"owned=102")
}

test test_util_linux_reference_root_selects_the_staged_layout { |ctx|
  let s = uu.scene(ctx)?
  let root = fp"{s.root}/oracle tree"
  fp"{root}/bin".mkdir()
  fp"{root}/usr/bin".mkdir()
  let paths = [
    {command: "mountpoint", relative: "bin/mountpoint"},
    {command: "namei", relative: "usr/bin/namei"},
    {command: "lsipc", relative: "usr/bin/lsipc"},
    {command: "lslocks", relative: "usr/bin/lslocks"},
    {command: "lsmem", relative: "usr/bin/lsmem"},
  ]
  # A harmless argv probe, not an applet parity oracle.
  let probe = "#!/bin/sh\nprintf 'staged:%s\\n' \"$1\"\n"
  for row in paths {
    fp"{root}/{row.relative}".write(probe, mode: 0o700)
  }
  let decoy = fp"{s.root}/path decoy"
  decoy.mkdir()
  fp"{decoy}/namei".write("#!/bin/sh\nprintf 'PATH decoy\\n'\n", mode: 0o700)
  let real = root.resolve()?
  env ({XSH_UTIL_LINUX_REFERENCE_ROOT: root, PATH: decoy}) {
    for row in paths {
      assert ul.reference_executable(row.command)? == fp"{real}/{row.relative}"
      let selected = ul.reference(s, row.command, ["one operand"])?
      assert selected.status == 0, selected.stderr as Str
      assert selected.stdout == b"staged:one operand\n"
      assert selected.stderr == b""
    }
  }
}

proc require_bad_reference_root(root: Path, message: Str) [fs, env, error] {
  env ({XSH_UTIL_LINUX_REFERENCE_ROOT: root}) {
    if let Err(failure) = ul.reference_executable("lsipc") {
      assert message in failure.message, failure.message
    } else {
      assert false, "invalid configured reference root was accepted"
    }
  }
}

test test_util_linux_reference_root_rejects_missing_and_bad_inputs { |ctx|
  let root = test.temp_dir(ctx, name: "reference-inputs")?
  require_bad_reference_root(p"", "must be an absolute oracle directory")
  require_bad_reference_root(p"relative", "must be an absolute oracle directory")
  require_bad_reference_root(p"/", "must name a separate oracle directory")
  require_bad_reference_root(fp"{root}/missing", "does not exist")
  let single = fp"{root}/file"
  single.write(b"")
  require_bad_reference_root(single, "must name a separate oracle directory")
  let decoy = fp"{root}/path decoy"
  decoy.mkdir()
  fp"{decoy}/lsipc".write("#!/bin/sh\nexit 0\n", mode: 0o700)
  env ({PATH: decoy}) {
    require_bad_reference_root(root, "configured util-linux reference is missing: lsipc")
  }
  fp"{root}/usr/bin".mkdir()
  let oracle = fp"{root}/usr/bin/lsipc"
  oracle.write(b"not executable", mode: 0o600)
  require_bad_reference_root(root, "must be a regular executable inside the oracle root: lsipc")
}

test test_util_linux_reference_root_rejects_an_escaping_symlink { |ctx|
  let scene = test.temp_dir(ctx, name: "reference-links")?
  let root = fp"{scene}/oracle"
  let outside = fp"{scene}/outside"
  fp"{root}/usr/bin".mkdir()
  outside.mkdir()
  let external_file = fp"{outside}/lsipc"
  external_file.write("#!/bin/sh\nexit 0\n", mode: 0o700)
  let oracle = fp"{root}/usr/bin/lsipc"
  oracle.symlink(to: external_file)
  require_bad_reference_root(root, "must be a regular executable inside the oracle root: lsipc")
  oracle.remove()
  fp"{root}/usr/bin".remove()
  fp"{root}/usr/bin".symlink(to: outside)
  require_bad_reference_root(root, "must be a regular executable inside the oracle root: lsipc")
}

test test_util_linux_reference_preserves_raw_path_arguments { |ctx|
  requires.raw_filenames(ctx)
  let s = uu.scene(ctx)?
  let operand = uu.at_bytes(s, b"raw-\xff")?
  operand.write("fixture")
  let result = ul.reference_paths(s, "mountpoint", [p"--quiet", operand])?
  assert result.status == 32
  assert result.stdout == b"" and result.stderr == b""
}

test test_util_linux_observation_distinguishes_signal_from_shell_exit { |ctx|
  let s = uu.scene(ctx)?
  uu.mkdir(s, "tests/support")
  fp"{s.ctx.core_dir}/tests/support/uu-launch.xsh".copy(to: uu.at(s, "tests/support/uu-launch.xsh"))
  uu.write(s, "status.xsh", "let environment: Map[Str, Bytes] = {}\nunix.exec_env(process.command_argv(p\"/bin/sh\", [p\"/bin/sh\", p\"-c\", Path(args[0])]), environment)\n")
  let staged: uu.Scene = uu.Scene({...ctx, core_dir: s.root}, s.root)
  let observed_signal = ul.observe_candidate(staged, "status", [p"kill -TERM $$"])?
  let observed_exit = ul.observe_candidate(staged, "status", [p"exit 143"])?
  assert observed_signal.termination == ul.Signaled(15), observed_signal.stderr as Str
  assert observed_exit.termination == ul.Exited(143)
  assert ! ul.observed_equal(observed_signal, {...observed_signal, termination: observed_exit.termination})
}

proc outer_runner(ctx: TestContext, root: Path, command: List[Str]) [env, process] -> Command {
  let keeper = fp"{ctx.core_dir}/tests/fixtures/util-linux/contexts/identity_keeper.xsh"
  let argv = [ctx.xsh_bin.display(), keeper.display(), "outer", "--"].extend(command)
  process.command_argv(argv[0], argv, root, {TMPDIR: root}, b"", fp"{root}/runner.out", fp"{root}/runner.err", timeout: 30s)
}

test test_util_linux_outer_runner_exports_its_holder_and_returns_the_command_status { |ctx|
  requires.linux_kernel("the outer runner's holder is read from /proc/locks")
  let root = test.temp_dir(ctx, name: "outer-runner")?
  let report = fp"{root}/report"
  let probe = "printf '%s\\n' \"$XSH_UTIL_LINUX_OUTSIDE_PID\" \"$XSH_UTIL_LINUX_OUTSIDE_LOCK_PATH\" \"$XSH_UTIL_LINUX_OUTSIDE_DEV\" \"$XSH_UTIL_LINUX_OUTSIDE_INO\" >\"$1\"; stat -c '%d %i' \"$XSH_UTIL_LINUX_OUTSIDE_LOCK_PATH\" >>\"$1\"; grep -c \"FLOCK  *ADVISORY  *WRITE $XSH_UTIL_LINUX_OUTSIDE_PID [0-9a-f]*:[0-9a-f]*:$XSH_UTIL_LINUX_OUTSIDE_INO \" /proc/locks >>\"$1\"; exit 4"
  let status = process.run(outer_runner(ctx, root, ["/bin/sh", "-c", probe, "probe", report.display()]))?
  assert status.exited_with(4), fp"{root}/runner.err".read_text()?
  let lines = report.read_lines()?
  assert lines.len() == 6, lines.join("\n")
  let holder = fp"{lines[1]}"
  assert holder.parent() == root and holder.name().starts_with("util-linux-outside-")
  assert lines[4] == f"{lines[2]} {lines[3]}", "exported device and inode name the lock file"
  assert lines[5] == "1", "the exported pid holds an exclusive flock on the exported inode"
  assert ! holder.exists()?, "the runner removes its lock file"
  let signaled = process.run(outer_runner(ctx, root, ["/bin/sh", "-c", "kill -TERM $$"]))?
  assert signaled.exited_with(143)
}

test test_util_linux_outer_runner_stops_its_command_group_on_termination { |ctx|
  requires.linux_kernel("the outer runner's process group is observed through /proc")
  let root = test.temp_dir(ctx, name: "outer-runner-stop")?
  let started = fp"{root}/started"
  let runner = spawn outer_runner(ctx, root, ["/bin/sh", "-c", "echo $$ >\"$1.partial\"; mv \"$1.partial\" \"$1\"; exec sleep 30", "child", started.display()])?
  defer runner.cancel(signal: "KILL", kill_after: 0ms)
  let deadline = time.now() + 10000
  while ! started.exists() {
    assert time.now() < deadline, "the command did not start"
    time.sleep(20ms)
  }
  let child = started.read_text()?.trim() as Int
  assert fp"/proc/{child}".exists()?
  process.kill(runner.pid, signal: "TERM")
  let status = wait runner?
  assert status.exited_with(143), fp"{root}/runner.err".read_text()?
  assert ! fp"/proc/{child}".exists()?, "the command outlived its runner"
  assert [entry for entry in fs.children(root)? if entry.name.starts_with("util-linux-outside-")].is_empty()
}

test test_util_linux_private_namespace_and_unprivileged_identity { |ctx|
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  s.root.chmod(0o755)
  uu.mkdir(s, "tests/support")
  fp"{s.ctx.core_dir}/tests/support/uu-launch.xsh".copy(to: uu.at(s, "tests/support/uu-launch.xsh"))
  uu.write(s, "identity.xsh", "let lines = p\"/proc/self/status\".read_text()?.split(\"\\n\")\nfor line in lines { if line.starts_with(\"Uid:\") or line.starts_with(\"CapEff:\") { print $line } }\n")
  let staged: uu.Scene = uu.Scene({...ctx, core_dir: s.root}, s.root)
  for uid in [10001, 10002] {
    let result = ul.candidate_as_user(staged, "identity", [], uid:)?
    uu.succeeds(result)
    uu.stdout_is(result, f"Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nCapEff:\t0000000000000000\n")
  }
}

test test_util_linux_lock_fixture_preserves_kernel_holder_identity { |ctx|
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let script = fp"{ctx.core_dir}/tests/fixtures/util-linux/locks/keeper.py"
  for method in ["flock-ex", "posix--w", "ofd--w", "lease-w"] {
    let target = uu.at(s, method)
    let keeper = ul.start_keeper(s, script, ["hold", method, target.display(), "none"])?
    defer ul.stop_keeper(keeper)
    let held = json.decode(keeper.ready)?.require(LockReady)?
    let metadata = fs.stat(target)?
    assert metadata.ino == held.inode
    let descriptors = [entry for entry in linux.open_files(held.pid)? if entry.dev == metadata.dev and entry.inode == held.inode]
    assert ! descriptors.is_empty()
    let reference = ul.reference(s, "lslocks", ["--pid", f"{held.pid}", "--raw", "--noheadings", "--output", "PID,INODE,TYPE,PATH"])?
    uu.succeeds(reference)
    uu.stdout_contains(reference, f"{held.pid} {held.inode} ")
    uu.stdout_contains(reference, target.display())
    ul.keeper_send(keeper, "DONE")
    ul.finish_keeper(keeper)
  }
}

test test_util_linux_rooted_memory_reference_cannot_use_host_sysfs { |ctx|
  let s = uu.scene(ctx)?
  let root = fs.tempdir()?
  root.mkdir(p"sys/devices/system/memory/memory0", parents: true)
  root.write(p"sys/devices/system/memory/block_size_bytes", "10000000\n")
  root.write(p"sys/devices/system/memory/memory0/state", "online\n")
  root.write(p"sys/devices/system/memory/memory0/removable", "1\n")
  root.write(p"sys/devices/system/memory/memory0/valid_zones", "Normal\n")
  assert root.read_text(p"sys/devices/system/memory/block_size_bytes")? == "10000000\n"
  let reference = ul.reference(s, "lsmem", ["--sysroot", root.host_path()?.display(), "--raw", "--noheadings", "--bytes", "--output", "BLOCK,SIZE,STATE", "--summary=never"])?
  uu.succeeds(reference)
  uu.stdout_is(reference, "0 268435456 online\n")
  root.remove(p"sys/devices/system/memory/block_size_bytes")
  let missing = ul.reference(s, "lsmem", ["--sysroot", root.host_path()?.display()])?
  uu.fails(missing)
  uu.stdout_is(missing, "")
}

test test_util_linux_blocked_ofd_reference_preserves_kernel_and_holder_ids { |ctx|
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let script = fp"{ctx.core_dir}/tests/fixtures/util-linux/locks/keeper.py"
  let target = uu.at(s, "blocked-ofd")
  let owner = ul.start_keeper(s, script, ["hold", "ofd--w", target.display(), "none"])?
  defer ul.stop_keeper(owner)
  let owner_ready = json.decode(owner.ready)?.require(LockReady)?
  let waiter = ul.start_keeper(s, script, ["wait", "ofd--w", target.display(), f"{owner_ready.pid}"])?
  defer ul.stop_keeper(waiter)
  let waiter_ready = json.decode(waiter.ready)?.require(WaiterReady)?
  assert owner_ready.inode == waiter_ready.inode and owner_ready.pid != waiter_ready.pid
  let reference = ul.reference(s, "lslocks", ["--json", "--output", "PID,TYPE,MODE,BLOCKER,INODE,MAJ:MIN"])?
  uu.succeeds(reference)
  let rows = json.get(json.decode(reference.stdout as Str)?, ["locks"])?.require(List[Any])?
  let blocked = [row for row in rows if json.get(row, ["mode"])?.require(Str)? == "WRITE*"]
  assert blocked.len() == 1, reference.stdout as Str
  assert json.get(blocked[0], ["pid"])?.require(Int)? == -1, reference.stdout as Str
  assert json.get(blocked[0], ["blocker"])?.require(Int)? == owner_ready.pid, reference.stdout as Str
  let selected = ul.reference(s, "lslocks", ["--json", "--pid", f"{waiter_ready.pid}", "--output", "PID,TYPE,MODE,BLOCKER,INODE,MAJ:MIN"])?
  uu.succeeds(selected)
  assert json.get(json.decode(selected.stdout as Str)?, ["locks"])?.require(List[Any])?.is_empty(), selected.stdout as Str
  ul.keeper_send(owner, "DONE")
  ul.finish_keeper(owner)
  ul.finish_keeper(waiter)
}

test test_util_linux_private_bind_reference_observes_same_device_mount { |ctx|
  ul.require_private_namespace()
  let s = uu.scene(ctx)?
  let source = uu.at(s, "source")
  let target = uu.at(s, "target")
  source.mkdir()
  target.mkdir()
  assert fs.stat(source)?.dev == fs.stat(target)?.dev
  run mount --bind $source $target
  defer run umount -- $target
  let reference = ul.reference(s, "mountpoint", ["--quiet", target.display()])?
  uu.succeeds(reference)
  uu.symlink(s, target.display(), "mount-link")
  let nofollow = ul.reference(s, "mountpoint", ["--quiet", "--nofollow", uu.at(s, "mount-link").display()])?
  uu.fails_with_code(nofollow, 32)
}
