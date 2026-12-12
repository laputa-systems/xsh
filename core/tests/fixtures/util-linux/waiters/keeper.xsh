##! System V semaphore waiter fixture for lsipc and linux.system_v_semaphore_element.
##!
##! With no arguments the keeper creates a two-element semaphore set as uid and
##! gid 10001 and starts two waiters under setpriv as that user with no groups
##! and no capabilities. Waiter 0 blocks on a decrement of element 0, waiter 1
##! on a wait-for-zero of element 1. Once the kernel counts both blocked
##! operations it prints the snapshot as one JSON line, answers "snapshot" with
##! a fresh one and stops at DONE or end of input. It reaps both waiters and
##! removes the set on every exit, including TERM, INT and HUP, which end it
##! with status 128 + N.
##!
##! Usage: xsh keeper.xsh
##!        xsh keeper.xsh --waiter ID INDEX
##!        xsh keeper.xsh --probe ID

const owner_uid = 10001
const owner_gid = 10001
const handled: Map[Int] = {TERM: 15, INT: 2, HUP: 1}
const capability_fields = ["CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"]
const einval = 22
const eintr = 4

type Element = {value: Int, waiting_for_increase: Int, waiting_for_zero: Int, pid: Int}

## Switches the effective uid and gid to the semaphore owner, as the kernel records
## the creator and checks permissions with the effective ids.
proc become_owner() [process, error] -> Result[Unit, Error] {
  unix.set_resgid(real: null, effective: owner_gid, saved: null)?
  unix.set_resuid(real: null, effective: owner_uid, saved: null)?
  Ok()
}

proc become_root() [process, error] -> Result[Unit, Error] {
  unix.set_resuid(real: null, effective: 0, saved: null)?
  unix.set_resgid(real: null, effective: 0, saved: null)?
  Ok()
}

## Reads one element with the owner's effective ids.
proc as_owner(id: Int, index: Int) [process, error] -> Result[Element, Error] {
  become_owner()?
  let element = linux.system_v_semaphore_element(id, index)
  become_root()?
  let read = element?
  Ok(Element(value: read.value, waiting_for_increase: read.waiting_for_increase,
    waiting_for_zero: read.waiting_for_zero, pid: read.pid))
}

proc snapshot(id: Int, waiters: List[Int]) [process, error] -> Result[Str, Error] {
  let elements = [as_owner(id, 0)?, as_owner(id, 1)?]
  let state = {
    pid: process.current_pid()?,
    owner_uid: owner_uid,
    owner_gid: owner_gid,
    semaphore_id: id,
    waiters: waiters,
    elements: elements,
  }
  json.encode(state)
}

proc send(line: Str) [io, error] -> Result[Unit, Error] {
  io.write_stdout(line + "\n")
  io.flush_stdout()
  Ok()
}

## Reads the named fields of /proc/self/status.
proc status_fields() [fs, error] -> Result[Map[Str], Error] {
  var fields: Map[Str] = {}
  for line in p"/proc/self/status".read_lines()? {
    let parts = line.split(":")
    if parts.len() > 1 { fields[parts[0]] = parts[1..].join(":").trim() }
  }
  Ok(fields)
}

proc assert_waiter_identity() [fs, error] -> Result[Unit, Error] {
  let status = status_fields()?
  let uid = f"{owner_uid}"
  let gid = f"{owner_gid}"
  guard status.get("Uid")?.fields() == [uid, uid, uid, uid]
      and status.get("Gid")?.fields() == [gid, gid, gid, gid]
      and (status.get("Groups") ?? "") == "" else {
    return Err(error.failure("waiter did not start with the registered owner identity"))
  }
  for name in capability_fields {
    guard f"0x{status.get(name)?}".parse_int()? == 0 else {
      return Err(error.failure("waiter retained capabilities"))
    }
  }
  Ok()
}

## Performs the blocking operation. The keeper stops a waiter with TERM, which
## interrupts the wait; that ends the waiter quietly with status 143.
proc block(id: Int, index: Int, change: Int) [process, error] -> Result[Unit, Error] {
  match linux.semop(id, index, change) {
    Ok(_) => Ok()
    Err(failure) => {
      if failure.errno == eintr { exit 143 }
      Err(failure)
    }
  }
}

## A waiter leaves its element in the state the test expects and then blocks.
proc waiter(id: Int, index: Int) [fs, process, error] -> Result[Unit, Error] {
  assert_waiter_identity()?
  match index {
    0 => {
      linux.semop(id, 0, 1)?
      linux.semop(id, 0, -1)?
      block(id, 0, -1)?
    }
    1 => {
      linux.semop(id, 1, 1)?
      block(id, 1, 0)?
    }
    else => return Err(error.failure(f"unsupported semaphore index {index}"))
  }
  Err(error.failure("blocked semop unexpectedly completed"))
}

## Reports whether a semaphore set still exists, as seen by the owner.
proc probe(id: Int) [io, process, error] -> Result[Unit, Error] {
  match linux.system_v_semaphore_element(id, 0) {
    Ok(element) => send(json.encode({exists: true, errno: null, value: element.value})?)?
    Err(failure) => {
      guard failure.errno == einval else { return Err(failure) }
      send(json.encode({exists: false, errno: einval, value: null})?)?
    }
  }
  Ok()
}

proc serve() [fs, io, process, time, error] -> Result[Int, Error] {
  unix.signal_setup(handled.keys())
  become_owner()?
  let created = linux.sysv_create("semaphore", 0o600, size: 2)
  become_root()?
  let id = created?
  defer {
    become_owner()
    linux.sysv_remove("semaphore", id)
    become_root()
  }
  let xsh = applet.current_exe()?
  let script = process.script_path()?
  let launcher = [
    "/bin/setpriv", f"--reuid={owner_uid}", f"--regid={owner_gid}", "--clear-groups",
    "--bounding-set=-all", "--inh-caps=-all", "--ambient-caps=-all", "--no-new-privs", "--",
    xsh.display(), script.display(), "--waiter",
  ]
  let first = spawn process.command_argv("/bin/setpriv", launcher.extend([f"{id}", "0"]), stdin: b"")?
  defer first.cancel(signal: "TERM", kill_after: 1s)
  let second = spawn process.command_argv("/bin/setpriv", launcher.extend([f"{id}", "1"]), stdin: b"")?
  defer second.cancel(signal: "TERM", kill_after: 1s)
  let waiters = [first.pid, second.pid]
  let deadline = time.monotonic()? + 5000000000
  while true {
    if let finished = process.wait_timeout([first, second], 5ms)? {
      return Err(error.failure(f"waiter {finished.pid} exited before kernel readiness"))
    }
    let elements = [as_owner(id, 0)?, as_owner(id, 1)?]
    if elements[0].waiting_for_increase == 1 and elements[0].waiting_for_zero == 0
        and elements[1].waiting_for_increase == 0 and elements[1].waiting_for_zero == 1 {
      let expected = [
        Element(value: 0, waiting_for_increase: 1, waiting_for_zero: 0, pid: waiters[0]),
        Element(value: 1, waiting_for_increase: 0, waiting_for_zero: 1, pid: waiters[1]),
      ]
      guard elements == expected else {
        return Err(error.failure("kernel waiter state differs from the registered children"))
      }
      break
    }
    guard time.monotonic()? < deadline else {
      return Err(error.failure("kernel did not report both blocked semaphore operations"))
    }
    let received = unix.take_signals()?
    return Ok(128 + (handled.get(received[0]) ?? 0)) when ! received.is_empty()
  }
  send(snapshot(id, waiters)?)?
  while true {
    let received = unix.take_signals()?
    return Ok(128 + (handled.get(received[0]) ?? 0)) when ! received.is_empty()
    if unix.poll_fd(0, ["readable"], timeout_ms: 50)?.is_empty() {
      continue
    }
    let request = io.stdin_line() ?? "DONE"
    if request == "DONE" { return Ok(0) }
    guard request == "snapshot" else { return Err(error.failure(f"unknown fixture request {request}")) }
    send(snapshot(id, waiters)?)?
  }
  Ok(0)
}

if args.is_empty() {
  exit serve()?
}
if args.len() == 3 and args[0] == "--waiter" {
  waiter(args[1].parse_int()?, args[2].parse_int()?)?
  exit 0
}
if args.len() == 2 and args[0] == "--probe" {
  probe(args[1].parse_int()?)?
  exit 0
}
eprint "usage: keeper.xsh [--waiter ID INDEX | --probe ID]"
exit 2
