# Real OS descriptor peer for the byte-stdin and argv CLI tests.
proc echo_bytes(copy_stderr: Bool) {
  loop {
    let chunk = unix.read_fd(0, 8192)?
    break when chunk.is_empty()
    io.write_stdout_bytes(chunk)
    io.write_stderr_bytes(chunk) when copy_stderr
  }
}

proc show_prefix(count: Int) {
  var remaining = count
  while remaining > 0 {
    let chunk = unix.read_fd(0, remaining)?
    assert ! chunk.is_empty(), "unexpected EOF while reading the prefix"
    io.write_stdout_bytes(chunk)
    remaining -= chunk.len()
  }
}

proc publish(marker: Path, content: Str) {
  let staging = bytes.concat([marker.bytes(), b".partial"]) as Path
  staging.write(content)
  staging.rename(to: marker)
}

proc count_input(marker: Path) {
  var size = 0
  loop {
    let chunk = unix.read_fd(0, 8192)?
    break when chunk.is_empty()
    size += chunk.len()
  }
  publish(marker, f"{size}")
}

proc main(...argv: List[Bytes]) {
  let mode = argv[0] as Str
  match mode {
    "bytes-echo" => echo_bytes(argv.len() > 1 and argv[1] == b"stderr")
    "bytes-prefix" => show_prefix(argv[1] as Str as Int)
    "bytes-sink-marker" => count_input(argv[1] as Path)
    "ready-sleep" => {
      publish(argv[1] as Path, "ready")
      loop { time.sleep(1s) }
    }
    "show-argv" => {
      let own = process.current_pid()?
      assert (process.threads(own)? |> collect())[0].argv0 == "show"
      for word in argv[1..] { print word.hex() }
    }
    else => fail f"unknown process fixture mode: {mode}"
  }
}
