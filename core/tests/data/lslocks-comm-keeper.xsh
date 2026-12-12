##! Names itself with the hex-encoded bytes in its second argument, holds an
##! exclusive flock on the file in its first, reports {"pid"} and releases on
##! DONE or EOF.

proc unhex(text: Str) [error] -> Result[Bytes, Error] {
  guard text.byte_len() % 2 == 0 else { fail "hex name must have an even length" }
  var values: List[Int] = []
  var index = 0
  while index < text.byte_len() {
    values += [f"0x{text[index..index + 2]}".parse_int()?]
    index = index + 2
  }
  bytes.from_ints(values)
}

cli main(target: Path, name: Str) {
  linux.set_process_name(unhex(name)?)?
  let fd = unix.open_fd(target, write: true, flags: ["create"], mode: 0o600)?
  unix.lock_fd(fd, "flock", "write", wait: true)?
  io.write_stdout(json.encode({pid: process.current_pid()?})? + "\n")
  io.flush_stdout()
  let _ = io.stdin_line() ?? ""
}
