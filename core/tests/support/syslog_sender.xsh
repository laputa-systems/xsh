##! Test sender for the syslogd service tests. It connects a Unix datagram socket
##! to SOCKET through its directory descriptor, sends the scenario's datagrams
##! and prints one JSON line: its pid and how many sends succeeded (`sent`),
##! found the receive queue full (`again`) or failed otherwise (`other`).
##!
##! Usage: xsh syslog_sender.xsh SCENARIO SOCKET ARGS...
##!   numbered COUNT             COUNT messages `<13>numbered[PID]: nINDEX`
##!   flood COUNT SIZE [nonblocking]
##!                              COUNT messages of about SIZE bytes; blocking
##!                              sends give up after 5 s
##!   datagram                   standard input as one datagram
##!   rights COUNT FDS           datagrams carrying disposable descriptors

const EAGAIN = 11

## Outcome counts of one sender run.
type Counts = {sent: Int, again: Int, other: Int}

proc connect(socket: Path, nonblocking: Bool) [net, process, error] -> Result[Int, Error] {
  let c = linux.net_constants()
  let directory = unix.open_fd(socket.parent(), flags: ["directory"])?
  defer unix.close_fd(directory)
  let fd = linux.socket(c.AF_UNIX, c.SOCK_DGRAM)?
  var connected = false
  defer { if ! connected { unix.close_fd(fd) } }
  linux.setsockopt_int(fd, c.SOL_SOCKET, c.SO_SNDBUF, 1048576)
  if nonblocking {
    unix.set_fd_flags(fd, ["nonblock"])
  } else {
    linux.set_socket_timeout(fd, c.SO_SNDTIMEO, 5000)
  }
  linux.connect(fd, {family: "unix", address: f"/proc/self/fd/{directory}/{socket.name()}"})
  connected = true
  Ok(fd)
}

proc send(fd: Int, data: Bytes, counts: Counts, rights: List[Int] = []) [net, process] -> Counts {
  match linux.sendto(fd, data, rights:) {
    Ok(_) => {...counts, sent: counts.sent + 1}
    Err(failure) => if failure.errno == EAGAIN { {...counts, again: counts.again + 1} } else { {...counts, other: counts.other + 1} }
  }
}

proc send_rights(fd: Int, index: Int, count: Int, counts: Counts) [net, process, error] -> Result[Counts, Error] {
  guard count >= 0 and count <= 253 else {
    return Err(error.failure("a rights datagram needs between 0 and 253 descriptors"))
  }
  var handles = []
  defer {
    for handle in handles {
      let _ = unix.close_fd(handle)
    }
  }
  for _ in range(count) {
    handles = [@handles, unix.open_fd(p"/dev/null")?]
  }
  Ok(send(fd, bytes.from_text(f"<13>rights: carrier {index}"), counts, rights: handles))
}

proc send_scenario(scenario: Str, socket: Path, options: List[Str]) [fs, io, net, process, error] {
  let pid = process.current_pid()?
  let nonblocking = scenario == "flood" and options.len() > 2 and options[2] == "nonblocking"
  let fd = connect(socket, nonblocking)?
  defer unix.close_fd(fd)
  var counts: Counts = Counts(sent: 0, again: 0, other: 0)
  if scenario == "numbered" {
    for index in range(options[0] as Int) {
      counts = send(fd, bytes.from_text(f"<13>numbered[{pid}]: n{index}"), counts)
    }
  } else if scenario == "flood" {
    let size = options[1] as Int
    let filler = bytes.from_ints([120 for _ in range(if size > 40 { size - 40 } else { 0 })])?
    for index in range(options[0] as Int) {
      counts = send(fd, bytes.concat([bytes.from_text(f"<13>flood[{pid}]: {index} "), filler]), counts)
    }
  } else if scenario == "rights" {
    let descriptors = options[1] as Int
    for index in range(options[0] as Int) {
      counts = send_rights(fd, index, descriptors, counts)?
    }
  } else if scenario == "datagram" {
    counts = send(fd, io.stdin_bytes()?, counts)
  } else {
    return Err(error.failure(f"unknown sender scenario: {scenario}"))
  }
  print (json.encode({pid: pid, sent: counts.sent, again: counts.again, other: counts.other})?)
}

proc main(...argv: List[Str]) {
  guard argv.len() >= 2 else {
    eprint "usage: syslog_sender.xsh SCENARIO SOCKET ARGS..."
    exit 2
  }
  send_scenario(argv[0], fp"{argv[1]}", argv[2..])
}
