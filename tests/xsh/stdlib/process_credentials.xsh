const UID = 12345
const GID = 12346
const GROUPS = [12347, 12348]

type Identity = {uids: List[Str], gids: List[Str], groups: List[Str]}

# The IDs are real, effective, saved and filesystem, as /proc/PID/status lists them.
pure identity(status: Str) -> Identity {
  var found = {uids: [], gids: [], groups: []}
  for line in status.lines() {
    let words = line.words()
    continue when words.is_empty()
    match words[0] {
      "Uid:" => { found.uids = words[1..] }
      "Gid:" => { found.gids = words[1..] }
      "Groups:" => { found.groups = words[1..] }
      else => {}
    }
  }
  found
}

const EXPECTED: Identity = {
  uids: ["12345", "12345", "12345", "12345"],
  gids: ["12346", "12346", "12346", "12346"],
  groups: ["12347", "12348"],
}

proc require_linux_root() [env, process, error] {
  if system.uname()?.sysname != "Linux" or unix.id()?.euid != 0 {
    test.skip("changing a child's identity requires root on Linux")
  }
}

proc own_identity() [fs, error] -> Result[Identity] { Ok(identity(p"/proc/self/status".read_text()?)) }

proc open_dir(ctx: TestContext, name: Str) [fs, error] -> Result[Path] {
  let root = test.temp_dir(ctx, name:)?
  root.chmod(0o777)
  root
}

pure as_other(command: Command) -> Result[Command] {
  process.with_credentials(command, uid: UID, gid: GID, groups: GROUPS)
}

test test_credentials_validate_every_id {
  let plan = process.command_argv("true", ["true"])
  for id in [-1, 4294967295, 4294967296] {
    test.error_kind(process.with_credentials(plan, uid: id, gid: 1, groups: []), "process-credentials")
    test.error_kind(process.with_credentials(plan, uid: 1, gid: id, groups: []), "process-credentials")
    test.error_kind(process.with_credentials(plan, uid: 1, gid: 1, groups: [1, id]), "process-credentials")
  }
}

test test_credentials_never_start_the_program_on_another_host { |ctx|
  if system.uname()?.sysname == "Linux" { test.skip("Linux applies credentials") }
  let marker = test.temp_path(ctx, name: "started")
  let plan = as_other(process.command_argv("touch", ["touch", marker]))?
  assert process.run(plan) is Err(ProcessError.Spawn {..})
  assert process.capture(plan) is Err(ProcessError.Spawn {..})
  assert process.spawn(plan) is Err(_)
  test.error_kind(unix.spawn_process_group(plan), "unix-credentials")
  test.error_kind(unix.exec(plan), "unix-credentials")
  assert ! marker.exists()?
}

test test_credentials_reach_every_owned_launch { |ctx|
  require_linux_root()
  let before = own_identity()?
  let root = open_dir(ctx, "credentials-owned")?
  let plan = as_other(process.command_argv("cat", ["cat", "/proc/self/status"]))?
  assert identity(process.capture(plan)?.stdout.utf8()?) == EXPECTED

  let out = fp"{root}/out"
  let filed = as_other(process.command_argv("cat", ["cat", "/proc/self/status"], stdout: out))?
  assert process.run(filed)?.ok
  assert identity(out.read_text()?) == EXPECTED
  let handle = spawn filed ?
  assert (wait handle)?.ok
  assert identity(out.read_text()?) == EXPECTED

  let duplex = process.spawn_duplex(plan, 20s)?
  let chunks: List[Bytes] = collect {
    while true {
      let chunk = duplex.read_stdout(4096)? ?? b""
      break when chunk.is_empty()
      yield chunk
    }
  }
  let text = bytes.concat(chunks)
  assert (wait duplex)?.ok
  assert identity(text.utf8()?) == EXPECTED
  assert own_identity()? == before
}

const RECORD = r"""cat /proc/self/status >"$1.part"; [ -z "${NOTIFY_FD-}" ] || printf r >&"$NOTIFY_FD"; mv "$1.part" "$1";"""

pure recorder(file: Path) -> Result[Command] {
  as_other(process.command_argv("sh", ["sh", "-c", RECORD, "sh", file]))
}

proc recorded(file: Path) [fs, time, error] -> Result[Identity] {
  wait until file.exists() within 20s every 5ms
  Ok(identity(file.read_text()?))
}

test test_credentials_reach_every_unix_launch { |ctx|
  require_linux_root()
  let before = own_identity()?
  let root = open_dir(ctx, "credentials-unix")?
  let notified = unix.spawn_process_group(recorder(fp"{root}/group")?, notify: true)?
  assert recorded(fp"{root}/group")? == EXPECTED
  assert unix.notify_ready(notified.notify_fd)?
  unix.notify_close(notified.notify_fd)
  assert unix.spawn_process_group(recorder(fp"{root}/session")?, new_session: true)?.new_session
  assert recorded(fp"{root}/session")? == EXPECTED

  let log = fp"{root}/log"
  let _ = unix.spawn_process_group_log(recorder(fp"{root}/logged")?, log)?
  assert recorded(fp"{root}/logged")? == EXPECTED
  assert log.metadata()?.uid == 0

  let logger = process.command_argv("sh", ["sh", "-c", r"""cat /proc/self/status >"$1.part"; cat >/dev/null; mv "$1.part" "$1";""", "sh", fp"{root}/logger"])
  let _ = unix.spawn_logged_process_group(recorder(fp"{root}/piped")?, logger)?
  assert recorded(fp"{root}/piped")? == EXPECTED
  assert recorded(fp"{root}/logger")? == before
  assert own_identity()? == before
}

test test_credentials_reach_exec_and_daemon_start { |ctx|
  require_linux_root()
  let plan = r"""process.with_credentials(process.command_argv("cat", ["cat", "/proc/self/status"]), uid: 12345, gid: 12346, groups: [12347, 12348])?"""
  let replaced = test.expect(ctx, f"unix.exec({plan})?", status: 0)?
  assert identity(replaced.stdout) == EXPECTED
  let replaced_env = test.expect(ctx, "let environment: Map[Str, Str] = {PATH: env.get(\"PATH\")?}\n" + f"unix.exec_env({plan}, environment)?", status: 0)?
  assert identity(replaced_env.stdout) == EXPECTED
  let worker = test.expect(ctx, f"let status = unix.daemon_start({plan}, [\"TERM\"])?\nassert status != null", status: 0)?
  assert identity(worker.stdout) == EXPECTED
}

test test_credentials_combine_with_namespaces_and_a_held_program { |ctx|
  require_linux_root()
  let root = open_dir(ctx, "credentials-combined")?
  let out = fp"{root}/out"
  let plan = as_other(process.command_argv("cat", ["cat", "/proc/self/status"], stdout: out))?
  test.error_kind(linux.run_in_namespaces(plan, unshare: [], uid: 1), "invalid-argument")
  let probe = linux.run_in_namespaces(process.command_argv("true", ["true"]), unshare: ["uts"])
  if probe is Ok(_) {
    assert linux.run_in_namespaces(plan, unshare: ["uts"])?.ok
    assert identity(out.read_text()?) == EXPECTED
  }

  let script = test.temp_file(ctx, name: "status.xsh", contents: bytes.from_text(r"""let status = p"/proc/self/status".read_text()?
print $status"""))?
  with bin = fs.open_root(ctx.xsh_bin.parent)? {
    let held = as_other(bin.command(Path(ctx.xsh_bin.basename()).require(RelPath)?, ["xsh", script], stdout: out)?)?
    assert process.run(held)?.ok
    assert identity(out.read_text()?) == EXPECTED
  }
}

test test_credentials_keep_argv_environment_cwd_and_outcomes { |ctx|
  require_linux_root()
  let root = open_dir(ctx, "credentials-kept")?
  let script = r"""printf '%s|%s|%s|%s' "$1" "$KEPT" "${HOME-none}" "$(pwd -P)"; exit 7"""
  let plan = as_other(process.command_argv(
    "sh", ["sh", "-c", script, "sh", "two words"], root, {PATH: env.get("PATH")?, KEPT: "yes"}, env_clear: true,
  ))?
  let output = process.capture(plan)?
  assert output.status.exited_with(7)
  assert output.stdout.utf8()? == f"two words|yes|none|{root.resolve()?}"
  let killed = process.run(as_other(process.command_argv("sh", ["sh", "-c", "kill -TERM $$"]))?)?
  assert killed.signaled() and killed.signal_number()? == 15
  let refused = as_other(process.command_argv("sh", ["sh", "-c", "exit 4"], accept: [3]))?
  assert process.run(refused) is Err(ProcessError.UnexpectedExit {..})
  assert process.capture(process.with_credentials(process.command_argv("sh", ["sh", "-c", "id -G"]), uid: UID, gid: GID, groups: [])?)?.stdout == b"12346\n"
}

test test_credentials_need_permission_to_execute_the_program { |ctx|
  require_linux_root()
  let root = open_dir(ctx, "credentials-private")?
  let program = fp"{root}/program"
  program.write("#!/bin/sh\n", mode: 0o700)
  let plan = process.command_argv(program, [program])
  assert process.run(plan)?.ok
  assert process.capture(as_other(plan)?) is Err(ProcessError.PermissionDenied {..})
}

# An unprivileged caller cannot take another identity, and must not start the program as itself instead.
test test_a_refused_identity_never_starts_the_program { |ctx|
  require_linux_root()
  let root = open_dir(ctx, "credentials-refused")?
  let marker = fp"{root}/started"
  let script = test.temp_file(ctx, name: "refused.xsh", contents: bytes.from_text(r"""let plan = process.with_credentials(process.command_argv("touch", ["touch", args[0]]), uid: 1, gid: 1, groups: [])?
assert process.run(plan) is Err(ProcessError.Spawn {..})
assert process.capture(plan) is Err(ProcessError.Spawn {..})
let detached = process.spawn(plan)
assert detached is Err(_)
for refused in [unix.spawn_process_group(plan), unix.spawn_process_group_log(plan, Path(args[1]))] {
  assert refused is Err(is PermissionDenied)
  if let Err(error) = refused { assert error.errno == 1 and "child credentials" in error.message }
}
assert unix.exec(plan) is Err(is PermissionDenied)
print "refused"
"""))?
  let caller = as_other(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, marker, fp"{root}/log"]))?
  let output = process.capture(caller)?
  assert output.status.ok, output.stderr.utf8()?
  assert output.stdout == b"refused\n"
  assert ! marker.exists()?
}
