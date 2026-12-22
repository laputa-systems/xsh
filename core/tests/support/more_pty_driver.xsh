# Separate parent process so a manual wait cannot reap unrelated test workers.
type ChildExit = {pid: Int, status: Status}
type ChildEnd = {status: Status, output: Bytes}

proc terminal_bytes(master: Int) -> Result[Bytes] {
  let limit = time.monotonic()? + 2000000000
  let chunks: List[Bytes] = collect {
    loop {
      let left = limit - time.monotonic()?
      assert left > 0, "PTY did not reach EOF"
      assert ! unix.poll_fd(master, ["readable"], left / 1000000 + 1)?.is_empty(), "PTY did not become readable"
      match unix.read_fd(master, 1024) {
        Ok(bytes) => { break when bytes.is_empty(); yield bytes }
        Err(failure) => { break when failure.errno == 5; return Err(failure) }
      }
    }
  }
  Ok(bytes.concat(chunks))
}

# macOS discards unread terminal output when the last replica descriptor closes.
proc pending_bytes(master: Int) -> Result[Bytes] {
  let chunks: List[Bytes] = collect {
    while ! unix.poll_fd(master, ["readable"], 0)?.is_empty() {
      match unix.read_fd(master, 1024) {
        Ok(bytes) => { break when bytes.is_empty(); yield bytes }
        Err(failure) => { break when failure.errno == 5; return Err(failure) }
      }
    }
  }
  Ok(bytes.concat(chunks))
}

# A macOS session leader cannot finish exiting until its terminal output is read.
proc reap_pty_child(pid: Int, master: Int) -> Result[ChildEnd] {
  let limit = time.monotonic()? + 8000000000
  var output = b""
  while time.monotonic()? < limit {
    output = bytes.concat([output, pending_bytes(master)?])
    let events: List[ChildExit] = unix.reap_child_events()?.collect()
    for event in events {
      assert event.pid == pid, "unexpected child in private PTY driver"
      return Ok({status: event.status, output})
    }
    time.sleep(5ms)
  }
  fail "PTY child did not exit at file EOF"
}

proc controlling(command: Command, tty_name: Str, master: Int, delay: Duration) -> Result[ChildEnd] {
  let child = unix.spawn_with_tty(command, tty: tty_name)?
  var reaped = false
  defer {
    if ! reaped {
      let _ = try { unix.kill_process_group(child.pid, "KILL")? }
      let _ = try { reap_pty_child(child.pid, master)? }
    }
  }
  time.sleep(delay)
  let ended = reap_pty_child(child.pid, master)?
  reaped = true
  Ok(ended)
}

proc attached(command: Command, master: Int, input: Bytes?, delay: Duration) -> Result[ChildEnd] {
  let child = spawn command?
  time.sleep(delay)
  if let payload = input {
    assert process.wait_timeout([child], 0ms)? == null, "more exited before reading terminal input"
    assert unix.write_fd(master, payload)? == payload.len()
    assert unix.write_fd(master, b"\x04")? == 1
  }
  guard let done = process.wait_timeout([child], 8s)? else { fail "PTY child did not exit at EOF" }
  Ok({status: done.status, output: pending_bytes(master)?})
}

proc configure(tty: Int) {
  unix.set_window_size(24, 80, fd: tty)
  let attrs = unix.tty_attrs(tty)?
  var flags = attrs.lflag
  for flag in unix.tty_table().flags {
    flags = flags.clear_bits(flag.mask) when flag.name in ["echo", "echonl"]
  }
  unix.set_tty_attrs({...attrs, lflag: flags}, tty)
}

proc run_pty(words: List[Bytes]) {
  let xsh = words[0] as Path
  let driver = words[1] as Path
  let root = words[2] as Path
  let control = words[3] == b"controlling"
  let delay = time.millis(words[4] as Str as Int)
  let input = if words[5] == b"input" { words[6] } else { null }
  let terminal = unix.open_pty()?
  defer unix.close_fd(terminal.master)
  var replica_open = true
  defer { unix.close_fd(terminal.replica) when replica_open }
  configure(terminal.replica)
  let tty_path = fp"{terminal.name}"
  let err = fp"{root}/stderr"
  let argv: List[Union[Str, Path]] = [xsh, driver, "--", "exec", words[3] as Path, err, @[word as Path for word in words[7..]]]
  let command = process.command_argv(
    xsh, argv, cwd: root, env: {LC_ALL: "C"},
    stdin: tty_path, stdout: tty_path, stderr: err, new_session: true,
  )
  let ended = if control { controlling(command, terminal.name, terminal.master, delay)? } else { attached(command, terminal.master, input, delay)? }
  unix.close_fd(terminal.replica)
  replica_open = false
  let output = bytes.concat([ended.output, terminal_bytes(terminal.master)?])
  print json.encode({status: ended.status.exit_code()?, stdout: output.base64(), stderr: err.read_bytes()?.base64()})?
}

proc main(...words: List[Bytes]) {
  if words[0] == b"exec" {
    assert unix.isatty(0) and unix.isatty(1)
    assert process.session_id()? == process.current_pid()?
    let control = words[1] == b"controlling"
    let terminal = unix.controlling_tty()
    let has_control = terminal is Ok(_)
    assert has_control == control
    if control { assert unix.tty_session(0)? == process.session_id()? }
    let command = process.command_argv(words[3] as Path, [word as Path for word in words[4..]], stderr: words[2] as Path)
    # The controlling launcher attaches stderr to the PTY up to this exec;
    # the applet still gets an independent stderr exactly like the Rust test.
    unix.exec(command)
  } else {
    run_pty(words[1..])
  }
}
