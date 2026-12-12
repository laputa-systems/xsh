##! Second-user System V IPC creator for the private util-linux contexts.
##! Run under setpriv as uid and gid 10002 with no groups and no capabilities.
##! It checks that identity, creates a private 4096-byte shared memory
##! segment, prints {pid, id, uid, capabilities} as one JSON line and waits for
##! DONE on stdin. The segment is removed when DONE arrives, when stdin closes
##! and when TERM, INT or HUP ends the keeper with status 128 + N.

const handled: Map[Int] = {TERM: 15, INT: 2, HUP: 1}
const capability_fields = ["CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"]

## Reads the named fields of /proc/self/status.
proc status_fields() [fs, error] -> Result[Map[Str], Error] {
  var fields: Map[Str] = {}
  for line in p"/proc/self/status".read_lines()? {
    let parts = line.split(":")
    if parts.len() > 1 { fields[parts[0]] = parts[1..].join(":").trim() }
  }
  Ok(fields)
}

proc keep() [fs, io, process, time, error] -> Result[Int, Error] {
  let status = status_fields()?
  assert status.get("Uid")?.fields() == ["10002", "10002", "10002", "10002"], "keeper must run as uid 10002"
  assert status.get("Gid")?.fields() == ["10002", "10002", "10002", "10002"], "keeper must run as gid 10002"
  assert (status.get("Groups") ?? "") == "", "keeper must have no supplementary groups"
  var capabilities: Map[Str] = {}
  for name in capability_fields {
    let value = status.get(name)?
    assert f"0x{value}".parse_int()? == 0, f"{name} must be empty"
    capabilities[name] = value
  }
  unix.signal_setup(handled.keys())
  let id = linux.sysv_create("shmem", 0o600, size: 4096)?
  defer linux.sysv_remove("shmem", id)
  let ready = {pid: process.current_pid()?, id: id, uid: 10002, capabilities: capabilities}
  io.write_stdout(json.encode(ready)? + "\n")
  io.flush_stdout()
  while true {
    let received = unix.take_signals()?
    return Ok(128 + (handled.get(received[0]) ?? 0)) when ! received.is_empty()
    if unix.poll_fd(0, ["readable"], timeout_ms: 50)?.is_empty() {
      continue
    }
    let line = io.stdin_line() ?? ""
    assert line == "DONE", "identity IPC keeper expected DONE"
    return Ok(0)
  }
  Ok(0)
}

exit keep()?
