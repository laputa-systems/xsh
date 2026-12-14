##! Holds an exclusive flock under an arbitrary process name for the lslocks
##! tests: `xsh lslocks-comm-keeper.xsh LOCK HEX_NAME`. It reports its pid as
##! one JSON line and exits when it reads a line from standard input.
##!
##! XSH has no prctl(PR_SET_NAME), but the kernel takes a new image's `comm`
##! from the last component of the path it executes. The first run therefore
##! links the xsh binary under the requested name in a private directory and
##! executes that link; the second run removes the link and takes the lock. A
##! name holds at most 15 bytes and cannot contain NUL or a slash, since it is a
##! file name; the kernel truncates a longer one the same way prctl does.

const digits = "0123456789abcdef"

proc decode_hex(text: Str) [error] -> Result[Bytes] {
  let lowered = text.lower()
  fail "the process name must be an even number of hexadecimal digits" when lowered.byte_len() % 2 != 0
  var values: List[Int] = []
  for i in range(lowered.byte_len() / 2) {
    let high = digits.find(lowered[i * 2..i * 2 + 1])
    let low = digits.find(lowered[i * 2 + 1..i * 2 + 2])
    fail "the process name must be hexadecimal" when high == null or low == null
    values += [(high ?? 0) * 16 + (low ?? 0)]
  }
  bytes.from_ints(values)
}

proc main(lock: Path, hex_name: Str, link_dir: Path? = null) [fs, io, process, error] {
  let name = decode_hex(hex_name)?
  fail "the process name cannot be empty, hold NUL or a slash" when name.is_empty() or name.find(b"/") != null or name.find(b"\x00") != null
  let comm = name[..15]
  if let dir = link_dir {
    dir.remove()?
  } else {
    let dir = fs.temp_sibling(lock)?
    dir.mkdir()?
    let link = bytes.concat([dir.bytes(), b"/", name]) as Path
    fs.symlink(applet.current_exe()?, link)?
    let script = process.script_path()?
    unix.exec(process.command_argv(link, [link, script, lock, hex_name, dir]))?
  }
  assert p"/proc/self/comm".read_bytes()? == bytes.concat([comm, b"\n"]), "the process kept the name of the xsh binary"
  if !lock.exists()? { lock.write("", 0o600)? }
  let held = fs.lock(lock)?
  io.write_stdout(json.encode({pid: process.current_pid()?})? + "\n")
  io.flush_stdout()
  let _ = io.stdin_line()?
  fs.unlock(held)
}
