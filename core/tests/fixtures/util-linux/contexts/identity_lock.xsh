##! Holds an exclusive flock on a new file as the dropped UID 10002 owner,
##! reports its identity as one JSON line, and releases it on DONE.

const status_names = ["Uid", "Gid", "CapEff", "CapPrm", "CapInh", "CapAmb", "CapBnd"]
const capability_names = ["CapEff", "CapPrm", "CapInh", "CapAmb", "CapBnd"]

proc main(target: Path) [fs, io, process, error] {
  var status: Map[Str] = {}
  for line in p"/proc/self/status".read_lines()? {
    let colon = line.find(":") ?? -1
    continue when colon < 0
    let name = line[..colon]
    if name in status_names { status[name] = line[colon + 1..].trim() }
  }
  assert (status.get("Uid") ?? "").fields() == ["10002", "10002", "10002", "10002"]
  assert (status.get("Gid") ?? "").fields() == ["10002", "10002", "10002", "10002"]
  for name in capability_names {
    assert rx"^0+$".matches(status.get(name) ?? ""), f"{name} is not empty"
  }
  assert unix.id()?.supplementary.is_empty()
  assert ! target.exists()?, f"{target} already exists"
  let lock = fs.lock(target, nonblocking: true)?
  let identity = fs.stat(target)?
  io.write_stdout(json.encode({pid: process.current_pid()?, inode: identity.ino, uid: identity.uid, status: status})? + "\n")
  io.flush_stdout()
  assert io.stdin_line()? == "DONE", "identity holder expected DONE"
  fs.unlock(lock)
}
