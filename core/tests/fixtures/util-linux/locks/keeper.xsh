##! Holds or waits for one kind of file lock for the lslocks tests and reports
##! the kernel's /proc/locks record as one JSON line.
##!
##! hold METHOD PATH none|duplicate [nondumpable]
##!   creates PATH (mode 0600, exclusive), locks it at descriptor 17 (and
##!   duplicates it to 18), prints the ready record and releases on DONE or EOF.
##!   nondumpable clears the dumpable flag first, so other processes of the
##!   same user cannot read its descriptors.
##! hold-bytes METHOD DIR HEXNAME none|duplicate
##!   the same for DIR/NAME where NAME is given as hex bytes.
##! wait METHOD PATH OWNER_PID
##!   opens PATH at descriptor 17, starts a blocking acquisition, prints the
##!   ready record once the kernel lists it as blocked behind OWNER_PID's lock,
##!   and exits after the lock is granted.

type Range = {mode: Str, start: Int, length: Int}
type Method = {class: Str, kind: Str, ranges: List[Range], size: Int}
type Identity = {device: Str, inode: Int}
type Row = {lock_id: Int, blocked: Bool, class: Str, mode: Str, pid: Int, device: Str, inode: Int, start: Str}

const fixture_fd = 17
const duplicate_fd = 18
const hex_digits = "0123456789abcdef"

proc method_of(name: Str) -> Method? {
  let read = {mode: "read", start: 0, length: 1}
  let write = {mode: "write", start: 0, length: 1}
  match name {
    "flock-sh" => {class: "FLOCK", kind: "flock", ranges: [{mode: "read", start: 0, length: 0}], size: 0},
    "flock-ex" => {class: "FLOCK", kind: "flock", ranges: [{mode: "write", start: 0, length: 0}], size: 0},
    "posix-r-" => {class: "POSIX", kind: "posix", ranges: [read], size: 1},
    "posix--w" => {class: "POSIX", kind: "posix", ranges: [write], size: 1},
    "posix-rw" => {class: "POSIX", kind: "posix", ranges: [read, {mode: "write", start: 2, length: 1}], size: 3},
    "posix-size" => {class: "POSIX", kind: "posix", ranges: [read], size: 1536},
    "posix-eof-r" => {class: "POSIX", kind: "posix", ranges: [{mode: "read", start: 2, length: 0}], size: 3},
    "posix-eof-w" => {class: "POSIX", kind: "posix", ranges: [{mode: "write", start: 2, length: 0}], size: 3},
    "ofd-r-" => {class: "OFDLCK", kind: "ofd", ranges: [read], size: 1},
    "ofd--w" => {class: "OFDLCK", kind: "ofd", ranges: [write], size: 1},
    "ofd-rw" => {class: "OFDLCK", kind: "ofd", ranges: [read, {mode: "write", start: 2, length: 1}], size: 3},
    "ofd-eof-r" => {class: "OFDLCK", kind: "ofd", ranges: [{mode: "read", start: 2, length: 0}], size: 3},
    "ofd-eof-w" => {class: "OFDLCK", kind: "ofd", ranges: [{mode: "write", start: 2, length: 0}], size: 3},
    "lease-w" => {class: "LEASE", kind: "lease", ranges: [{mode: "write", start: 0, length: 0}], size: 0},
    else => null,
  }
}

proc hex(data: Bytes) -> Str {
  var text = ""
  for byte in data {
    text = text + hex_digits[byte / 16..byte / 16 + 1] + hex_digits[byte % 16..byte % 16 + 1]
  }
  text
}

proc unhex(text: Str) [error] -> Result[Bytes, Error] {
  guard text.byte_len() % 2 == 0 else { return Err(error.failure("hex name must have an even length")) }
  var values: List[Int] = []
  var index = 0
  while index < text.byte_len() {
    values += [f"0x{text[index..index + 2]}".parse_int()?]
    index = index + 2
  }
  bytes.from_ints(values)
}

## Takes every range of the method on fd without waiting.
proc acquire(fd: Int, method: Method) [process, error] -> Result[Unit, Error] {
  for range in method.ranges {
    if method.kind == "lease" {
      unix.set_lease(fd, range.mode)?
    } else {
      unix.lock_fd(fd, method.kind, range.mode, start: range.start, length: range.length)?
    }
  }
  Ok()
}

proc parse_row(line: Str) -> Row? {
  let fields = line.fields()
  return null when fields.len() < 8 or ! fields[0].ends_with(":")
  let lock_id = fields[0][..fields[0].byte_len() - 1].parse_int() ?? -1
  return null when lock_id < 0
  let blocked = fields[1] == "->"
  let index = if blocked { 2 } else { 1 }
  return null when fields.len() < index + 7
  let identity = fields[index + 4].split(":")
  return null when identity.len() != 3
  let major = f"0x{identity[0]}".parse_int() ?? -1
  let minor = f"0x{identity[1]}".parse_int() ?? -1
  let inode = identity[2].parse_int() ?? -1
  let pid = fields[index + 3].parse_int() ?? -2
  return null when major < 0 or minor < 0 or inode < 0
  {
    lock_id: lock_id,
    blocked: blocked,
    class: fields[index],
    mode: fields[index + 2],
    pid: pid,
    device: f"{major}:{minor}",
    inode: inode,
    start: fields[index + 5],
  }
}

proc lock_rows() [fs, error] -> Result[List[Row], Error] {
  var rows: List[Row] = []
  for line in p"/proc/locks".read_lines()? {
    if let row = parse_row(line) { rows += [row] }
  }
  Ok(rows)
}

## Sorts rows so that numbered starts come before EOF and lower starts first.
proc first_row(rows: List[Row]) -> Row {
  var best = rows[0]
  for row in rows {
    let row_eof = row.start == "EOF"
    let best_eof = best.start == "EOF"
    if (! row_eof and best_eof) or (row_eof == best_eof and row.start < best.start) { best = row }
  }
  best
}

## Waits up to five seconds for the kernel record of the method's first range.
proc wait_for_row(
  method: Method,
  pid: Int,
  device: Str,
  inode: Int,
  blocked: Bool,
  owner_pid: Int,
) [fs, time, error] -> Result[Row, Error] {
  let expected_mode = if method.ranges[0].mode == "read" { "READ" } else { "WRITE" }
  let owner = if method.class == "OFDLCK" { -1 } else { owner_pid }
  let started = time.now()
  while time.now() - started < 5000 {
    let rows = lock_rows()?
    let matches = rows |> where .class == method.class and .pid == pid and .device == device and .inode == inode and .mode == expected_mode and .blocked == blocked |> collect
    if ! matches.is_empty() {
      let found = first_row(matches)
      if ! blocked { return Ok(found) }
      for row in rows {
        if row.lock_id == found.lock_id and ! row.blocked and row.pid == owner and row.class == method.class and row.device == device and row.inode == inode {
          return Ok(found)
        }
      }
    }
    time.sleep(1ms)
  }
  Err(error.failure(f"lock record not visible for {method.class}"))
}

## Moves fd to descriptor 17 and optionally duplicates it to 18.
proc place(fd: Int, duplicate: Bool) [process, error] -> Result[List[Int], Error] {
  if fd != fixture_fd {
    unix.dup_fd(fd, fixture_fd)?
    unix.close_fd(fd)?
  }
  if duplicate {
    unix.dup_fd(fixture_fd, duplicate_fd)?
    return Ok([duplicate_fd])
  }
  Ok([])
}

proc report(record: Map[Any]) [io, error] -> Result[Unit, Error] {
  io.write_stdout(json.encode(record)? + "\n")
  io.flush_stdout()
  Ok()
}

proc identity_of(target: Path) [fs, error] -> Result[Identity, Error] {
  let info = fs.stat(target)?
  Ok({device: f"{fs.dev_major(info.dev)}:{fs.dev_minor(info.dev)}", inode: info.ino})
}

proc hold(method_name: Str, method: Method, target: Path, duplicate: Bool, byte_path: Bool, dumpable: Bool) [fs, io, process, time, error] -> Result[Unit, Error] {
  let fd = unix.open_fd(target, write: true, flags: ["create", "exclusive"], mode: 0o600)?
  if method.size > 0 {
    var rest = bytes.from_ints([122 for _ in range(method.size)])?
    while ! rest.is_empty() {
      let written = unix.write_fd(fd, rest)?
      guard written > 0 else { return Err(error.failure("file write made no progress")) }
      rest = rest.slice(written)
    }
  }
  let duplicates = place(fd, duplicate)?
  acquire(fixture_fd, method)?
  let identity = identity_of(target)?
  let pid = process.current_pid()?
  let kernel_pid = if method.class == "OFDLCK" { -1 } else { pid }
  let row = wait_for_row(method, kernel_pid, identity.device, identity.inode, false, 0)?
  var record: Map[Any] = {
    method: method_name,
    pid: pid,
    fd: fixture_fd,
    duplicate_fds: duplicates,
    device: identity.device,
    inode: identity.inode,
    lock_id: row.lock_id,
  }
  if byte_path { record["path_bytes_hex"] = hex(target.bytes()) } else { record["path"] = target.display() }
  if ! dumpable { linux.set_dumpable(false)? }
  report(record)?
  let release = io.stdin_line() ?? ""
  guard release == "DONE" or release == "" else { return Err(error.failure("keeper release must be DONE")) }
  Ok()
}

proc wait_for(method_name: Str, method: Method, target: Path, owner_pid: Int) [fs, io, process, time, error] -> Result[Unit, Error] {
  let fd = unix.open_fd(target, write: true)?
  let _ = place(fd, false)?
  let identity = identity_of(target)?
  let range = method.ranges[0]
  let completion = unix.lock_fd_start(fixture_fd, method.kind, range.mode, start: range.start, length: range.length)?
  let pid = process.current_pid()?
  let kernel_pid = if method.class == "OFDLCK" { -1 } else { pid }
  let row = wait_for_row(method, kernel_pid, identity.device, identity.inode, true, owner_pid)?
  report({
    method: method_name,
    pid: pid,
    fd: fixture_fd,
    duplicate_fds: [],
    device: identity.device,
    inode: identity.inode,
    lock_id: row.lock_id,
    path: target.display(),
    owner_pid: owner_pid,
  })?
  unix.lock_fd_finish(completion)?
  Ok()
}

proc main(...argv: List[Str]) [fs, io, process, time, error] -> Result[Unit, Error] {
  let usage = "usage: keeper.xsh hold METHOD PATH none|duplicate [nondumpable] | hold-bytes METHOD DIR HEXNAME none|duplicate | wait METHOD PATH OWNER_PID"
  guard argv.len() >= 4 else { fail usage }
  let mode = argv[0]
  let method_name = argv[1]
  guard let method = method_of(method_name) else { fail f"unknown lock method: {method_name}" }
  let target = if argv[2].starts_with("/") { fp"{argv[2]}" } else { fp"{fs.cwd()?}/{argv[2]}" }
  if mode == "hold" and argv.len() in [4, 5] and argv[3] in ["none", "duplicate"] {
    guard argv.len() == 4 or argv[4] == "nondumpable" else { fail usage }
    hold(method_name, method, target, argv[3] == "duplicate", false, argv.len() == 4)?
  } else if mode == "hold-bytes" and argv.len() == 5 and argv[4] in ["none", "duplicate"] {
    let name = unhex(argv[3])?
    guard ! name.is_empty() and name.find(b"/") == null and name.find(b"\x00") == null else {
      fail "byte fixture name must be a nonempty basename"
    }
    let named = bytes.concat([target.bytes(), b"/", name]) as Path
    hold(method_name, method, named, argv[4] == "duplicate", true, true)?
  } else if mode == "wait" and argv.len() == 4 and method_name in ["flock-ex", "posix--w", "ofd--w"] {
    wait_for(method_name, method, target, argv[3].parse_int()?)?
  } else {
    fail usage
  }
  Ok()
}
