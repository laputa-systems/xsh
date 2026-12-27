use support.requires

type Ran = {status: Int, signaled: Bool, stdout: Str, stderr: Str}

proc invoke(ctx: TestContext, args: List[Str], stdin = b"") [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "unshare")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/unshare.xsh"
  let argv = [ctx.xsh_bin.display(), script.display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: "", SHELL: "/bin/sh"}, stdin, out, err, timeout: 20s)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, signaled: status.signaled(), stdout: out.read_text()?, stderr: err.read_text()?})
}

# Skips the calling test when the kernel refuses an unprivileged user
# namespace, which every namespace test below needs.
proc require_user_namespaces(ctx: TestContext) [fs, process, env, error] -> Result[Bool] {
  guard requires.mapped_user_namespace(ctx) else { return false }
  let probe = invoke(ctx, ["-r", "true"])?
  assert probe.status == 0 and probe.stdout == "" and probe.stderr == "", f"unshare -r probe failed ({probe.status}): {probe.stdout}{probe.stderr}"
  true
}

# A child xsh program, so no test depends on which shell the host provides.
proc program(ctx: TestContext, name: Str, source: Str) [fs, error] -> Path {
  test.temp_file(ctx, name:, contents: bytes.from_text(source))?
}

test test_unshare_user_namespace_skip_requires_setup_failure { |ctx|
  requires.linux_kernel("namespaces are Linux-only")
  for unrelated in [error.failure("unshare failed: Operation not permitted"), ProcessError.Spawn("unshare failed: Operation not permitted", null)] {
    assert ! requires.namespace_refused(unrelated), "diagnostic text alone is not a refusal"
  }

  let root = test.temp_dir(ctx, name: "mapped-user-namespace-receipt")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let plan = process.command_argv("true", ["true"], root, {LC_ALL: "C"}, b"", out, err, timeout: 5s)
  let capability = linux.run_in_namespaces(plan, unshare: ["user"], map_root_user: true, propagation: "unchanged")
  match capability {
    Err(failure) => assert requires.mapped_user_namespace_refused(capability), failure.message
    Ok(status) => {
      assert status.exited_with(0)
      assert ! requires.mapped_user_namespace_refused(capability)
    }
  }

  # These are real child failures, irrespective of a wrapper's wording.
  # They must never be mistaken for a namespace setup failure.
  for text in ["unshare: unshare failed: Operation not permitted", "wrapper could not load its applet"] {
    let child = process.command_argv(
      "sh",
      ["sh", "-c", r"""printf '%s\n' "$1" >&2; exit 1""", "sh", text],
      root,
      {LC_ALL: "C"},
      b"",
      out,
      err,
      timeout: 5s,
    )
    let ordinary = process.run(child)
    assert ordinary?.exited_with(1)
    assert err.read_text()? == text + "\n"
    assert ! requires.mapped_user_namespace_refused(ordinary)
    let mapped = linux.run_in_namespaces(child, unshare: ["user"], map_root_user: true, propagation: "unchanged")
    if requires.mapped_user_namespace_refused(capability) {
      assert requires.mapped_user_namespace_refused(mapped)
    } else {
      assert mapped?.exited_with(1)
      assert err.read_text()? == text + "\n"
      assert ! requires.mapped_user_namespace_refused(mapped)
    }
  }

  let invalid = linux.run_in_namespaces(plan, unshare: ["bogus"])
  test.error_kind(invalid, "invalid-argument")
  assert ! requires.mapped_user_namespace_refused(invalid)
}

test test_unshare_map_root_user_makes_the_caller_root { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let probe = program(ctx, "root.xsh", "print unix.id()?.uid\nprint fp\"/proc/self/uid_map\".read_text()?.fields().join(\" \")\nprint fp\"/proc/self/setgroups\".read_text()?.trim()\n")
  let ran = invoke(ctx, ["-r", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  let outer = unix.id()?.uid
  assert ran.stdout == f"0\n0 {outer} 1\ndeny\n", ran.stdout
}

test test_unshare_user_namespace_without_a_map_has_the_overflow_uid { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let probe = program(ctx, "overflow.xsh", "print unix.id()?.uid\nprint fp\"/proc/self/uid_map\".read_text()?.trim()\nprint fp\"/proc/self/setgroups\".read_text()?.trim()\n")
  let ran = invoke(ctx, ["-U", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  let overflow = fp"/proc/sys/kernel/overflowuid".read_text()?.trim()
  assert ran.stdout == f"{overflow}\n\nallow\n", ran.stdout
}

test test_unshare_creates_the_namespace_each_flag_names { |ctx|
  guard require_user_namespaces(ctx) else { return }
  # -p changes the namespace of children, which the kernel shows as
  # pid_for_children; every other flag here changes the process itself.
  let cases = [
    {flag: "-m", link: "mnt"},
    {flag: "-u", link: "uts"},
    {flag: "-i", link: "ipc"},
    {flag: "-n", link: "net"},
    {flag: "-C", link: "cgroup"},
    {flag: "-p -f", link: "pid_for_children"},
  ]
  for entry in cases {
    let here = fp"/proc/self/ns/{entry.link}".readlink()?
    let probe = program(ctx, f"link-{entry.link}.xsh", f"print fp\"/proc/self/ns/{entry.link}\".readlink()?.display()\nprint fp\"/proc/self/ns/user\".readlink()?.display()\n")
    let ran = invoke(ctx, ["-r", @entry.flag.split(" "), ctx.xsh_bin.display(), probe.display()])?
    assert ran.status == 0, f"{entry.flag}: {ran.stderr}"
    let lines = ran.stdout.lines()
    assert lines[0] != here.display(), f"{entry.flag} left {entry.link} unchanged"
    assert lines[1] != p"/proc/self/ns/user".readlink()?.display(), "-r creates a user namespace"
  }
}

pure time_namespace_refused(outcome: Result[Status, Error]) -> Bool {
  if let Err(failure) = outcome {
    return failure is ProcessError.Spawn and failure.errno == 22
  }
  false
}

# Use exactly the mapped user+time tuple before interpreting any child result.
proc probe_time_namespace() [process, error] -> Result[Status, Error] {
  let plan = process.command_argv("true", ["true"])
  linux.run_in_namespaces(plan, unshare: ["user", "time"], map_root_user: true, propagation: "unchanged")
}

test test_unshare_creates_the_time_namespace { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let capability = probe_time_namespace()
  if time_namespace_refused(capability) {
    test.skip("the kernel refuses the mapped time namespace")
    return
  }
  assert capability?.exited_with(0)
  let here = p"/proc/self/ns/time_for_children".readlink()?
  let probe = program(ctx, "time-link.xsh", "print p\"/proc/self/ns/time_for_children\".readlink()?.display()\nprint p\"/proc/self/ns/user\".readlink()?.display()\n")
  let ran = invoke(ctx, ["-r", "-T", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  let lines = ran.stdout.lines()
  assert lines.len() == 2, ran.stdout
  assert lines[0] != here.display(), "-T left the time namespace unchanged"
  assert lines[1] != p"/proc/self/ns/user".readlink()?.display(), "-r creates a user namespace"
}

test test_unshare_time_skip_requires_typed_setup_refusal { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let actual = probe_time_namespace()
  match actual {
    Err(failure) => assert time_namespace_refused(actual), failure.message
    Ok(status) => {
      assert status.exited_with(0)
      assert ! time_namespace_refused(actual)
    }
  }

  let root = test.temp_dir(ctx, name: "time-namespace-child")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let command = process.command_argv("sh", ["sh", "-c", "printf 'unshare failed: Invalid argument\\n' >&2; exit 1"], root, {LC_ALL: "C"}, b"", out, err, timeout: 5s)
  # On a capable host the child runs in the exact same tuple. If the time
  # setup is unavailable, use the mapped user namespace already proven above.
  let namespaces = if time_namespace_refused(actual) { ["user"] } else { ["user", "time"] }
  let child = linux.run_in_namespaces(command, unshare: namespaces, map_root_user: true, propagation: "unchanged")
  assert child?.exited_with(1)
  assert err.read_text()? == "unshare failed: Invalid argument\n"
  assert ! time_namespace_refused(child)

  let invalid = linux.run_in_namespaces(process.command_argv("true", ["true"]), unshare: ["bogus"])
  test.error_kind(invalid, "invalid-argument")
  assert ! time_namespace_refused(invalid)
  let unrelated: Result[Status, Error] = Err(ProcessError.Spawn("unshare failed: Invalid argument", null))
  assert ! time_namespace_refused(unrelated)
  let other_kind: Result[Status, Error] = Err(error.failure("unshare failed: Invalid argument"))
  assert ! time_namespace_refused(other_kind)
}

test test_unshare_leaves_other_namespaces_alone { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let probe = program(ctx, "others.xsh", "print p\"/proc/self/ns/net\".readlink()?.display()\nprint p\"/proc/self/ns/uts\".readlink()?.display()\n")
  let ran = invoke(ctx, ["-r", "-u", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  let lines = ran.stdout.lines()
  assert lines[0] == p"/proc/self/ns/net".readlink()?.display()
  assert lines[1] != p"/proc/self/ns/uts".readlink()?.display()
}

test test_unshare_fork_makes_the_command_the_first_process_of_a_pid_namespace { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let probe = program(ctx, "pid.xsh", "print process.current_pid()?\n")
  let forked = invoke(ctx, ["-r", "-p", "-f", ctx.xsh_bin.display(), probe.display()])?
  assert forked.status == 0, forked.stderr
  assert forked.stdout == "1\n", forked.stdout
  # Without -f the program is not in the new namespace; its children would be.
  let plain = invoke(ctx, ["-r", "-p", "sh", "-c", "echo $$"])?
  assert plain.status == 0, plain.stderr
  assert plain.stdout != "1\n"
}

test test_unshare_relays_the_exit_status_of_the_command { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let exits = program(ctx, "exit.xsh", "exit 7\n")
  assert invoke(ctx, ["-r", ctx.xsh_bin.display(), exits.display()])?.status == 7
  assert invoke(ctx, ["-r", "-f", ctx.xsh_bin.display(), exits.display()])?.status == 7
  assert invoke(ctx, ["-r", "true"])?.status == 0
}

test test_unshare_repeats_a_signal_death_of_the_command { |ctx|
  guard require_user_namespaces(ctx) else { return }
  # With -f the command is a grandchild, so the signal has to be relayed.
  let ran = invoke(ctx, ["-r", "-f", "sh", "-c", "kill -TERM $$"])?
  assert ran.signaled, f"expected a signal death, got status {ran.status}"
  assert ran.status == 143
}

test test_unshare_reports_commands_it_cannot_start { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let missing = invoke(ctx, ["-r", "xsh-no-such-command"])?
  assert missing.status == 127
  assert missing.stderr == "unshare: failed to execute xsh-no-such-command: No such file or directory\n"
  let directory = invoke(ctx, ["-r", "/"])?
  assert directory.status == 126
  assert directory.stderr == "unshare: failed to execute /: Permission denied\n"
}

test test_unshare_rejects_invalid_arguments { |ctx|
  let propagation = invoke(ctx, ["--propagation", "bogus", "true"])?
  assert propagation.status == 1
  assert propagation.stderr == "unshare: unsupported propagation mode: bogus\n"
  let unknown = invoke(ctx, ["-x"])?
  assert unknown.status == 1
  assert unknown.stderr == "unshare: invalid option -- 'x'\nTry 'unshare --help' for more information.\n"
  let persistent = invoke(ctx, ["--uts=/tmp/xsh-never-created", "true"])?
  assert persistent.status == 1
  assert persistent.stderr == "unshare: --uts=/tmp/xsh-never-created: persistent namespace files are not supported\n"
}

test test_unshare_fails_when_the_kernel_refuses { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("unshare needs Linux namespaces")
    return
  }
  if user.current()?.uid == 0 { test.skip("a privileged caller is not refused"); return }
  # A mount namespace needs CAP_SYS_ADMIN unless a user namespace comes with it.
  let ran = invoke(ctx, ["-m", "true"])?
  assert ran.status == 1
  assert ran.stderr == "unshare: unshare failed: Operation not permitted\n"
}

test test_unshare_propagation_marks_the_new_mount_tree { |ctx|
  guard require_user_namespaces(ctx) else { return }
  # The root mount's optional fields name its peer group when it is shared.
  let probe = program(ctx, "propagation.xsh", """for line in fp"/proc/self/mountinfo".read_text()?.lines() {
  let fields = line.split(" ")
  if fields.len() > 6 and fields[4] == "/" {
    let shared = fields[6].starts_with("shared:")
    let word = if shared { "shared" } else { "private" }
    print $word
    break
  }
}
""")
  let private = invoke(ctx, ["-r", "-m", ctx.xsh_bin.display(), probe.display()])?
  assert private.status == 0, private.stderr
  assert private.stdout == "private\n", private.stdout
  let shared = invoke(ctx, ["-r", "-m", "--propagation", "shared", ctx.xsh_bin.display(), probe.display()])?
  assert shared.status == 0, shared.stderr
  assert shared.stdout == "shared\n", shared.stdout
  let explicit = invoke(ctx, ["-r", "-m", "--propagation", "private", ctx.xsh_bin.display(), probe.display()])?
  assert explicit.stdout == "private\n"
}

pure procfs_mount_refused(ran: Ran) -> Bool {
  ! ran.signaled and ran.status == 90 and ran.stdout == "procfs mount refused\n" and ran.stderr == ""
}

# The applet reports mount errors as text. First qualify the same mount in a
# private, forked PID namespace with the typed kernel operation. A later
# applet or child failure is not evidence of an unavailable host capability.
proc require_procfs_mount(ctx: TestContext, target: Path) [fs, process, error] -> Result[Bool] {
  let probe = program(ctx, "procfs-capability.xsh", """
proc mount_probe(target: Path) -> Result[Unit] {
  match linux.mount(b"proc", target, fstype: "proc", options: ["nosuid", "noexec", "nodev"]) {
    Ok(_) => Ok()
    Err(failure) => {
      if failure.errno == 1 {
        print "procfs mount refused"
        exit 90
      }
      Err(failure)
    }
  }
}
mount_probe(fp"{args[0]}")?
""")
  let ran = invoke(ctx, ["-r", "-p", "-f", "-m", ctx.xsh_bin.display(), probe.display(), target.display()])?
  if procfs_mount_refused(ran) {
    test.skip("procfs cannot be mounted in this environment")
    return false
  }
  assert ran.status == 0 and ran.stdout == "" and ran.stderr == "", f"procfs capability probe failed ({ran.status}): {ran.stdout}{ran.stderr}"
  true
}

test test_unshare_mount_proc_skip_requires_typed_receipt { |ctx|
  requires.linux_kernel("namespaces are Linux-only")
  let unrelated = program(ctx, "unrelated.xsh", "proc fail() -> Result[Unit] { Err(error.failure(\"mount /proc failed: Operation not permitted\")) }\nfail()?\n")
  let failed = invoke(ctx, [ctx.xsh_bin.display(), unrelated.display()])?
  assert failed.status == 3 and "mount /proc failed: Operation not permitted" in failed.stderr, failed.stderr
  assert ! procfs_mount_refused(failed)
  let status_only = program(ctx, "status.xsh", "exit 90\n")
  assert ! procfs_mount_refused(invoke(ctx, [ctx.xsh_bin.display(), status_only.display()])?)
  let receipt_only = program(ctx, "receipt.xsh", "print \"procfs mount refused\"\n")
  assert ! procfs_mount_refused(invoke(ctx, [ctx.xsh_bin.display(), receipt_only.display()])?)
}

test test_unshare_mount_proc_shows_the_new_pid_namespace { |ctx|
  guard require_user_namespaces(ctx) else { return }
  guard require_procfs_mount(ctx, p"/proc") else { return }
  let probe = program(ctx, "proc.xsh", "print fp\"/proc/self/stat\".read_text()?.fields()[0]\n")
  let ran = invoke(ctx, ["-r", "-p", "-f", "--mount-proc", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "1\n", ran.stdout
}

test test_unshare_mount_proc_accepts_a_directory { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let dir = test.temp_dir(ctx, name: "procdir")?
  let probe = program(ctx, "procdir.xsh", f"print fp\"{dir}/self/stat\".read_text()?.fields()[0]\n")
  let missing = invoke(ctx, ["-r", "-m", f"--mount-proc={dir}/absent", "true"])?
  assert missing.status == 1
  assert missing.stderr == f"unshare: mount {dir}/absent failed: No such file or directory\n"
  guard require_procfs_mount(ctx, dir) else { return }
  let ran = invoke(ctx, ["-r", "-p", "-f", f"--mount-proc={dir}", ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "1\n", ran.stdout
}

test test_unshare_runs_the_login_shell_without_a_command { |ctx|
  guard require_user_namespaces(ctx) else { return }
  if ! p"/bin/sh".exists() { test.skip("requires /bin/sh"); return }
  let ran = invoke(ctx, ["-r"], b"echo from-shell\n")?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "from-shell\n"
}

test test_unshare_without_namespace_flags_runs_the_command { |ctx|
  requires.linux_kernel("namespaces are Linux-only")
  let probe = program(ctx, "plain.xsh", "print \"ran\"\n")
  let ran = invoke(ctx, [ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "ran\n"
}

test test_unshare_command_arguments_stay_separate { |ctx|
  guard require_user_namespaces(ctx) else { return }
  let probe = program(ctx, "argv.xsh", "proc main(...args: List[Str]) [io] { for word in args { print $word } }\n")
  let ran = invoke(ctx, ["-r", "--", ctx.xsh_bin.display(), probe.display(), "--", "-r", "a b"])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "-r\na b\n", ran.stdout
}

test test_unshare_long_namespace_options_take_no_file { |ctx|
  requires.linux_kernel("namespaces are Linux-only")
  return when !require_user_namespaces(ctx)
  let dir = test.temp_dir(ctx, name: "unshare-wd")?
  let probe = program(ctx, "where.xsh", "print process.current_pid()?\nprint fs.cwd()?\n")?
  let ran = invoke(ctx, ["--user", "--map-root-user", "--fork", "--pid", "--wd", dir.display(), ctx.xsh_bin.display(), probe.display()])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == f"1\n{dir}\n"
  let missing = invoke(ctx, ["-r", "--wd", f"{dir}/absent", "true"])?
  assert missing.status == 1
  assert missing.stderr == f"unshare: cannot chdir to '{dir}/absent': No such file or directory\n"
}
