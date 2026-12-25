const linux_errnos = {in_use: 98, refused: 111}
const darwin_errnos = {in_use: 48, refused: 61}

proc host_errnos() [env, error] {
  if system.uname()?.sysname == "Linux" { linux_errnos } else { darwin_errnos }
}

pure errno_of(result: Result[Int, Error]) -> Int {
  match result {
    Ok(_) => 0
    Err(failure) => failure.errno ?? -1
  }
}

# The second path is longer than a socket address holds on either platform, and
# so is its last component alone.
proc socket_paths(root: Path) [fs, error] -> Result[List[Path], Error] {
  let deep = fp"{root}/{"d".repeat(120)?}"
  deep.mkdir()
  Ok([fp"{root}/s", fp"{deep}/{"n".repeat(120)?}"])
}

proc names(directory: Path) [fs, error] -> Result[List[Str], Error] {
  Ok([entry.name for entry in fs.children(directory)?])
}

proc await_readable(fd: Int) [process, net, error] {
  assert unix.poll_fds([{fd, events: ["readable"]}], 5s)? != []
}

test test_unix_listener_exchanges_bytes_and_leaves_its_file_to_the_caller { |ctx|
  for socket in socket_paths(ctx.temp_root)? {
    let listener = unix.listen_stream(socket)?
    let made = fs.stat(socket)?
    assert made.kind == "socket"
    assert made.mode % 4096 == 0o600
    assert names(socket.parent())?.len() == (if socket.name() == "s" { 2 } else { 1 })
    assert unix.poll_fds([{fd: listener, events: ["readable"]}], 0ms)? == []

    let client = unix.connect_stream(socket, 5s)?
    assert unix.poll_fds([{fd: listener, events: ["readable"]}], 5s)? == [{fd: listener, events: ["readable"]}]
    let peer = unix.accept_stream(listener, 0ms)?
    assert unix.read_fd(peer, 1) is Err(is HostIo)
    unix.write_all_fd(client, b"ping")
    await_readable(peer)
    assert unix.read_fd(peer, 16)? == b"ping"
    unix.write_all_fd(peer, b"pong")
    unix.close_fd(peer)
    await_readable(client)
    assert unix.read_fd(client, 16)? == b"pong"
    # A child that another test starts holds the peer's end until it execs.
    await_readable(client)
    assert unix.read_fd(client, 16)? == b""
    unix.close_fd(client)

    unix.close_fd(listener)
    assert fs.stat(socket)?.kind == "socket"
    socket.remove()
  }
}

test test_unix_listener_paths_around_the_address_limit { |ctx|
  let used = ctx.temp_root.display().byte_len() + 1
  for total in [102, 103, 104, 105, 106, 107, 108, 109] {
    if total > used {
      let socket = fp"{ctx.temp_root}/{"x".repeat(total - used)?}"
      let listener = unix.listen_stream(socket)?
      let client = unix.connect_stream(socket, 5s)?
      unix.close_fd(unix.accept_stream(listener, 5s)?)
      unix.close_fd(client)
      unix.close_fd(listener)
    }
  }
}

test test_unix_listener_follows_the_cd_scope { |ctx|
  let deep = fp"{ctx.temp_root}/{"d".repeat(120)?}"
  deep.mkdir()
  for directory in [ctx.temp_root, deep] {
    cd (directory) {
      let listener = unix.listen_stream(p"relative.sock")?
      defer unix.close_fd(listener)
      let client = unix.connect_stream(p"relative.sock", 5s)?
      unix.close_fd(client)
      let peer = unix.accept_stream(listener, 5s)?
      unix.close_fd(peer)
    }
    assert fs.stat(fp"{directory}/relative.sock")?.kind == "socket"
  }
}

test test_unix_listener_never_replaces_an_existing_path { |ctx|
  let errnos = host_errnos()?
  for socket in socket_paths(ctx.temp_root)? {
    socket.write("kept")
    assert errno_of(unix.listen_stream(socket)) == errnos.in_use
    assert socket.read_text()? == "kept"
    socket.remove()

    socket.mkdir()
    assert errno_of(unix.listen_stream(socket)) == errnos.in_use
    socket.remove_dir()

    socket.symlink(to: p"nowhere")
    assert errno_of(unix.listen_stream(socket)) == errnos.in_use
    assert socket.readlink()? == p"nowhere"
    socket.remove()

    assert ".xsh-" not in names(socket.parent())?.join(" ")
  }
}

test test_unix_listener_leaves_a_stale_socket_to_the_caller { |ctx|
  let errnos = host_errnos()?
  let result = test.expect(ctx, r"""pure errno_of(result: Result[Int, Error]) -> Int {
  match result {
    Ok(_) => 0
    Err(failure) => failure.errno ?? -1
  }
}
let in_use = args[0].parse_int()?
let refused = args[1].parse_int()?
tempdir root {
  for socket in [fp"{root}/s", fp"{root}/{"n".repeat(120)?}"] {
    let first = unix.listen_stream(socket)?
    let inode = fs.stat(socket)?.ino
    assert errno_of(unix.listen_stream(socket)) == in_use
    unix.close_fd(first)
    assert errno_of(unix.connect_stream(socket, 1s)) == refused
    assert errno_of(unix.listen_stream(socket)) == in_use
    assert fs.stat(socket)?.ino == inode
    socket.remove()

    let second = unix.listen_stream(socket)?
    unix.close_fd(unix.connect_stream(socket, 1s)?)
    unix.close_fd(second)
    socket.remove()
  }
  assert (fs.children(root)? |> count()) == 0
}
""", status: 0, args: [f"{errnos.in_use}", f"{errnos.refused}"])?
  assert result.stdout == "" and result.stderr == "", result.stderr
}

test test_unix_listener_reports_a_missing_or_forbidden_directory { |ctx|
  for socket in [fp"{ctx.temp_root}/missing/s", fp"{ctx.temp_root}/missing/{"n".repeat(120)?}"] {
    assert unix.listen_stream(socket) is Err(is NotFound)
    assert unix.connect_stream(socket, 1s) is Err(is NotFound)
  }
  if unix.id()?.euid == 0 { test.skip("root bypasses directory permission checks") }

  let closed = fp"{ctx.temp_root}/closed"
  closed.mkdir()
  let paths = [fp"{closed}/s", fp"{closed}/{"n".repeat(120)?}"]
  let listeners = [unix.listen_stream(socket)? for socket in paths]
  defer { for listener in listeners { unix.close_fd(listener) } }
  for socket in paths { socket.chmod(0) }
  for socket in paths { assert unix.connect_stream(socket, 1s) is Err(is PermissionDenied) }
  closed.chmod(0o500)
  defer { closed.chmod(0o700) }
  for name in ["t", "u".repeat(120)?] {
    assert unix.listen_stream(fp"{closed}/{name}") is Err(is PermissionDenied)
  }
  assert names(closed)?.len() == 2
  closed.chmod(0)
  for socket in paths { assert unix.connect_stream(socket, 1s) is Err(is PermissionDenied) }
}

test test_unix_accept_times_out_without_a_client { |ctx|
  let listener = unix.listen_stream(fp"{ctx.temp_root}/s")?
  defer unix.close_fd(listener)
  assert unix.accept_stream(listener, 0ms) is Err(is Timeout)
  let started = time.monotonic()?
  assert unix.accept_stream(listener, 60ms) is Err(is Timeout)
  assert time.monotonic()? - started >= 60000000
}

test test_unix_accept_after_the_client_left { |ctx|
  let socket = fp"{ctx.temp_root}/s"
  let listener = unix.listen_stream(socket)?
  defer unix.close_fd(listener)
  for sent in [b"", b"last words"] {
    let client = unix.connect_stream(socket, 1s)?
    unix.write_all_fd(client, sent)
    unix.close_fd(client)
    let peer = unix.accept_stream(listener, 1s)?
    defer unix.close_fd(peer)
    if sent != b"" { assert unix.read_fd(peer, 64)? == sent }
    # A child that another test starts holds the client's end until it execs.
    await_readable(peer)
    assert unix.read_fd(peer, 64)? == b""
  }
  assert unix.accept_stream(listener, 0ms) is Err(is Timeout)
}

test test_unix_listener_closed_twice_and_used_after_close { |ctx|
  let result = test.expect(ctx, r"""pure errno_of(result: Result[Int, Error]) -> Int {
  match result {
    Ok(_) => 0
    Err(failure) => failure.errno ?? -1
  }
}
tempdir root {
  let listener = unix.listen_stream(fp"{root}/s")?
  unix.close_fd(listener)?
  match unix.close_fd(listener) {
    Ok(_) => print "a second close succeeded"
    Err(failure) => assert failure.errno == 9
  }
  let started = time.monotonic()?
  assert errno_of(unix.accept_stream(listener, 20s)) == 9
  assert unix.accept_stream(-1, 0ms) is Err(_)
  let device = unix.open_fd(p"/dev/null")?
  assert unix.accept_stream(device, 20s) is Err(is HostIo)
  assert time.monotonic()? - started < 10000000000
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == "", result.stderr
}

test test_unix_listener_descriptors_stay_out_of_children_and_do_not_leak { |ctx|
  let result = test.expect(ctx, r"""proc open_descriptors() [fs, env, error] -> Result[Int, Error] {
  let directory = if system.uname()?.sysname == "Linux" { p"/proc/self/fd" } else { p"/dev/fd" }
  Ok(fs.children(directory)? |> count())
}
tempdir root {
  let long = fp"{root}/{"n".repeat(120)?}"
  let short = fp"{root}/s"
  let listener = unix.listen_stream(short)?
  let client = unix.connect_stream(short, 1s)?
  let peer = unix.accept_stream(listener, 1s)?
  for fd in [listener, client, peer] {
    let probe = run.status sh -c "test ! -e /dev/fd/$fd"
    assert probe.ok
  }
  for fd in [client, peer] { unix.close_fd(fd)? }
  let before = open_descriptors()?
  for _ in range(4) {
    assert unix.listen_stream(short) is Err(_)
    assert unix.accept_stream(listener, 0ms) is Err(_)
    let extra = unix.listen_stream(long)?
    assert unix.listen_stream(long) is Err(_)
    unix.close_fd(unix.connect_stream(long, 1s)?)?
    unix.close_fd(extra)?
    assert unix.connect_stream(long, 1s) is Err(_)
    long.remove()?
    assert unix.connect_stream(long, 1s) is Err(_)
  }
  assert open_descriptors()? == before
  unix.close_fd(listener)?
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == "", result.stderr
}

test test_unix_accept_waits_past_a_captured_signal { |ctx|
  let result = test.expect(ctx, r"""unix.signal_setup(["HUP"])?
tempdir root {
  let listener = unix.listen_stream(fp"{root}/s")?
  process.kill(process.current_pid()?, signal: "HUP")?
  let started = time.monotonic()?
  assert unix.accept_stream(listener, 60ms) is Err(is Timeout)
  assert time.monotonic()? - started >= 60000000
  assert unix.poll_fds([{fd: listener, events: ["readable"]}], null)? == []
  assert unix.take_signals()? == ["HUP"]
}
""", status: 0)?
  assert result.stdout == "" and result.stderr == "", result.stderr
}

test test_unix_accept_ends_on_a_handled_signal { |ctx|
  let result = test.expect(ctx, r"""defer { print "cleanup" }
tempdir root {
  let listener = unix.listen_stream(fp"{root}/s")?
  let me = process.current_pid()?
  let signaller = spawn run sh -c "sleep 0.2; kill -TERM \"$1\"" sh $me ?
  let _ = unix.accept_stream(listener, 20s)?
  print "unreachable"
}
""", status: 3, stdout: ["cleanup"])?
  assert "unreachable" not in result.stdout
}
