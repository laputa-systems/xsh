#!/bin/xsh
##! lsof: list the files that processes have open.
use lib.ethtool_decode as decode
use lib.gnu
use lib.net_sockets as sockets

const HELP = """Usage: lsof [OPTION]... [FILE]...
List open files. Without -a a file is listed when any of the conditions holds.
  -a            list only what all conditions hold for
  -c TEXT       commands that begin with TEXT, or match /REGEX/ or /REGEX/i
  -d FD,...     these descriptors: numbers, ranges, cwd, rtd, txt
  -i [ADDRESS]  internet sockets: [4|6][tcp|udp][@HOST][:PORT,...]
  -p PID,...    these processes
  -s tcp:STATE,...  with -i, only sockets in these states, such as LISTEN
  -u USER,...   processes of these users, by name or number
  -U            unix sockets
  +d DIR        DIR and the files directly in it
  +D DIR        DIR and all files below it
  -t            only the process numbers
  -F [FIELDS]   for scripts: a line for each field, which begins with its letter:
                a access, c command, D device, f descriptor, g process group,
                i inode, L user, n name, o offset, P protocol, p process, R parent,
                s size, T state of a socket, t type, u user number; 0 ends each
                field with a zero byte
  -P            ports as numbers
  -n            addresses as numbers, which is how they are always written
A FILE that is a mount point or a disk stands for all files on it. ^ before a
process, user or descriptor leaves it out. Files that are only mapped into
memory are not listed.
"""

const FIELDS = "pgRcuLfatDsoiPnT"
const ADDRESS = rx"^([46])?(?i:(tcp|udp))?(?:@([0-9.]+|\[[0-9A-Fa-f:.]+\]))?(?::([A-Za-z0-9_,-]+))?$"

type Span = {low: Int, high: Int}
type Address = {family: Str, protocol: Str, host: Str, ports: List[Span]}
type Wanted = {
  every: Bool,
  terse: Bool,
  fields: Str,
  numeric: Bool,
  commands: List[Str],
  descriptors: List[Str],
  pids: List[Str],
  users: List[Str],
  states: List[Str],
  unused: List[Str],
  internet: Bool,
  addresses: List[Address],
  unix: Bool,
  below: List[Str],
  beside: List[Str],
  files: List[Str],
}

# What a named file selects: itself, or all files of its file system.
type Target = {name: Str, dev: Int, inode: Int?, device: Int?}
type Row = {entry: ProcessEntry, file: LinuxOpenFile, socket: sockets.DiagSocket?, state: Str, command: Str, pid: Str, user: Str, fd: Str, access: Str, kind: Str, device: Str, size: Str, node: Str, name: Str}

proc fail(message: Str) [process, env] -> Unit {
  gnu.error(message)
  exit 1
}

# The ports of the services file, by "port/protocol".
proc service_names() [fs, error] -> Map[Str, Str] {
  var names: Map[Str, Str] = {}
  for line in p"/etc/services".read_text() ?? "" |> lines() {
    let words = line.split("#")[0].words().collect()
    if words.len() >= 2 and names.get(words[1]) is Err(_) { names = names.set(words[1], words[0]) }
  }
  names
}

proc address_of(text: Str, services: Map[Str, Str]) [process, env, error] -> Address {
  let parts = ADDRESS.captures(text)
  if parts.is_empty() { fail(f"unacceptable internet address: {gnu.quote(text)}") }
  let ports = collect {
    for word in parts[4].split(",") {
      continue when word == ""
      let range = rx"^([0-9]+)(?:-([0-9]+))?$".captures(word)
      if ! range.is_empty() {
        let low = range[1] as Int
        yield {low: low, high: if range[2] == "" { low } else { range[2] as Int }}
        continue
      }
      let named = [key.split("/")[0] as Int for key in services.keys() if services.get(key) == Ok(word)]
      if named.is_empty() { fail(f"unknown service: {gnu.quote(word)}") }
      yield @[{low: port, high: port} for port in named]
    }
  }
  {family: parts[1], protocol: parts[2].upper(), host: parts[3], ports: ports}
}

proc read_arguments(argv: List[Str], services: Map[Str, Str]) [process, env, error] -> Wanted {
  var given = {
    every: false, terse: false, fields: "", numeric: false, commands: [], descriptors: [], pids: [], users: [], states: [],
    unused: [], internet: false, addresses: [], unix: false, below: [], beside: [], files: [],
  }
  var index = 0
  while index < argv.len() {
    let word = argv[index]
    index += 1
    if word == "--" {
      given = {...given, files: [@given.files, @argv[index..]]}
      break
    }
    let letters = word.byte_slice(if word.is_empty() { 0 } else { 1 })
    if (! word.starts_with("-") and ! word.starts_with("+")) or letters == "" {
      given = {...given, files: [@given.files, word]}
      continue
    }
    var at = 0
    while at < letters.byte_len() {
      let letter = (if word.starts_with("+") { "+" } else { "" }) + letters.byte_slice(at, length: 1)
      at += 1
      match letter {
        "a" => { given = {...given, every: true}; continue }
        "t" => { given = {...given, terse: true}; continue }
        "P" => { given = {...given, numeric: true}; continue }
        "U" => { given = {...given, unix: true}; continue }
        "n" | "l" | "w" => continue
        "F" | "c" | "d" | "i" | "p" | "s" | "u" | "+d" | "+D" => {}
        else => gnu.usage_error(f"option {gnu.quote(word)} is not supported", 1)
      }
      var value = letters.byte_slice(at)
      at = letters.byte_len()
      if letter == "F" {
        if value == "" and index < argv.len() and rx"^[A-Za-z0-9]+$".matches(argv[index]) {
          value = argv[index]
          index += 1
        }
        for field in value.split("") |> where . != "" and . != "0" {
          if field not in FIELDS { gnu.usage_error(f"field {gnu.quote(field)} is not supported", 1) }
        }
        given = {...given, fields: given.fields + (if value in ["", "0"] { FIELDS + value } else { value })}
        continue
      }
      if letter == "i" {
        # The address is optional, so the next word is one only if it reads so.
        if value == "" and index < argv.len() and argv[index] != "" and ADDRESS.matches(argv[index]) {
          value = argv[index]
          index += 1
        }
        given = {...given, internet: true, addresses: [@given.addresses, address_of(value, services)]}
        continue
      }
      if value == "" {
        if index >= argv.len() { gnu.usage_error(f"option {gnu.quote(word)} needs a value", 1) }
        value = argv[index]
        index += 1
      }
      let list = value.split(",") |> where . != ""
      match letter {
        "c" => { given = {...given, commands: [@given.commands, value]} }
        "d" => { given = {...given, descriptors: [@given.descriptors, @list]} }
        "p" => { given = {...given, pids: [@given.pids, @list]} }
        "u" => { given = {...given, users: [@given.users, @list]} }
        "+d" => { given = {...given, beside: [@given.beside, value]} }
        "+D" => { given = {...given, below: [@given.below, value]} }
        else => {
          let parts = value.split(":", maxsplit: 1)
          if parts.len() != 2 or parts[0].lower() != "tcp" { gnu.usage_error(f"-s takes tcp:STATE, not {gnu.quote(value)}", 1) }
          for state in parts[1].split(",") {
            let name = state.upper().replace("-", with: "_")
            if name.starts_with("^") { given = {...given, unused: [@given.unused, name.byte_slice(1)]} } else { given = {...given, states: [@given.states, name]} }
          }
        }
      }
    }
  }
  given
}

# lsof's names for the states of a TCP connection.
pure tcp_state(state: Int) -> Str {
  match state {
    1 => "ESTABLISHED"
    2 => "SYN_SENT"
    3 | 12 => "SYN_RECV"
    4 => "FIN_WAIT1"
    5 => "FIN_WAIT2"
    6 => "TIME_WAIT"
    7 => "CLOSE"
    8 => "CLOSE_WAIT"
    9 => "LAST_ACK"
    10 => "LISTEN"
    11 => "CLOSING"
    else => "UNKNOWN"
  }
}

pure host_text(address: Bytes) -> Str {
  if address.len() == 4 { sockets.ipv4_text(address) } else { f"[{sockets.ipv6_text(address)}]" }
}

pure is_any(address: Bytes) -> Bool {
  for at in range(address.len()) { return false when address.byte_at(at) != 0 }
  true
}

pure end_text(address: Bytes, port: Int, protocol: Str, services: Map[Str, Str]) -> Str {
  let shown = if port == 0 { "*" } else { services.get(f"{port}/{protocol}") ?? f"{port}" }
  f"{if is_any(address) { "*" } else { host_text(address) }}:{shown}"
}

# Every internet and unix socket by its inode.
proc socket_table() [fs, process, error] -> Map[Str, sockets.DiagSocket] {
  var found: Map[Str, sockets.DiagSocket] = {}
  let channel = if let Ok(opened) = sockets.open() { opened } else { return found }
  defer unix.close_fd(channel)
  let all = 4095
  for family in [sockets.AF_INET, sockets.AF_INET6] {
    for protocol in ["tcp", "udp"] {
      let list = sockets.collect_inet(channel, family, sockets.protocol_number(protocol), all, false, false) ?? []
      for item in list { found = found.set(f"{item.inode}", item) }
    }
  }
  for item in sockets.collect_unix(channel, all, false, false) ?? [] { found = found.set(f"{item.inode}", item) }
  found
}

pure in_spans(port: Int, spans: List[Span]) -> Bool {
  spans |> any { |span| port >= span.low and port <= span.high }
}

pure answers(socket: sockets.DiagSocket, address: Address) -> Bool {
  return false when address.family != "" and address.family == "4" != (socket.family == sockets.AF_INET)
  return false when address.protocol != "" and address.protocol != socket.netid.upper()
  return false when address.host != "" and address.host not in [host_text(socket.local), host_text(socket.remote)]
  address.ports.is_empty() or in_spans(socket.local_port, address.ports) or in_spans(socket.remote_port, address.ports)
}

# What a list of words says of something with these names: Out when a word with
# ^ names it, Unasked when no other word is there, and otherwise Yes or No.
enum Verdict { Out, Unasked, Yes, No }

pure verdict(words: List[Str], names: List[Str]) -> Verdict {
  var asked = false
  var found = false
  for word in words {
    let without = word.starts_with("^")
    let plain = if without { word.byte_slice(1) } else { word }
    let range = rx"^([0-9]+)-([0-9]+)$".captures(plain)
    let same = names |> any { |name|
      name == plain or (!range.is_empty() and rx"^[0-9]+$".matches(name) and name as Int >= range[1] as Int and name as Int <= range[2] as Int)
    }
    return Out when without and same
    if !without { asked = true }
    if same { found = true }
  }
  if found { Yes } else if asked { No } else { Unasked }
}

proc command_matches(command: Str, words: List[Str]) [process, env, error] -> Bool {
  for word in words {
    let pattern = rx"^/(.*)/(i?)$".captures(word)
    if pattern.is_empty() {
      return true when command.starts_with(word)
      continue
    }
    let compiled = regex.compile((if pattern[2] == "i" { "(?i)" } else { "" }) + pattern[1]) ?? { |failure| fail(failure.message); return false }
    return true when compiled.matches(command)
  }
  false
}

proc targets_of(names: List[Str]) [fs, process, env, error] -> List[Target] {
  collect {
    for name in names {
      let stat = fs.stat(fp"{name}", follow_symlinks: true) ?? { |failure| fail(f"status error on {name}: {gnu.strerror(failure)}"); continue }
      let above = fs.stat(fp"{name}/..", follow_symlinks: true)
      let mounted = stat.kind == "dir" and (if let Ok(parent) = above { parent.dev != stat.dev or parent.ino == stat.ino } else { false })
      if stat.kind == "block" {
        yield {name: name, dev: stat.rdev, inode: null, device: stat.rdev}
      } else {
        yield {name: name, dev: stat.dev, inode: if mounted { null } else { stat.ino }, device: null}
      }
    }
  }
}

pure holds(target: Target, file: LinuxOpenFile) -> Bool {
  return true when target.device != null and file.type == "block" and file.rdev == target.device
  file.dev == target.dev and (target.inode == null or target.inode == file.inode)
}

pure device_text(device: Int?) -> Str {
  guard let rdev = device else { return "" }
  f"{fs.dev_major(rdev)},{fs.dev_minor(rdev)}"
}

pure row_of(file: LinuxOpenFile, entry: ProcessEntry, socket: sockets.DiagSocket?, services: Map[Str, Str]) -> Row {
  let base: Row = Row(
    entry:,
    file:,
    socket:,
    state: "",
    command: if entry.command.count_chars() > 9 { entry.command.split("")[..9].join("") } else { entry.command },
    pid: f"{entry.pid}",
    user: entry.user,
    fd: file.fd_label,
    access: if file.access == "" { " " } else { file.access },
    kind: "REG",
    device: device_text(file.dev),
    size: "0t0",
    node: f"{file.inode}",
    name: file.path.display(),
  )
  match file.type {
    "directory" => {...base, kind: "DIR", size: f"{file.size ?? 0}"}
    "character" => {...base, kind: "CHR", device: device_text(file.rdev)}
    "block" => {...base, kind: "BLK", device: device_text(file.rdev)}
    "pipe" => {...base, kind: "FIFO", name: if base.name.starts_with("pipe:[") { "pipe" } else { base.name }}
    "anon" => {...base, kind: "a_inode", size: "0", name: base.name.replace("anon_inode:", with: "")}
    "socket" => {
      guard let known = socket else { return {...base, kind: "sock", name: "socket"} }
      if known.family == sockets.AF_UNIX {
        let kind = if known.netid == "u_dgr" { "DGRAM" } else if known.netid == "u_seq" { "SEQPACKET" } else { "STREAM" }
        let state = if known.state == sockets.TCP_LISTEN { "LISTEN" } else if known.state == sockets.TCP_ESTABLISHED { "CONNECTED" } else { "UNCONNECTED" }
        let path = if let name = known.name { f"{name} " } else { "" }
        return {...base, kind: "unix", state: state, name: f"{path}type={kind}"}
      }
      let protocol = known.netid.upper()
      let peer = if is_any(known.remote) and known.remote_port == 0 { "" } else { f"->{end_text(known.remote, known.remote_port, known.netid, services)}" }
      let state = if protocol == "TCP" { tcp_state(known.state) } else { "" }
      {...base, kind: if known.family == sockets.AF_INET { "IPv4" } else { "IPv6" }, device: f"{file.inode}", state: state, node: protocol, name: f"{end_text(known.local, known.local_port, known.netid, services)}{peer}"}
    }
    else => {...base, size: f"{file.size ?? 0}"}
  }
}

pure widest(cells: List[Str], least: Int) -> Int {
  var width = least
  for cell in cells { if tui.cell_width(cell) > width { width = tui.cell_width(cell) } }
  width
}

pure right(cell: Str, width: Int) -> Str { (" ".repeat(width - tui.cell_width(cell)) ?? "") + cell }

# What -F writes for one file, one field to an item.
pure file_fields(row: Row, wanted: Str) -> List[Str] {
  let has_size = ! row.size.starts_with("0t")
  let shown: List[Str] = collect {
    yield f"f{row.fd}"
    yield f"a{row.access}"
    yield f"t{row.kind}"
    let dev = if row.socket == null { row.file.dev } else { null }
    yield f"D0x{decode.hex(dev, 1)}" when dev != null
    if has_size { yield f"s{row.size}" } else { yield f"o{row.size}" }
    if row.node == f"{row.file.inode}" { yield f"i{row.node}" } else { yield f"P{row.node}" }
    yield f"n{row.name}"
    if let socket = row.socket {
      yield f"TST={row.state}" when row.state != ""
      if socket.family != sockets.AF_UNIX {
        # A listener has the length of its waiting list there, and nothing to send.
        yield @[f"TQR={socket.recv_queue}", f"TQS={if row.state == "LISTEN" { 0 } else { socket.send_queue }}"]
      }
    }
  }
  [field for field in shown if field.byte_slice(0, length: 1) in wanted]
}

# The output for scripts: the fields of a process, then those of each file.
proc write_fields(rows: List[Row], wanted: Str) [io, process, env, error] {
  let zero = "0" in wanted
  var last = ""
  for row in rows {
    if row.pid != last {
      let entry = row.entry
      let shown = [f"p{entry.pid}", f"g{entry.pgrp ?? 0}", f"R{entry.parent_pid}", f"c{entry.command}", f"u{entry.uid}", f"L{entry.user}"]
      write_set([field for field in shown if field.starts_with("p") or field.byte_slice(0, length: 1) in wanted], zero)
      last = row.pid
    }
    write_set(file_fields(row, wanted), zero)
  }
}

proc write_set(fields: List[Str], zero: Bool) [io, process, env, error] {
  return when fields.is_empty()
  gnu.write_text(if zero { fields.join("\0") + "\0\n" } else { fields.join("\n") + "\n" })
}

pure table(rows: List[Row]) -> List[Str] {
  let command = widest([row.command for row in rows], 7)
  let pid = widest([row.pid for row in rows], 3)
  let user = widest([row.user for row in rows], 4)
  let kind = widest([row.kind for row in rows], 4)
  let device = widest([row.device for row in rows], 6)
  let size = widest([row.size for row in rows], 8)
  let node = widest([row.node for row in rows], 4)
  let title = ["COMMAND", "PID", "USER", "FD", " ", "TYPE", "DEVICE", "SIZE/OFF", "NODE", "NAME"]
  let body = collect {
    for row in rows {
      let name = if row.state == "" { row.name } else { f"{row.name} ({row.state})" }
      yield [row.command, row.pid, row.user, row.fd, row.access, row.kind, row.device, row.size, row.node, name]
    }
  }
  collect {
    for row in [title, @body] {
      let first = row[0] + (" ".repeat(command - tui.cell_width(row[0])) ?? "")
      yield f"{first} {right(row[1], pid)} {right(row[2], user)} {row[3]:>4}{row[4]}  {right(row[5], kind)} {right(row[6], device)} {right(row[7], size)} {right(row[8], node)} {row[9]}"
    }
  }
}

proc main(...argv: List[Str]) [fs, process, env, io, error] {
  if argv |> any { |word| word in ["-h", "-?", "--help"] } { gnu.help(HELP); return }
  if argv |> any { |word| word in ["-v", "--version"] } { gnu.version("lsof"); return }
  let services = service_names()
  let wanted = read_arguments(argv, services)
  let shown_services: Map[Str, Str] = if wanted.numeric { {} } else { services }
  let targets = targets_of(wanted.files)
  let below = [f"{fp"{name}".resolve()?}" for name in wanted.below]
  let beside = [f"{fp"{name}".resolve()?}" for name in wanted.beside]
  let by_file = !targets.is_empty()
  let by_place = !below.is_empty() or !beside.is_empty()

  var processes: Map[Str, ProcessEntry] = {}
  for entry in process.list()? { processes = processes.set(f"{entry.pid}", entry) }
  let known = socket_table()
  # Only the named processes are read where nothing else can add one.
  let named = [word for word in wanted.pids if rx"^[0-9]+$".matches(word)]
  let only = !named.is_empty() and (wanted.every or (!(by_file or by_place or wanted.internet or wanted.unix) and wanted.commands.is_empty() and wanted.users.is_empty() and wanted.descriptors.is_empty()))
  let numbers = if only { [word for word in named if processes.get(word) is Ok(_)] } else { processes.keys() |> sort-by { |key| key as Int } |> collect }

  var rows: List[Row] = []
  for number in numbers {
    let entry = processes.get(number)?
    let by_pid = verdict(wanted.pids, [number])
    let by_user = verdict(wanted.users, [entry.user, f"{entry.uid}"])
    continue when by_pid == Out or by_user == Out
    let by_command = if wanted.commands.is_empty() { Unasked } else if command_matches(entry.command, wanted.commands) { Yes } else { No }
    continue when wanted.every and No in [by_pid, by_user, by_command]
    # A process that ends meanwhile, or belongs to someone else, has nothing to list.
    let files: List[LinuxOpenFile] = if let Ok(opened) = linux.open_files(entry.pid) { opened |> collect } else { [] }
    for file in files {
      let by_descriptor = verdict(wanted.descriptors, [file.fd_label])
      continue when by_descriptor == Out
      let socket = if file.type == "socket" { known.get(f"{file.inode}") ?? null } else { null }
      var checks = [by_pid, by_user, by_command, by_descriptor]
      if wanted.internet {
        var answered = false
        if let item = socket {
          answered = item.family != sockets.AF_UNIX and (wanted.addresses |> any { |address| answers(item, address) })
          if item.netid == "tcp" {
            let state = tcp_state(item.state)
            if state in wanted.unused or (!wanted.states.is_empty() and state not in wanted.states) { answered = false }
          }
        }
        checks += [if answered { Yes } else { No }]
      }
      if wanted.unix { checks += [if socket != null and socket.family == sockets.AF_UNIX { Yes } else { No }] }
      if by_file { checks += [if targets |> any { |target| holds(target, file) } { Yes } else { No }] }
      if by_place {
        let path = file.path.display()
        let inside = (below |> any { |dir| path == dir or path.starts_with(if dir == "/" { dir } else { f"{dir}/" }) }) or (beside |> any { |dir| path == dir or file.path.parent().display() == dir })
        checks += [if inside { Yes } else { No }]
      }
      let asked = checks |> where . != Unasked
      let listed = asked.is_empty() or (if wanted.every { No not in asked } else { Yes in asked })
      if listed { rows += [row_of(file, entry, socket, shown_services)] }
    }
  }
  if wanted.fields != "" {
    write_fields(rows, wanted.fields)
  } else if wanted.terse {
    var last = ""
    for row in rows { if row.pid != last { print $row.pid }; last = row.pid }
  } else if !rows.is_empty() {
    gnu.write_text(table(rows).join("\n") + "\n")
  }
  let missed = [word for word in named if processes.get(word) is Err(_)]
  if rows.is_empty() or !missed.is_empty() { exit 1 }
}
