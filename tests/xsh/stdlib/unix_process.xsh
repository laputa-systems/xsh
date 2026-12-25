test test_unix_cpu_features_are_named {
  let known = ["avx512", "avx2", "avx", "vpclmulqdq", "pclmul", "sse2", "asimd", "vmull"]
  let features = unix.cpu_features()
  for feature in features { assert feature in known }
  if "avx512" in features or "avx2" in features { assert "avx" in features }
  if "asimd" in features {
    assert ! ("avx" in features) and ! ("vpclmulqdq" in features)
  }
}

# Busybox, Alpine's /bin/sh, selects its applet from argv[0], so the probe is xsh reading its own argv[0] from the process table.
proc argv0_probe(ctx: TestContext) [fs, error] -> Result[Path] {
  test.temp_file(ctx, name: "argv0-probe.xsh", contents: bytes.from_text(r"""proc main(...argv: List[Str]) [fs, io, process, error] {
  if argv.len() > 0 and argv[0] == "--stdin" { io.write_stdout(io.stdin_text()?) }
  io.write_stdout((process.threads(process.current_pid()?)? |> collect())[0].argv0)
  if argv.len() > 0 and argv[0] != "--stdin" {
    io.flush_stdout()?
    Path(argv[0]).write("")?
  }
}
"""))
}

test test_unix_exec_preserves_the_command_name_from_path { |ctx|
  let bin = test.temp_dir(ctx, name: "unix-exec-path-name")?
  fp"{bin}/argv0-probe".symlink(to: ctx.xsh_bin)
  let result = test.expect(ctx, r"""proc main(...argv: List[Str]) [process, error] {
  unix.exec(process.command_argv("argv0-probe", ["argv0-probe", Path(argv[0])]))?
}
""", status: 0, args: [argv0_probe(ctx)?], env: {PATH: bin})?
  assert result.stdout == "argv0-probe"
}

test test_unix_exec_and_spawn_give_the_child_the_plan_argv0 { |ctx|
  let probe = argv0_probe(ctx)?
  let replaced = test.expect(ctx, r"""proc main(...argv: List[Str]) [process, error] {
  unix.exec(process.command_argv(Path(argv[0]), ["argv0-probe", Path(argv[1])]))?
}
""", status: 0, args: [ctx.xsh_bin, probe])?
  assert replaced.stdout == "argv0-probe"
  let replaced_env = test.expect(ctx, r"""proc main(...argv: List[Str]) [process, error] {
  let environment: Map[Str, Str] = {}
  unix.exec_env(process.command_argv(Path(argv[0]), ["argv0-probe", Path(argv[1])]), environment)?
}
""", status: 0, args: [ctx.xsh_bin, probe])?
  assert replaced_env.stdout == "argv0-probe"

  let root = test.temp_dir(ctx, name: "unix-spawn-argv0")?
  let log = fp"{root}/log"
  let done = fp"{root}/done"
  let plan = process.command_argv(ctx.xsh_bin, ["argv0-probe", probe, done])
  let started = unix.spawn_process_group_log(plan, log)?
  assert started.argv[0] == "argv0-probe"
  wait until done.exists() within 30s every 10ms
  assert log.read_text()? == "argv0-probe"
}

test test_unix_spawn_process_group_log_separates_the_streams { |ctx|
  let root = test.temp_dir(ctx, name: "unix-spawn-log-streams")?
  let plan = process.command_argv("sh", ["sh", "-c", "printf out; printf err >&2; touch \"$1\"", "sh", fp"{root}/done"])
  let output = fp"{root}/logs/out"
  let errors = fp"{root}/logs/err"
  output.parent.mkdir()
  output.write("kept ")
  let _ = unix.spawn_process_group_log(plan, output, stderr: errors)?
  wait until fp"{root}/done".exists() within 30s every 10ms
  assert output.read_text()? == "kept out"
  assert errors.read_text()? == "err"
  assert errors.metadata()?.mode % 0o1000 == 0o600

  fp"{root}/done".remove()
  let shared = fp"{root}/shared"
  let _ = unix.spawn_process_group_log(plan, shared, stderr: null)?
  wait until fp"{root}/done".exists() within 30s every 10ms
  assert shared.read_text()? == "outerr"

  let marker = fp"{root}/started"
  let unopened = process.command_argv("touch", ["touch", marker])
  test.error_kind(unix.spawn_process_group_log(unopened, output, stderr: root), "unix-spawn-log")
  assert ! marker.exists()?
}

test test_unix_exec_preserves_command_redirections_and_cwd { |ctx|
  let root = test.temp_dir(ctx, name: "unix-exec-redirections")?
  let input = fp"{root}/input"
  let output = fp"{root}/output"
  let errors = fp"{root}/errors"
  input.write("input")
  output.write("prefix")
  let result = test.expect(ctx, r"""let root = Path(args[0])
let command = process.command_argv("sh", ["sh", "-c", "cat; printf err >&2; test \"$PWD\" = \"$1\"", "sh", root.display()], cwd: root, stdin: fp"{root}/input", stdout: fp"{root}/output", stdout_append: true, stderr: fp"{root}/errors")
unix.exec(command)?
""", status: 0, args: [root.resolve()?])?
  assert result.stdout == ""
  assert result.stderr == ""
  assert output.read_text()? == "prefixinput"
  assert errors.read_text()? == "err"
}

test test_unix_exec_bytes_input_has_no_surviving_writer { |ctx|
  let result = test.expect(ctx, r"""let command = process.command_argv("cat", ["cat"], stdin: bytes.from_text("bytes-input"))
unix.exec(command)?
""", status: 0)?
  assert result.stdout == "bytes-input"
}

test test_unix_exec_flushes_stdout_and_stderr_before_replacement { |ctx|
  let marker = test.temp_path(ctx, name: "exec-must-not-return")
  let result = test.expect(ctx, r"""let marker = Path(args[0])
defer marker.write("deferred")
print "before-out-1"
eprint "before-err-1"
print "before-out-2"
eprint "before-err-2"
let command = process.command_argv(p"/bin/sh", ["sh", "-c", "printf child-out; printf child-err >&2; exit 23"])
unix.exec(command)?
marker.write("returned")
""", status: 23, args: [marker])?
  assert result.stdout == "before-out-1\nbefore-out-2\nchild-out"
  assert result.stderr == "before-err-1\nbefore-err-2\nchild-err"
  assert ! marker.exists()?
}

test test_unix_descriptor_arguments_validate_before_opening { |ctx|
  let root = test.temp_dir(ctx, name: "unix-fd-validation")?
  let unopened = fp"{root}/must-not-exist"
  test.error_kind(unix.redirect_fd(-1, unopened, write: true), "unix-redirect-fd")
  test.error_kind(unix.redirect_fd(2147483648, unopened, write: true), "unix-redirect-fd")
  test.error_kind(unix.redirect_fd(1, unopened, append: true), "unix-redirect-fd")
  test.error_kind(unix.redirect_fd(1, unopened, write: true, mode: -1), "unix-redirect-fd")
  test.error_kind(unix.redirect_fd(1, unopened, write: true, mode: 4096), "unix-redirect-fd")
  test.error_kind(unix.redirect_fd(1, unopened, exact_create_mode: true), "unix-redirect-fd")
  assert ! unopened.exists()?
  test.error_kind(unix.dup_fd(-1, 1), "unix-dup-fd")
  test.error_kind(unix.dup_fd(1, 2147483648), "unix-dup-fd")
  assert unix.dup_fd(2147483647, 2147483647) is Err(is HostIo)
}

test test_unix_duplicate_fd_shares_offset_and_owns_its_descriptor { |ctx|
  let file = test.temp_file(ctx, contents: b"abcdef")?
  let source = unix.open_fd(file)?
  defer unix.close_fd(source)
  let saved = unix.duplicate_fd(source, min_fd: 100)?
  assert saved >= 100 and saved != source
  assert unix.read_fd(source, 2)? == b"ab"
  assert unix.read_fd(saved, 2)? == b"cd"
  unix.close_fd(saved)
  assert unix.read_fd(source, 2)? == b"ef"
  assert unix.read_fd(saved, 1) is Err(is HostIo)
  test.error_kind(unix.duplicate_fd(-1), "unix-duplicate-fd")
  test.error_kind(unix.duplicate_fd(2147483648), "unix-duplicate-fd")
  test.error_kind(unix.duplicate_fd(source, min_fd: -1), "unix-duplicate-fd")
  test.error_kind(unix.duplicate_fd(source, min_fd: 2147483648), "unix-duplicate-fd")
  assert unix.duplicate_fd(2147483647) is Err(is HostIo)
}

test test_unix_redirect_exact_create_mode_preserves_existing_permissions { |ctx|
  let root = test.temp_dir(ctx)?
  let log = fp"{root}/log"
  log.write("prefix", mode: 0o640)
  let result = test.expect(ctx, r"""unix.redirect_fd(1, Path(args[0]), write: true, append: true, mode: 0o600, exact_create_mode: true)?
print "suffix"
""", status: 0, args: [log])?
  assert result.stdout == ""
  assert log.read_text()? == "prefixsuffix\n"
  assert log.metadata()?.mode % 512 == 0o640
}

test test_unix_redirect_append_private_mode_and_dup_survive_exec { |ctx|
  let root = test.temp_dir(ctx, name: "unix-fd-append")?
  let log = fp"{root}/log"
  for text in ["first", "second"] {
    let result = test.expect(ctx, r"""unix.redirect_fd(1, Path(args[0]), write: true, append: true, mode: 384)?
unix.dup_fd(1, 2)?
unix.dup_fd(2, 2)?
unix.exec(process.command_argv("sh", ["sh", "-c", "printf %s \"$1\"; printf err >&2", "sh", args[1]]))?
""", status: 0, args: [log, text])?
    assert result.stdout == "" and result.stderr == ""
  }
  assert log.read_text()? == "firsterrseconderr"
  assert log.metadata()?.mode % 512 == 384
}

test test_unix_redirect_read_and_write_only_stdin { |ctx|
  let root = test.temp_dir(ctx, name: "unix-fd-stdin")?
  let input = fp"{root}/input"
  input.write("readable")
  let read = test.expect(ctx, r"""unix.redirect_fd(0, Path(args[0]))?
unix.exec(process.command_argv("cat", ["cat"]))?
""", status: 0, args: [input])?
  assert read.stdout == "readable"
  let refused = test.run_script(ctx, r"""unix.redirect_fd(0, p"/dev/null", write: true)?
unix.exec(process.command_argv("cat", ["cat"]))?
""")?
  assert ! refused.success
  assert "Bad file descriptor" in refused.stderr
}

test test_unix_credentials_validate_all_ids_before_transition {
  let before = unix.id()?
  test.error_kind(unix.set_uid(-1), "unix-set-uid")
  test.error_kind(unix.set_uid(4294967295), "unix-set-uid")
  test.error_kind(unix.set_gid(-1), "unix-set-gid")
  test.error_kind(unix.set_gid(4294967295), "unix-set-gid")
  test.error_kind(unix.set_groups([-1]), "unix-set-groups")
  test.error_kind(unix.set_groups([4294967295]), "unix-set-groups")
  test.error_kind(unix.set_credentials(uid: -1, gid: before.gid, groups: []), "unix-set-credentials")
  test.error_kind(unix.set_credentials(uid: before.uid, gid: 4294967295, groups: []), "unix-set-credentials")
  test.error_kind(unix.set_credentials(uid: before.uid, gid: before.gid, groups: [-1]), "unix-set-credentials")
  assert unix.id()? == before
}

test test_unix_credentials_transition_inside_namespace { |ctx|
  guard system.uname()?.sysname == "Linux" and unix.id()?.euid == 0 else {
    test.skip("credential transitions require root inside a Linux namespace")
    return
  }
  let unshare = if let Ok(executable) = process.which("unshare") {
    executable
  } else {
    test.skip("unshare is unavailable")
    return
  }
  let probe = process.run(process.command_argv(unshare, [unshare, "--mount", "--pid", "--fork", "--", "true"]))?
  guard probe.ok else {
    test.skip("private mount and PID namespaces are unavailable")
    return
  }
  let script = test.temp_file(ctx, name: "credentials.xsh", contents: bytes.from_text(r"""unix.set_groups([123, 456])?
let original = unix.id()?
unix.set_gid(12346)?
let gid_changed = unix.id()?
assert gid_changed.gid == 12346 and gid_changed.egid == 12346
assert gid_changed.uid == original.uid and gid_changed.euid == original.euid
unix.set_uid(0)?
let before = unix.id()?
assert before.groups |> any { |entry| entry.gid == 123 }
assert before.groups |> any { |entry| entry.gid == 456 }
unix.set_credentials(uid: 12345, gid: 12346, groups: [12347])?
let after = unix.id()?
assert after.uid == 12345 and after.euid == 12345
assert after.gid == 12346 and after.egid == 12346
assert after.groups |> any { |entry| entry.gid == 12347 }
assert after.groups |> all { |entry| entry.gid != 123 }
assert after.groups |> all { |entry| entry.gid != 456 }
print "credentials-changed"
"""))?
  let output = test.temp_path(ctx, name: "credentials.stdout")
  let errors = test.temp_path(ctx, name: "credentials.stderr")
  let status = process.run(process.command_argv(unshare, [unshare, "--mount", "--pid", "--fork", "--", ctx.xsh_bin, script], stdout: output, stderr: errors))?
  assert status.ok, errors.read_text()?
  assert output.read_text()? == "credentials-changed\n"
}


test test_unix_identity_does_not_require_a_group_database { |ctx|
  if system.uname()?.sysname != "Linux" or unix.id()?.uid != 0 {
    test.skip("chroot needs Linux root privileges")
  }
  let jail = test.temp_dir(ctx)?
  let output = test.run_xsh(ctx, f"linux.chroot(fp\"{jail}\")?; assert unix.id() is Ok(_)")?
  assert output.success, output.stderr
}

test test_unix_poll_fd_validates_requests {
  test.error_kind(unix.poll_fd(-1, ["readable"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(2147483648, ["readable"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(0, ["unknown"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(0, ["hangup"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(0, ["error"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(0, ["invalid"]), "unix-poll-fd")
  test.error_kind(unix.poll_fd(0, [], timeout_ms: -2), "unix-poll-fd")
  assert unix.poll_fd(2147483647, ["readable", "writable"])? == ["invalid"]
}

test test_unix_poll_fd_regular_file_ready_and_closed { |ctx|
  let file = test.temp_file(ctx, contents: b"payload")?
  test.expect(
    ctx,
    r"""
let fd = unix.open_fd(Path(args[0]))?
assert unix.poll_fd(fd, ["readable"], timeout_ms: -1)? == ["readable"]
assert unix.poll_fd(fd, ["readable", "readable"])? == ["readable"]
unix.close_fd(fd)?
assert unix.poll_fd(fd, [])? == ["invalid"]
""",
    status: 0,
    args: [file],
  )?
}

test test_unix_poll_fd_fifo_timeout_and_writer_error { |ctx|
  let result = test.expect(ctx, r"""tempdir root {
  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  var reader_open = true
  defer { if reader_open { unix.close_fd(reader) } }
  assert unix.poll_fd(reader, ["readable"], timeout_ms: 5)? == []
  {
    let writer = unix.open_fd(fifo, write: true, nonblock: true)?
    defer unix.close_fd(writer)
    assert unix.poll_fd(writer, ["writable"])? == ["writable"]
  }
  assert "hangup" in unix.poll_fd(reader, ["readable"])?
  run sh -c "printf payload > \"$1\"" sh $fifo
  let ready = unix.poll_fd(reader, ["readable"])?
  if system.uname()?.sysname == "Darwin" {
    assert "readable" in ready
  } else {
    assert "readable" in ready and "hangup" in ready
  }
  unix.close_fd(reader)
  reader_open = false
  let error_reader = unix.open_fd(fifo, nonblock: true)?
  var error_reader_open = true
  defer { if error_reader_open { unix.close_fd(error_reader) } }
  unix.redirect_fd(100, fifo, write: true)?
  var writer_open = true
  defer { if writer_open { unix.close_fd(100) } }
  unix.close_fd(error_reader)
  error_reader_open = false
  assert "error" in unix.poll_fd(100, ["writable"])?
  assert "error" in unix.poll_fd(100, [])?
  unix.close_fd(100)
  writer_open = false
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == ""
}

test test_unix_poll_fd_wakes_for_a_fifo_write_larger_than_its_buffer { |ctx|
  let result = test.expect(ctx, r"""tempdir root {
  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  let writer = process.command_argv(p"/bin/sh", ["sh", "-c", "sleep 0.3; dd if=/dev/zero bs=65536 count=1 of=\"$1\" 2>/dev/null", "sh", fifo.display()], root, {PATH: "/usr/bin:/bin"}, b"", fp"{root}/out", fp"{root}/err")
  let child = spawn writer?
  defer child.cancel(signal: "KILL", kill_after: 0ms)
  assert "readable" in unix.poll_fd(reader, ["readable"], timeout_ms: 5000)?
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == ""
}

test test_unix_poll_fd_hangs_up_once_the_last_writer_closes { |ctx|
  let result = test.expect(ctx, r"""tempdir dir {
  let fifo = fp"{dir}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  let writer = unix.open_fd(fifo, write: true, nonblock: true)?
  assert unix.poll_fd(reader, ["readable"])? == []
  unix.close_fd(writer)?
  assert "hangup" in unix.poll_fd(reader, ["readable"], timeout_ms: 5000)?
  assert unix.read_fd(reader, 1)? == b""
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == ""
}

test test_unix_poll_fd_hangs_up_after_inherited_writer_closes { |ctx|
  let result = test.expect(ctx, r"""tempdir dir {
  let fifo = fp"{dir}/pipe"
  let ready = fp"{dir}/ready"
  let gate = fp"{dir}/gate"
  fs.mkfifo(fifo, mode: 384)
  fs.mkfifo(ready, mode: 384)
  fs.mkfifo(gate, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  let writer = unix.open_fd(fifo, write: true, nonblock: true)?
  unix.dup_fd(writer, 100)?
  let ready_reader = unix.open_fd(ready, nonblock: true)?
  defer unix.close_fd(ready_reader)
  let child = spawn run sh -c "printf R > \"$1\"; read token < \"$2\"" sh $ready $gate ?
  defer child.cancel()
  unix.close_fd(writer)?
  unix.close_fd(100)?
  let ready_events = unix.poll_fd(ready_reader, ["readable"], timeout_ms: 1000)?
  assert "readable" in ready_events
  assert unix.read_fd(ready_reader, 1)? == b"R"
  assert unix.poll_fd(reader, ["readable"])? == []
  let gate_writer = unix.open_fd(gate, write: true, nonblock: false)?
  defer unix.close_fd(gate_writer)
  let _ = unix.write_fd(gate_writer, b"release\n")?
  assert (wait child?).exited_with(0)
  if system.uname()?.sysname != "Darwin" {
    assert "hangup" in unix.poll_fd(reader, ["readable"])?
  }
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == ""
}

test test_unix_read_fd_validates_fd_and_count { |ctx|
  test.error_kind(unix.read_fd(-1, 1), "unix-read-fd")
  test.error_kind(unix.read_fd(2147483648, 1), "unix-read-fd")
  test.error_kind(unix.read_fd(0, 0), "unix-read-fd")
  test.error_kind(unix.read_fd(0, -1), "unix-read-fd")
  assert unix.read_fd(2147483647, 1) is Err(is HostIo)
  let file = test.temp_file(ctx, contents: b"payload")?
  test.expect(
    ctx,
    r"""
unix.redirect_fd(100, Path(args[0]), write: true)?
assert unix.read_fd(100, 1) is Err(is HostIo)
unix.close_fd(100)?
""",
    status: 0,
    args: [file],
  )?
}

test test_unix_write_all_fd_writes_everything_and_reports_errors { |ctx|
  let file = test.temp_file(ctx, contents: b"")?
  test.expect(
    ctx,
    r"""
let fd = unix.open_fd(Path(args[0]), write: true)?
unix.write_all_fd(fd, b"whole")?
unix.write_all_fd(fd, b"")?
unix.close_fd(fd)?
assert Path(args[0]).read_text()? == "whole"
test.error_kind(unix.write_all_fd(-1, b"x"), "unix-write-all-fd")
assert unix.write_all_fd(2147483647, b"x") is Err(is HostIo)
""",
    status: 0,
    args: [file],
  )?
}

# A record larger than a pipe holds, through a nonblocking descriptor: each
# write stops short, and other workers' records wait their turn.
test test_unix_write_all_fd_keeps_the_records_of_workers_whole { |ctx|
  let pipe = test.temp_dir(ctx, name: "write-all")? / "pipe"
  fs.mkfifo(pipe, 0o600)
  let reader = unix.open_fd(pipe, nonblock: true)?
  let writer = unix.open_fd(pipe, write: true, nonblock: true)?
  let size = 300000
  let seen = [0, 1, 2, 3] |> par-map(jobs: 4) { |n|
    if n > 0 {
      unix.write_all_fd(writer, bytes.from_text(f"{n}".repeat(size)?))
      ""
    } else {
      read_records(reader, 3 * size)?
    }
  }
  unix.close_fd(reader)
  unix.close_fd(writer)
  let text = seen[0]
  let found: List[Str] = collect {
    for at in [0, size, 2 * size] {
      let record = text[at..at + size]
      assert record == record[0..1].repeat(size)?, "records interleaved"
      yield record[0..1]
    }
  }
  assert (found |> sort) == ["1", "2", "3"]
}

proc read_records(fd: Int, length: Int) -> Result[Str] {
  var have = 0
  let parts = collect {
    while have < length {
      let _ = unix.poll_fd(fd, ["readable"], 1000)?
      let chunk = unix.read_fd(fd, 65536)?
      yield chunk
      have += chunk.len()
    }
  }
  bytes.concat(parts).utf8()
}

test test_unix_write_fd_writes_one_chunk_and_reports_errors { |ctx|
  let file = test.temp_file(ctx, contents: b"")?
  test.expect(
    ctx,
    r"""
let fd = unix.open_fd(Path(args[0]), write: true)?
assert unix.write_fd(fd, b"-bytes")? == 6
assert unix.write_fd(fd, b"")? == 0
unix.close_fd(fd)?
test.error_kind(unix.write_fd(-1, b"x"), "unix-write-fd")
assert unix.write_fd(2147483647, b"x") is Err(is HostIo)
""",
    status: 0,
    args: [file],
  )?
  assert file.read_bytes()? == b"-bytes"
}

test test_unix_seek_fd_uses_absolute_positions { |ctx|
  let file = test.temp_file(ctx, contents: b"abcdef")?
  let fd = unix.open_fd(file)?
  defer unix.close_fd(fd)
  assert unix.seek_fd(fd, 3)? == 3
  assert unix.read_fd(fd, 2)? == b"de"
  assert unix.seek_fd(fd, 0)? == 0
  assert unix.read_fd(fd, 1)? == b"a"
  test.error_kind(unix.seek_fd(-1, 0), "unix-seek-fd")
  test.error_kind(unix.seek_fd(fd, -1), "unix-seek-fd")
  test.error_kind(unix.seek_fd(2147483648, 0), "unix-seek-fd")

  let fifo_dir = test.temp_dir(ctx, name: "seek-fifo")?
  let fifo = fp"{fifo_dir}/pipe"
  fs.mkfifo(fifo, mode: 0o600)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  assert unix.seek_fd(reader, 0) is Err(is HostIo)
}

test test_unix_seek_fd_relative_and_end_positions { |ctx|
  let file = test.temp_file(ctx, contents: b"abcdef")?
  let fd = unix.open_fd(file)?
  defer unix.close_fd(fd)
  assert unix.seek_fd(fd, 3)? == 3
  assert unix.seek_fd(fd, -2, whence: "current")? == 1
  assert unix.read_fd(fd, 1)? == b"b"
  assert unix.seek_fd(fd, -1, whence: "end")? == 5
  assert unix.read_fd(fd, 1)? == b"f"
  assert unix.seek_fd(fd, 0, whence: "current")? == 6
  assert unix.seek_fd(fd, -7, whence: "end") is Err(is HostIo)
  test.error_kind(unix.seek_fd(fd, 0, whence: "invalid"), "unix-seek-fd")
}

test test_unix_read_fd_preserves_byte_cursor_and_eof { |ctx|
  let file = test.temp_file(ctx, contents: b"\0\xffabc")?
  test.expect(
    ctx,
    r"""
let reader = unix.open_fd(Path(args[0]))?
assert unix.read_fd(reader, 2)? == b"\0\xff"
assert unix.read_fd(reader, 1)? == b"a"
assert unix.read_fd(reader, 8)? == b"bc"
assert unix.read_fd(reader, 1)? == b""
unix.close_fd(reader)?
assert unix.read_fd(reader, 1) is Err(is HostIo)
""",
    status: 0,
    args: [file],
  )?
}

test test_unix_read_fd_and_stdin_read_share_descriptor_cursor { |ctx|
  test.expect(
    ctx,
    """
assert unix.read_fd(0, 1)? == b"a"
assert io.stdin_read(1)? == b"b"
assert unix.read_fd(0, 1)? == b"c"
assert io.stdin_line()? == "d"
assert unix.read_fd(0, 8)? == b"ef"
assert io.stdin_bytes()? == b""
""",
    status: 0,
    stdin: b"abcd\nef",
  )?
}

test test_unix_read_fd_reads_fifo_without_seeking_or_waiting_for_requested_size { |ctx|
  let root = test.temp_dir(ctx)?
  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  run sh -c "printf payload > \"$1\"" sh $fifo
  assert unix.read_fd(reader, 2)? == b"pa"
  assert unix.read_fd(reader, 100)? == b"yload"
  assert unix.read_fd(reader, 1)? == b""
}

test test_unix_exec_env_replaces_inherited_and_command_environment { |ctx|
  let result = test.expect(ctx, r"""let command = process.command_argv(p"/usr/bin/env", ["env"], env: {COMMAND_ONLY: "discard"})
let environment: Map[Str, Str] = {ONLY: "kept", XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_UNIX: "ordinary", XSHT_INTERNAL_ROUTE_WITNESS_UNIX: "also-ordinary"}
unix.exec_env(command, environment)?
""", status: 0, env: {INHERITED_ONLY: "discard"})?
  assert "ONLY=kept\n" in result.stdout
  assert "XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_UNIX=ordinary\n" in result.stdout
  assert "XSHT_INTERNAL_ROUTE_WITNESS_UNIX=also-ordinary\n" in result.stdout
  assert !("INHERITED_ONLY=" in result.stdout)
}

test test_unix_exec_env_applies_explicit_argv0 { |ctx|
  let result = test.expect(ctx, r"""let command = process.command_argv(p"/bin/sh", ["sh", "-c", "printf '%s' \"$0\""])
let environment: Map[Str, Str] = {}
unix.exec_env(command, environment, argv0: "-sh")?
""", status: 0)?
  assert result.stdout == "-sh"
}

test test_unix_exec_env_flushes_stdout_and_stderr_before_replacement { |ctx|
  let marker = test.temp_path(ctx, name: "exec-env-must-not-return")
  let result = test.expect(ctx, r"""let marker = Path(args[0])
defer marker.write("deferred")
print "before-out-1"
eprint "before-err-1"
print "before-out-2"
eprint "before-err-2"
let command = process.command_argv(p"/bin/sh", ["sh", "-c", "printf child-out; printf child-err >&2; exit 23"])
let environment: Map[Str, Str] = {}
unix.exec_env(command, environment)?
marker.write("returned")
""", status: 23, args: [marker])?
  assert result.stdout == "before-out-1\nbefore-out-2\nchild-out"
  assert result.stderr == "before-err-1\nbefore-err-2\nchild-err"
  assert ! marker.exists()?
}

test test_unix_exec_inherits_unsearchable_working_directory { |ctx|
  guard unix.id()?.euid != 0 else {
    test.skip("root can re-enter an unsearchable directory")
    return
  }
  let root = test.temp_dir(ctx, name: "exec-inherited-cwd")?
  defer root.chmod(0o700)
  let script = test.temp_file(ctx, name: "exec-inherited-cwd.xsh", contents: bytes.from_text(r"""
let root = Path(args[0])
let program = Path(args[3])
root.chmod(0o000)
let command = if args[1] == "explicit" {
  process.command_argv(program, [program.display(), "--startup"], cwd: root)
} else {
  process.command_argv(program, [program.display(), "--startup"])
}
let environment: Map[Str, Str] = {}
let result = if args[2] == "exec_env" {
  unix.exec_env(command, environment)
} else {
  unix.exec(command)
}
if args[1] == "explicit" {
  assert result is Err(is PermissionDenied)
} else {
  result?
}
"""))?
  for operation in ["exec", "exec_env"] {
    for mode in ["inherited", "explicit"] {
      root.chmod(0o700)
      let errors = test.temp_path(ctx, name: f"{operation}-{mode}.stderr")
      let status = process.run(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, "--", root, mode, operation, ctx.xsh_bin], cwd: root, stderr: errors, timeout: 5s))?
      assert status.ok, errors.read_text()?
    }
  }
}

test test_unix_exec_preserves_scoped_and_relative_explicit_cwd { |ctx|
  let root = test.temp_dir(ctx, name: "exec-scoped-cwd")?
  let inner = fp"{root}/inner"
  inner.mkdir()
  for operation in ["exec", "exec_env"] {
    for mode in ["scoped", "explicit"] {
      let result = test.expect(ctx, r"""
let root = Path(args[0])
cd (root) {
  let command = if args[1] == "explicit" {
    process.command_argv(p"/bin/pwd", ["pwd", "-P"], cwd: p"inner")
  } else {
    process.command_argv(p"/bin/pwd", ["pwd", "-P"])
  }
  let environment: Map[Str, Str] = {}
  if args[2] == "exec_env" {
    unix.exec_env(command, environment)?
  } else {
    unix.exec(command)?
  }
}
""", status: 0, args: [root, mode, operation])?
      let expected = if mode == "explicit" { inner } else { root }
      assert result.stdout == f"{expected.resolve()?}\n"
    }
  }
}

test test_unix_exec_env_rejects_invalid_strings_before_redirection { |ctx|
  let root = test.temp_dir(ctx, name: "exec-env-validation")?
  let output = fp"{root}/must-not-exist"
  let command = process.command_argv(p"/usr/bin/true", ["true"], stdout: output)
  let bad_key: Map[Str, Str] = {"BAD=KEY": "value"}
  let bad_value: Map[Str, Str] = {VALID: "bad\u{0}value"}
  let empty: Map[Str, Str] = {}
  test.error_kind(unix.exec_env(command, bad_key), "unix-exec-env")
  test.error_kind(unix.exec_env(command, bad_value), "unix-exec-env")
  test.error_kind(unix.exec_env(command, empty, argv0: "bad\u{0}name"), "unix-exec-env")
  assert ! output.exists()?
}

test test_unix_dup_fd_validates_source_and_replaces_closed_and_open_targets { |ctx|
  let input = test.temp_file(ctx, contents: b"abcdef")?
  let other = test.temp_file(ctx, contents: b"other")?
  let result = test.expect(ctx, r"""let source = unix.open_fd(Path(args[0]))?
let other = unix.open_fd(Path(args[1]))?
assert unix.dup_fd(2147483647, 100) is Err(is HostIo)
assert unix.duplicate_fd(2147483647) is Err(is HostIo)
unix.dup_fd(source, 100)?
assert unix.read_fd(100, 2)? == b"ab"
unix.dup_fd(other, 101)?
unix.dup_fd(source, 101)?
assert unix.read_fd(101, 2)? == b"cd"
unix.dup_fd(100, 0)?
unix.exec(process.command_argv("cat", ["cat"]))?
""", status: 0, args: [input, other])?
  assert result.stdout == "ef"
  assert result.stderr == ""
}
