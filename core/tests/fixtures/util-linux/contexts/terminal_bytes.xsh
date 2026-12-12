##! Terminal capture control: writes the observed width and raw bytes to both
##! terminal streams, then exits 7.

proc main() [io, error] {
  for {fd, payload} in [{fd: 1, payload: b"\x00\xff\x1b[31mout\x1b[0m\n"}, {fd: 2, payload: b"\x00\xfeerr\n"}] {
    assert unix.isatty(fd), f"descriptor {fd} is not a terminal"
    let width = unix.window_size(fd)?.cols
    var data = bytes.concat([bytes.from_text(f"width={width}\n"), payload])
    while ! data.is_empty() {
      let count = unix.write_fd(fd, data)?
      assert count > 0, "terminal write made no progress"
      data = data[count..]
    }
  }
  exit 7
}
