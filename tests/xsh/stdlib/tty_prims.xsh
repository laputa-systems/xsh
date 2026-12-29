pure flag_named(table: UnixTtyTable, name: Str) -> UnixTtyFlag {
  [flag for flag in table.flags if flag.name == name][0]
}

pure char_named(table: UnixTtyTable, name: Str) -> UnixTtyChar {
  [char for char in table.chars if char.name == name][0]
}

pure errno_of(result: Result[Any, Error]) -> Int {
  if let Err(failure) = result {
    return failure.errno ?? -1
  } else {
    return 0
  }
}

pure flag_on(table: UnixTtyTable, attrs: UnixTtyAttrs, name: Str) -> Bool {
  let flag = flag_named(table, name)
  let word = if flag.field == "iflag" {
    attrs.iflag
  } else if flag.field == "oflag" {
    attrs.oflag
  } else if flag.field == "cflag" {
    attrs.cflag
  } else {
    attrs.lflag
  }
  word.bit_and(flag.mask) == flag.value
}

test test_pty_pairs_are_terminals_with_a_name {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  assert pty.master > 2
  assert pty.replica > 2
  assert pty.name.starts_with("/dev/")
  assert unix.isatty(pty.master)
  assert unix.isatty(pty.replica)
  assert unix.ttyname(pty.replica)? == pty.name
  assert ! unix.isatty(-1)
  assert ! unix.isatty(99999)
}

test test_non_terminals_fail_with_enotty { |ctx|
  let file = test.temp_file(ctx, contents: b"")?
  let fd = unix.open_fd(file)?
  defer unix.close_fd(fd)
  assert ! unix.isatty(fd)
  assert errno_of(unix.ttyname(fd)) == 25
  assert errno_of(unix.tty_attrs(fd)) == 25
  assert errno_of(unix.window_size(fd)) == 25
  assert errno_of(unix.foreground_group(fd)) == 25
  assert errno_of(unix.tty_session(fd)) == 25
}

test test_open_fd_names_the_path_and_close_fd_protects_the_standard_streams { |ctx|
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)

  let output = test.run_xsh(ctx, r"""
let fd = unix.open_fd(Path(args[0]))?
assert fd > 2
assert unix.isatty(fd)
assert unix.ttyname(fd)? == args[0]
unix.close_fd(fd)
let repeated = unix.close_fd(fd)
assert repeated is Err(_)
if let Err(failure) = repeated { assert failure.errno == 9 }
assert ! unix.isatty(fd)
""", script_args: [pty.name])?
  assert output.success, output.stderr

  let missing = unix.open_fd(fp"/nonexistent/xsh-tty")
  assert missing is Err(is NotFound)
  if let Err(failure) = missing {
    assert failure.errno == 2
    assert "/nonexistent/xsh-tty" in failure.message
  }

  test.error_kind(unix.close_fd(1), "invalid-argument")
}

test test_open_fd_flags_are_a_closed_set_and_reach_open {
  test.error_kind(unix.open_fd(p"/dev/null", flags: ["cloexec"]), "invalid-argument")

  # directory fails on a file, and a name that is a directory opens with it.
  let refused = unix.open_fd(p"/dev/null", nonblock: false, flags: ["directory"])
  assert errno_of(refused) == 20
  let directory = unix.open_fd(p"/dev", nonblock: false, flags: ["directory"])?
  unix.close_fd(directory)

  # A direct descriptor moves bytes through an aligned buffer, so a script's
  # unaligned Bytes still reach the file.
  let file = fp"{env.get_or("TMPDIR", "/tmp") ?? "/tmp"}/xsh-open-fd-direct-{process.current_pid()?}"
  file.write(bytes.zero(8192)?)
  defer file.remove()
  match unix.open_fd(file, write: true, nonblock: false, flags: ["direct"]) {
    Err(failure) => {
      guard failure.errno != null else { test.skip("this platform has no O_DIRECT"); return }
      assert failure.errno == 22, "an unsupported filesystem rejects O_DIRECT with EINVAL"
      test.skip("the filesystem does not support O_DIRECT")
    }
    Ok(fd) => {
      defer unix.close_fd(fd)
      let payload = bytes.from_ints([1 + index % 200 for index in range(4096)])?
      assert unix.write_fd(fd, payload)? == 4096
      let _ = unix.seek_fd(fd, 0)?
      assert unix.read_fd(fd, 4096)? == payload
    }
  }
}

test test_fd_info_reports_the_descriptor_kind_from_fstat { |ctx|
  let root = test.temp_dir(ctx, name: "fd-kind")?
  let file = fp"{root}/data"
  file.write("x")
  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let data_fd = unix.open_fd(file, nonblock: false)?
  defer unix.close_fd(data_fd)
  let dir_fd = unix.open_fd(root, nonblock: false, flags: ["directory"])?
  defer unix.close_fd(dir_fd)
  let pipe_fd = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(pipe_fd)
  let null_fd = unix.open_fd(fp"/dev/null", nonblock: false)?
  defer unix.close_fd(null_fd)
  let opened = [
    {fd: data_fd, kind: "file"},
    {fd: dir_fd, kind: "dir"},
    {fd: pipe_fd, kind: "fifo"},
    {fd: null_fd, kind: "char"},
  ]
  for entry in opened {
    assert unix.fd_info(entry.fd)?.kind == entry.kind
  }
}

type Stat = {atime_ns: Int, birth_ns: Int?, blksize: Int, blocks_512: Int, ctime_ns: Int, dev: Int, gid: Int, ino: Int, kind: Str, mode: Int, mtime_ns: Int, nlink: Int, rdev: Int, size: Int, uid: Int}

pure stat_identity(info: Stat) -> List[Int] {
  [info.dev, info.ino, info.mode, info.size, info.nlink, info.uid, info.gid, info.mtime_ns, info.ctime_ns]
}

test test_fd_stat_reports_the_fs_stat_record_of_an_open_file { |ctx|
  let root = test.temp_dir(ctx, name: "fd-stat-file")?
  let file = fp"{root}/data"
  file.write("abc", mode: 0o644)
  let fd = unix.open_fd(file, nonblock: false)?
  defer unix.close_fd(fd)
  let opened = unix.fd_stat(fd)?
  let named = fs.stat(file)?
  assert opened.kind == "file"
  assert opened.mode == 0o100644, "a read-only descriptor reports the file's mode, not one derived from its open flags"
  assert stat_identity(opened) == stat_identity(named)
  assert opened.birth_ns == named.birth_ns
  file.write("abcdefg")
  assert unix.fd_stat(fd)?.size == 7, "each call reads the descriptor's current metadata"
}

test test_fd_stat_reports_a_directory_descriptor { |ctx|
  let root = test.temp_dir(ctx, name: "fd-stat-dir")?
  let fd = unix.open_fd(root, nonblock: false, flags: ["directory"])?
  defer unix.close_fd(fd)
  let opened = unix.fd_stat(fd)?
  assert opened.kind == "dir"
  assert stat_identity(opened) == stat_identity(fs.stat(root)?)
}

test test_fd_stat_reports_named_and_anonymous_pipes { |ctx|
  let root = test.temp_dir(ctx, name: "fd-stat-pipe")?
  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let fd = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(fd)
  let opened = unix.fd_stat(fd)?
  assert opened.kind == "fifo"
  assert [opened.dev, opened.ino] == [fs.stat(fifo)?.dev, fs.stat(fifo)?.ino]
  let output = test.expect(ctx, "print unix.fd_stat(0)?.kind\n", status: 0, stdin: b"data")?
  assert output.stdout == "fifo\n", "a piped standard input is an anonymous pipe"
}

test test_fd_stat_fails_with_ebadf_for_a_closed_descriptor { |ctx|
  let root = test.temp_dir(ctx, name: "fd-stat-closed")?
  let file = fp"{root}/data"
  file.write("x")
  # Parallel tests can reopen a just-closed descriptor number in this process.
  let output = test.run_xsh(
    ctx,
    r"""
let fd = unix.open_fd(Path(args[0]), nonblock: false)?
let opened = unix.fd_stat(fd)?
assert opened.kind == "file"
assert opened.size == 1
unix.close_fd(fd)?
let closed = unix.fd_stat(fd)
assert closed is Err(_)
if let Err(failure) = closed { assert failure.errno == 9 }
""",
    script_args: [file.display()],
  )?
  assert output.success, output.stderr
}

test test_fadvise_reports_the_error_of_posix_fadvise { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.error_kind(unix.fadvise(0, 0, 0, "dontneed"), "unix-fadvise")
    return
  }
  let root = test.temp_dir(ctx, name: "fadvise")?
  let file = fp"{root}/data"
  file.write(bytes.zero(8192)?)
  let fd = unix.open_fd(file, nonblock: false)?
  defer unix.close_fd(fd)
  unix.fadvise(fd, 0, 0, "dontneed")
  unix.fadvise(fd, 4096, 4096, "sequential")
  test.error_kind(unix.fadvise(fd, 0, 0, "forever"), "invalid-argument")
  test.error_kind(unix.fadvise(fd, -1, 0, "normal"), "unix-fadvise")
  test.error_kind(unix.fadvise(-1, 0, 0, "normal"), "unix-fadvise")

  let fifo = fp"{root}/pipe"
  fs.mkfifo(fifo, mode: 384)
  let reader = unix.open_fd(fifo, nonblock: true)?
  defer unix.close_fd(reader)
  assert errno_of(unix.fadvise(reader, 0, 0, "dontneed")) == 29

  let sink = unix.open_fd(fp"/dev/null", write: true, nonblock: false)?
  defer unix.close_fd(sink)
  assert errno_of(unix.fadvise(sink, 0, 0, "dontneed")) == 29
}

test test_the_controlling_terminal_is_a_device_or_absent {
  match unix.controlling_tty() {
    Ok(name) => assert name.starts_with("/dev/")
    Err(failure) => assert failure.errno == 6
  }
}

test test_window_size_round_trips {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let initial = unix.window_size(pty.replica)?
  assert initial.rows == 0 and initial.cols == 0

  unix.set_window_size(24, 80, fd: pty.replica)
  let size = unix.window_size(pty.replica)?
  assert size.rows == 24
  assert size.cols == 80
  assert size.xpixel == 0 and size.ypixel == 0
  assert unix.window_size(pty.master)? == size

  unix.set_window_size(50, 132, xpixel: 800, ypixel: 600, fd: pty.master)
  let pixels = unix.window_size(pty.replica)?
  assert pixels.rows == 50 and pixels.cols == 132
  assert pixels.xpixel == 800 and pixels.ypixel == 600

  test.error_kind(unix.set_window_size(70000, 80, fd: pty.replica), "invalid-argument")
}

test test_terminals_without_a_session_have_no_foreground_group {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  # The pair is not this process's controlling terminal.
  assert errno_of(unix.foreground_group(pty.replica)) == 25
  assert errno_of(unix.tty_session(pty.replica)) == 25
  assert errno_of(unix.set_foreground_group(process.current_pid()?, fd: pty.replica)) == 25
  test.error_kind(unix.set_foreground_group(0, fd: pty.replica), "invalid-argument")
}

test test_the_termios_table_names_flags_characters_and_speeds {
  let table = unix.tty_table()
  assert table.speeds[0] == 0
  assert 9600 in table.speeds and 38400 in table.speeds and 115200 in table.speeds

  let echo = flag_named(table, "echo")
  assert echo.field == "lflag"
  assert echo.mask == echo.value
  assert echo.sane
  assert ! flag_named(table, "echonl").sane

  let cs7 = flag_named(table, "cs7")
  let cs8 = flag_named(table, "cs8")
  assert cs7.field == "cflag" and cs8.field == "cflag"
  assert cs7.mask == cs8.mask
  assert cs7.value != cs8.value
  assert cs8.sane

  let intr = char_named(table, "intr")
  assert intr.sane == 3
  assert char_named(table, "erase").sane == 127
  assert char_named(table, "min").sane == 1
  assert char_named(table, "time").sane == 0
  assert intr.index != char_named(table, "quit").index

  for flag in table.flags {
    assert [other for other in table.flags if other.name == flag.name].len() == 1, f"{flag.name} is listed twice"
  }
}

test test_tty_attrs_follow_the_table_through_a_round_trip {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let table = unix.tty_table()
  let attrs = unix.tty_attrs(pty.replica)?
  assert attrs.control_chars.len() > char_named(table, "time").index
  assert attrs.control_chars[char_named(table, "intr").index] == 3
  assert flag_on(table, attrs, "echo") == attrs.echo
  assert flag_on(table, attrs, "icrnl") == attrs.crnl
  assert attrs.ispeed > 0 and attrs.ospeed > 0
  assert attrs.line == 0
  test.error_kind(unix.set_tty_attrs({...attrs, line: 300}, fd: pty.replica), "invalid-argument")

  # Clear ECHO through the table and write it back.
  let echo = flag_named(table, "echo")
  var chars = attrs.control_chars
  chars[char_named(table, "intr").index] = 24
  let changed = {...attrs, lflag: attrs.lflag.clear_bits(echo.mask), control_chars: chars}
  unix.set_tty_attrs(changed, fd: pty.replica)
  let after = unix.tty_attrs(pty.replica)?
  assert ! after.echo
  assert after.control_chars[char_named(table, "intr").index] == 24
  assert after.iflag == attrs.iflag

  unix.set_tty_attrs(attrs, fd: pty.replica, when: "drain")
  unix.set_tty_attrs(attrs, fd: pty.replica, when: "flush")
  assert unix.tty_attrs(pty.replica)?.echo == attrs.echo
  test.error_kind(unix.set_tty_attrs(attrs, fd: pty.replica, when: "later"), "invalid-argument")
}

test test_tty_modes_follow_stty_definitions {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let table = unix.tty_table()
  let start = unix.tty_attrs(pty.replica)?

  let raw = unix.tty_mode(start, "raw")?
  for name in ["icanon", "isig", "opost", "icrnl", "ixon", "istrip", "brkint"] {
    assert ! flag_on(table, raw, name), f"raw leaves {name} on"
  }

  assert raw.control_chars[char_named(table, "min").index] == 1
  assert raw.control_chars[char_named(table, "time").index] == 0
  assert raw.ispeed == start.ispeed
  assert raw.cflag == start.cflag
  assert raw.raw == (! flag_on(table, raw, "icanon") and ! flag_on(table, raw, "echo") and ! flag_on(table, raw, "isig") and ! flag_on(
    table,
    raw,
    "icrnl",
  ) and ! flag_on(table, raw, "ixon"))

  let cooked = unix.tty_mode(raw, "cooked")?
  for name in ["brkint", "ignpar", "istrip", "icrnl", "ixon", "opost", "isig", "icanon"] {
    assert flag_on(table, cooked, name), f"cooked leaves {name} off"
  }

  assert cooked.control_chars[char_named(table, "eof").index] == 4
  let eol = char_named(table, "eol")
  assert cooked.control_chars[eol.index] == eol.sane
  assert cooked.crnl

  let cbreak = unix.tty_mode(start, "cbreak")?
  assert ! flag_on(table, cbreak, "icanon")
  assert flag_on(table, cbreak, "isig") == flag_on(table, start, "isig")

  # sane restores the defaults a fresh terminal has, whatever came before.
  let sane = unix.tty_mode(raw, "sane")?
  for flag in table.flags {
    if flag.sane {
      assert flag_on(table, sane, flag.name), f"sane leaves {flag.name} off"
    }
  }

  assert sane.control_chars[char_named(table, "intr").index] == 3
  assert sane.control_chars[char_named(table, "quit").index] == 28
  assert sane.control_chars[char_named(table, "erase").index] == 127
  assert sane.control_chars[char_named(table, "susp").index] == 26
  assert sane.echo and sane.crnl and ! sane.raw

  unix.set_tty_attrs(raw, fd: pty.replica)
  let applied = unix.tty_attrs(pty.replica)?
  assert ! flag_on(table, applied, "icanon")
  assert applied.control_chars[char_named(table, "min").index] == 1

  test.error_kind(unix.tty_mode(start, "cooler"), "invalid-argument")
  test.error_kind(unix.tty_mode({iflag: 0}, "raw"), "invalid-argument")
}

test test_tty_set_attrs_preserves_the_original_baud_flags {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let original = unix.tty_attrs(pty.replica)?
  let raw = unix.tty_mode(original, "raw")?

  unix.set_tty_attrs(raw, fd: pty.replica)
  unix.set_tty_attrs(original, fd: pty.replica)
  let restored = unix.tty_attrs(pty.replica)?

  assert restored.cflag == original.cflag
  assert restored.ispeed == original.ispeed
  assert restored.ospeed == original.ospeed
}

test test_the_load_average_is_three_non_negative_floats {
  let load = unix.load_average()?
  assert load.one >= 0.0 and load.five >= 0.0 and load.fifteen >= 0.0
}
